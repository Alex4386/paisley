import { describe, expect, it } from 'vitest';
import { ERROR_GEN_FAILURE, HOST_CALL_OK, HOST_CALL_PENDING, HOST_CALL_SET_ERROR, HOST_MODULE, RESULT_MISSING } from './constants';
import { type GuestAccess, type HostCallOutcome, HostDllSet, normalizeDllName } from './host-dlls';
import { buildImports, type HostServices } from './imports';
import { WasmMem } from './wasm';

/** 64 KiB of fake guest memory at 0x10000; everything else is unmapped. */
function guest(): GuestAccess & { bytes: Uint8Array } {
  const base = 0x10000;
  const bytes = new Uint8Array(0x10000);
  const ok = (a: number, n: number) => a >= base && a + n <= base + bytes.length;
  return {
    bytes,
    read: (a, n) => (ok(a, n) ? bytes.slice(a - base, a - base + n) : null),
    write: (a, d) => (ok(a, d.length) ? (bytes.set(d, a - base), true) : false),
  };
}

const args = (...w: number[]) => Uint32Array.from([...w, 0, 0, 0, 0, 0, 0, 0, 0].slice(0, 8));

/**
 * A wasm plugin by hand: imports env.mem_write, exports memory (holding "ID" at 0) and get(dst), which copies those
 * two bytes to guest `dst` and returns mem_write's result.
 */
const WASM_PLUGIN = Uint8Array.from([
  0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
  0x01, 0x0d, 0x02, 0x60, 0x03, 0x7f, 0x7f, 0x7f, 0x01, 0x7f, 0x60, 0x01, 0x7f, 0x01, 0x7f,
  0x02, 0x11, 0x01, 0x03, 0x65, 0x6e, 0x76, 0x09, 0x6d, 0x65, 0x6d, 0x5f, 0x77, 0x72, 0x69, 0x74, 0x65, 0x00, 0x00,
  0x03, 0x02, 0x01, 0x01,
  0x05, 0x03, 0x01, 0x00, 0x01,
  0x07, 0x10, 0x02, 0x06, 0x6d, 0x65, 0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00, 0x03, 0x67, 0x65, 0x74, 0x00, 0x01,
  0x0a, 0x0c, 0x01, 0x0a, 0x00, 0x20, 0x00, 0x41, 0x00, 0x41, 0x02, 0x10, 0x00, 0x0b,
  0x0b, 0x08, 0x01, 0x00, 0x41, 0x00, 0x0b, 0x02, 0x49, 0x44,
]);

