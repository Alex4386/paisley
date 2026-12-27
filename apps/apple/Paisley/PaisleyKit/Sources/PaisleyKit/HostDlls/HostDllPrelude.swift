import Foundation

/// JavaScript that every plugin context starts with: GuestView (the `ctx.mem` helpers of src/host/host-dlls.ts) over
/// the native __wceRead / __wceWrite, and the wrapper that turns a plugin function's result into [ret, hasError,
/// lastError, pending]. An async export is pending: `ctx.next()` asks the emulator for the built-in result
/// (__wceRequestNext; it arrives in __wceResolveNext) and the settled promise reports through __wceSettle.
/// `%STRING_MAX%` is replaced with HostConstants.hostStringMax.
enum HostDllPrelude {
    static var source: String {
        template.replacingOccurrences(of: "%STRING_MAX%", with: String(HostConstants.hostStringMax))
    }

    private static let template = #"""
    "use strict";
    class GuestView {
      read(addr, len) {
        const a = __wceRead(addr >>> 0, len >>> 0);
        if (a === null || a === undefined) throw new Error(`guest read of ${len} bytes at 0x${(addr >>> 0).toString(16)} failed`);
        return Uint8Array.from(a);
      }
      write(addr, data) {
        if (!__wceWrite(addr >>> 0, Array.from(data))) throw new Error(`guest write of ${data.length} bytes at 0x${(addr >>> 0).toString(16)} failed`);
      }
      readU8(addr) { return this.read(addr, 1)[0]; }
      readU16(addr) { return new DataView(this.read(addr, 2).buffer).getUint16(0, true); }
      readU32(addr) { return new DataView(this.read(addr, 4).buffer).getUint32(0, true); }
      writeU8(addr, v) { this.write(addr, Uint8Array.of(v & 0xff)); }
      writeU16(addr, v) { const b = new Uint8Array(2); new DataView(b.buffer).setUint16(0, v, true); this.write(addr, b); }
      writeU32(addr, v) { const b = new Uint8Array(4); new DataView(b.buffer).setUint32(0, v >>> 0, true); this.write(addr, b); }
      readWString(addr, max = %STRING_MAX%) {
        let s = '';
        for (let i = 0; i < max; i++) { const c = this.readU16(addr + i * 2); if (c === 0) break; s += String.fromCharCode(c); }
        return s;
      }
      writeWString(addr, s) {
        const b = new Uint8Array((s.length + 1) * 2);
        const dv = new DataView(b.buffer);
        for (let i = 0; i < s.length; i++) dv.setUint16(i * 2, s.charCodeAt(i), true);
        this.write(addr, b);
      }
      readCString(addr, max = %STRING_MAX%) {
        let s = '';
        for (let i = 0; i < max; i++) { const c = this.readU8(addr + i); if (c === 0) break; s += String.fromCharCode(c); }
        return s;
      }
      writeCString(addr, s) {
        const b = new Uint8Array(s.length + 1);
        for (let i = 0; i < s.length; i++) b[i] = s.charCodeAt(i) & 0xff;
        this.write(addr, b);
      }
    }
    const __wceMem = new GuestView();

    /** Source text of an export (JSON profiles) -> function. */
    function __wceCompile(src) {
      const fn = new Function(`"use strict"; return (${src});`)();
      if (typeof fn !== 'function') throw new Error('not a function');
      return fn;
    }

    /** Resolvers of each pending call's ctx.next() promises, oldest first. */
    const __wceWaiting = new Map();

    function __wceResolveNext(id, ret) {
      const q = __wceWaiting.get(id);
      const resolve = q && q.shift();
      if (q && q.length === 0) __wceWaiting.delete(id);
      if (resolve) resolve(ret >>> 0);
    }

    /** A plugin result -> [ret, hasLastError, lastError]. */
    function __wceResult(r, lastError) {
      let ret = 0;
      if (typeof r === 'number') ret = r >>> 0;
      else if (typeof r === 'bigint') ret = Number(BigInt.asUintN(32, r));
      else if (typeof r === 'boolean') ret = r ? 1 : 0;
      else if (r && typeof r === 'object') {
        if (typeof r.ret === 'number') ret = r.ret >>> 0;
        if (typeof r.lastError === 'number') lastError = r.lastError >>> 0;
      }
      return [ret, lastError === undefined ? 0 : 1, lastError === undefined ? 0 : lastError];
    }

    /** A callable taking the call id and argument words and returning [ret, hasLastError, lastError, pending]. */
    function __wceExport(dll, name, fn, data) {
      return (id, args) => {
        let lastError;
        const ctx = {
          data, dll, name, mem: __wceMem,
          setLastError(code) { lastError = code >>> 0; },
          log(text) { __wceLog(`${dll}!${name}: ${text}`); },
          next() {
            return new Promise((resolve) => {
              const q = __wceWaiting.get(id) || [];
              q.push(resolve);
              __wceWaiting.set(id, q);
              __wceRequestNext(id);
            });
          },
        };
        const r = fn(ctx, ...args);
        if (r && typeof r.then === 'function') {
          Promise.resolve(r).then(
            (v) => __wceSettle(id, ...__wceResult(v, lastError)),
            (e) => __wceFail(id, `${dll}!${name} threw: ${e && e.message ? e.message : e}`),
          );
          return [0, 0, 0, 1];
        }
        return [...__wceResult(r, lastError), 0];
      };
    }

    /** Bytes (Uint8Array / ArrayBuffer / array) -> plain array of numbers. */
    function __wceBytes(v) {
      if (v instanceof ArrayBuffer) return Array.from(new Uint8Array(v));
      return Array.from(v);
    }
    """#
}
