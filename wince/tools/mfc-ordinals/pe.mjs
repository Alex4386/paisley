// Minimal WinCE ARM PE reader for export matching: image layout, exports, imports (IAT slots), .pdata functions,
// and per-function ARM features (literal-pool constants, BL/B targets).
import fs from 'node:fs';

export function loadPe(file) {
  const buf = fs.readFileSync(file);
  const pe = buf.readUInt32LE(0x3c);
  const nsec = buf.readUInt16LE(pe + 6);
  const optSize = buf.readUInt16LE(pe + 20);
  const opt = pe + 24;
  const base = buf.readUInt32LE(opt + 28);
  const size = buf.readUInt32LE(opt + 56);
  const hdr = buf.readUInt32LE(opt + 60);
  const img = Buffer.alloc(size);
  buf.copy(img, 0, 0, Math.min(hdr, buf.length));
  const secs = [];
  for (let i = 0, s = opt + optSize; i < nsec; i++, s += 40) {
    const name = buf.toString('latin1', s, s + 8).replace(/\0+$/, '');
    const vsize = buf.readUInt32LE(s + 8), va = buf.readUInt32LE(s + 12);
    const rsize = buf.readUInt32LE(s + 16), raw = buf.readUInt32LE(s + 20);
    const n = Math.min(rsize, vsize || rsize, size - va);
    if (n > 0 && raw) buf.copy(img, va, raw, raw + n);
    secs.push({ name, va, end: va + Math.max(vsize, rsize) });
  }
  const dd = (i) => ({ rva: buf.readUInt32LE(opt + 96 + i * 8), size: buf.readUInt32LE(opt + 100 + i * 8) });
  const u32 = (rva) => img.readUInt32LE(rva);
  const cstr = (rva) => { let e = rva; while (img[e]) e++; return img.toString('latin1', rva, e); };
  const secOf = (rva) => secs.find((s) => rva >= s.va && rva < s.end)?.name ?? null;

  // exports
  const exports = [];
  const ed = dd(0);
  if (ed.rva) {
    const ordBase = u32(ed.rva + 16), nf = u32(ed.rva + 20), nn = u32(ed.rva + 24);
    const fa = u32(ed.rva + 28), na = u32(ed.rva + 32), oa = u32(ed.rva + 36);
    const names = new Map();
    for (let i = 0; i < nn; i++) names.set(img.readUInt16LE(oa + i * 2), cstr(u32(na + i * 4)));
    for (let i = 0; i < nf; i++) {
      const rva = u32(fa + i * 4);
      if (rva) exports.push({ ord: ordBase + i, rva, name: names.get(i) ?? null });
    }
  }
  // imports: IAT slot rva -> {dll, ord|name}
  const iat = new Map();
  const id = dd(1);
  if (id.rva) {
    for (let d = id.rva; u32(d + 12); d += 20) {
      const dll = cstr(u32(d + 12)).toLowerCase();
      const ilt = u32(d) || u32(d + 16), slots = u32(d + 16);
      for (let k = 0; ; k++) {
        const e = u32(ilt + k * 4);
        if (!e) break;
        const imp = e & 0x80000000 ? { dll, ord: e & 0xffff } : { dll, name: cstr((e & 0x7fffffff) + 2) };
        iat.set(slots + k * 4, imp);
      }
    }
  }
  // .pdata: ARM CE entries are (begin VA, flags): bits 8..29 = length in instructions, bit 30 = 32-bit code
  const funcs = [];
  const pd = dd(3);
  for (let p = pd.rva; p < pd.rva + pd.size; p += 8) {
    const begin = u32(p) - base, w = u32(p + 4);
    const arm = (w >>> 30) & 1;
    const len = ((w >>> 8) & 0x3fffff) * (arm ? 4 : 2);
    funcs.push({ rva: begin, len, arm: !!arm });
  }
  funcs.sort((a, b) => a.rva - b.rva);
  const funcAt = new Map(funcs.map((f) => [f.rva, f]));
  return { file, buf, img, base, size, secs, exports, iat, funcs, funcAt, u32, cstr, secOf };
}

// Features of one ARM function: literal constants (as RVAs when they point into the image), calls.
export function armFeatures(pe, f) {
  const lits = [], calls = [], jumps = [];
  if (!f.arm) return { lits, calls, jumps };
  for (let a = f.rva; a < f.rva + f.len; a += 4) {
    const w = pe.img.readUInt32LE(a);
    const cond = w >>> 28;
    if (cond === 0xf) continue;
    if ((w & 0x0f7f0000) === 0x051f0000) { // LDR Rd, [PC, #+-imm12]
      const imm = w & 0xfff, up = (w >>> 23) & 1;
      const at = a + 8 + (up ? imm : -imm);
      if (at >= 0 && at + 4 <= pe.size) lits.push(pe.img.readUInt32LE(at));
    } else if ((w & 0x0e000000) === 0x0a000000) { // B / BL
      const off = ((w & 0xffffff) << 8) >> 6;
      const t = a + 8 + off;
      if ((w >>> 24) & 1) calls.push(t); else if (t < f.rva || t >= f.rva + f.len) jumps.push(t);
    }
  }
  return { lits, calls, jumps };
}

// The import a call target stands for, when it is an import thunk (`ldr rX, =__imp_Y` ... `ldr pc, [rX]`).
export function thunkImport(pe, t) {
  if (t < 0 || t + 8 > pe.size) return null;
  const w = pe.img.readUInt32LE(t);
  if ((w & 0x0f7f0000) !== 0x051f0000) return null;
  const imm = w & 0xfff, up = (w >>> 23) & 1;
  const at = t + 8 + (up ? imm : -imm);
  if (at < 0 || at + 4 > pe.size) return null;
  const v = pe.img.readUInt32LE(at) - pe.base;
  const imp = pe.iat.get(v);
  if (!imp) return null;
  const w2 = pe.img.readUInt32LE(t + 4);
  if ((w2 & 0x0ff0f000) === 0x0590f000) return imp; // LDR PC, [Rn, #imm]
  // LDR Rx, [Rx] ; BX Rx
  const w3 = pe.img.readUInt32LE(t + 8);
  return (w2 & 0x0ff00fff) === 0x05900000 && (w3 & 0x0ffffff0) === 0x012fff10 ? imp : null;
}

// A literal as a symbolic token: import, image address (section-tagged), or number.
export function classify(pe, v) {
  const rva = v - pe.base;
  if (rva >= 0 && rva < pe.size) {
    const imp = pe.iat.get(rva);
    if (imp) return { kind: 'imp', imp, rva };
    return { kind: 'addr', rva, sec: pe.secOf(rva) };
  }
  return { kind: 'num', v };
}