describe('host DLLs', () => {
  it('normalizes names like the emulator', () => {
    expect(normalizeDllName(' OemDev ')).toBe('oemdev.dll');
    expect(normalizeDllName('X.DRV')).toBe('x.drv');
  });

  it('passes images through and declares plugin exports', () => {
    const logs: string[] = [];
    const set = new HostDllSet(
      [
        { name: 'img', image: 'TVo=' },
        { name: 'Plug', exports: { A: '() => 1', B: '' } },
        { name: 'bad', exports: { A: '42' } },
        { name: 'none' } as never,
      ],
      (_l, t) => logs.push(t),
    );
    expect(set.config).toEqual([
      { name: 'img.dll', image: 'TVo=' },
      { name: 'plug.dll', exports: ['A', 'B'] },
    ]);
    expect(logs).toHaveLength(2);
    expect(set.call(0, 'plug.dll', 'B', args(), guest())).toBeNull();
    expect(set.call(0, 'other.dll', 'A', args(), guest())).toBeNull();
  });

  it('runs JS exports with data, guest memory and last error', () => {
    const g = guest();
    const set = new HostDllSet(
      [
        {
          name: 'oemdev.dll',
          data: { id: 'ABC', calls: 0 },
          exports: {
            Get: `(ctx, dst, cap) => { ctx.data.calls++; if (cap < 8) { ctx.setLastError(122); return 0; }
                    ctx.mem.writeWString(dst, ctx.data.id); return ctx.data.calls; }`,
            Sum: '(ctx, p) => ctx.mem.readU32(p) + ctx.mem.readU32(p + 4)',
            Res: '() => ({ ret: 7, lastError: 5 })',
            Boom: '(ctx) => ctx.mem.readU32(0)',
          },
        },
      ],
      () => undefined,
    );
    expect(set.call(0, 'oemdev.dll', 'Get', args(0x10000, 4), g)).toEqual({ ret: 0, lastError: 122 });
    expect(set.call(0, 'oemdev.dll', 'Get', args(0x10000, 8), g)).toEqual({ ret: 2 });
    expect(new TextDecoder('utf-16le').decode(g.bytes.subarray(0, 8))).toBe('ABC\0');
    g.bytes.set([1, 0, 0, 0, 0xff, 0xff, 0xff, 0xff], 0x100);
    expect(set.call(0, 'oemdev.dll', 'Sum', args(0x10100), g)).toEqual({ ret: 0 });
    expect(set.call(0, 'oemdev.dll', 'Res', args(), g)).toEqual({ ret: 7, lastError: 5 });
    expect(set.call(0, 'oemdev.dll', 'Boom', args(), g)).toEqual({ ret: 0, lastError: ERROR_GEN_FAILURE });
  });

  it('runs wasm exports against guest memory', () => {
    const g = guest();
    const set = new HostDllSet([{ name: 'w', wasm: Buffer.from(WASM_PLUGIN).toString('base64') }], () => undefined);
    expect(set.config).toEqual([{ name: 'w.dll', exports: ['get'] }]);
    expect(set.call(0, 'w.dll', 'get', args(0x10010), g)).toEqual({ ret: 1 });
    expect(new TextDecoder().decode(g.bytes.subarray(0x10, 0x12))).toBe('ID');
    expect(set.call(0, 'w.dll', 'get', args(0x20), g)).toEqual({ ret: 0 });
  });

  it('runs async exports over built-in ones with ctx.next()', async () => {
    const g = guest();
    const reported: unknown[] = [];
    const settled = new Map<number, HostCallOutcome>();
    const set = new HostDllSet(
      [
        {
          name: 'coredll.dll',
          exports: {
            // The plugin knows one more file; otherwise the built-in answer (all bits set when there is no file)
            // comes through unchanged. After an await, guest memory is the idle emulator's.
            GetFileAttributesW: `async (ctx, path) => {
              if (ctx.mem.readWString(path) === '\\\\Windows\\\\AddrBook.exe') return 0x80;
              const r = await ctx.next();
              ctx.mem.writeU32(0x10100, r);
              if (r === 0xffffffff) ctx.setLastError(2);
              return r;
            }`,
          },
        },
      ],
      () => undefined,
    );
    set.attach({ next: (id) => reported.push(['next', id]), settle: (id, o) => settled.set(id, o), idle: g });
    const w = (a: number, str: string) => g.bytes.set(new Uint8Array(Uint16Array.from([...str].map((c) => c.charCodeAt(0)).concat(0)).buffer), a - 0x10000);
    w(0x10000, '\\Windows\\AddrBook.exe');
    // An async function is pending even when it returns before any await.
    expect(set.call(1, 'coredll.dll', 'GetFileAttributesW', args(0x10000), g)).toBe('pending');
    await new Promise((r) => setTimeout(r, 0));
    expect(settled.get(1)).toEqual({ ret: 0x80 });
    w(0x10000, '\\Windows\\Nothere.exe');
    expect(set.call(2, 'coredll.dll', 'GetFileAttributesW', args(0x10000), g)).toBe('pending');
    expect(reported).toEqual([['next', 2]]);
    set.resolveNext(2, 0xffffffff, g);
    await new Promise((r) => setTimeout(r, 0));
    expect(settled.get(2)).toEqual({ ret: 0xffffffff, lastError: 2 });
    expect(new DataView(g.bytes.buffer).getUint32(0x100, true)).toBe(0xffffffff);
  });

  it('host_call import marshals arguments and results', () => {
    const memory = new WebAssembly.Memory({ initial: 1 });
    const mem = new WasmMem(memory);
    const seen: unknown[] = [];
    const services = {
      log: () => undefined,
      hostCall: (id: number, dll: string, name: string, a: Uint32Array) => {
        seen.push([id, dll, name, a[0], a[7]]);
        if (name === 'Wait') return 'pending';
        return name === 'Missing' ? null : name === 'Err' ? { ret: 0, lastError: 87 } : { ret: 0xffffffff };
      },
      hostNext: (id: number, ret: number) => seen.push(['next', id, ret]),
    } as unknown as HostServices;
    const host = buildImports(services, () => mem)[HOST_MODULE] as Record<string, (...a: number[]) => number>;
    const enc = new TextEncoder();
    mem.write(0, enc.encode('x.dllOkErrMissingWait'));
    mem.write(100, new Uint8Array(Uint32Array.from([11, 0, 0, 0, 0, 0, 0, 0x88]).buffer));
    expect(host.host_call(9, 0, 5, 5, 2, 100, 200)).toBe(HOST_CALL_OK);
    expect([...new Uint32Array(mem.bytes(200, 8).buffer)]).toEqual([0xffffffff, 0]);
    expect(host.host_call(9, 0, 5, 7, 3, 100, 200)).toBe(HOST_CALL_SET_ERROR);
    expect([...new Uint32Array(mem.bytes(200, 8).buffer)]).toEqual([0, 87]);
    expect(host.host_call(9, 0, 5, 10, 7, 100, 200)).toBe(RESULT_MISSING);
    expect(host.host_call(10, 0, 5, 17, 4, 100, 200)).toBe(HOST_CALL_PENDING);
    host.host_next(10, 0xffffffff);
    expect(seen[0]).toEqual([9, 'x.dll', 'Ok', 11, 0x88]);
    expect(seen.at(-1)).toEqual(['next', 10, 0xffffffff]);
  });
});
