// Annotated disassembly of exports of a PE (release MFC): calls and literals are named from the ordinal tables
// (hle/src/api/ordinals.rs, ordinals_mangled.rs, mfc/ordinals.rs) and the PE's own exports.
// usage: node adis.mjs <pe> <ordinal|rva|va>... [--dll name]   (--dll: the PE's name in the tables; default file name)
//        node adis.mjs <pe> --imports-of <app.exe> [--from mfcce400.dll]   (every export the app imports)
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { loadPe, thunkImport } from './pe.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const src = path.join(here, '..', '..', 'hle', 'src');
export function loadTables() {
  const tables = new Map();
  for (const f of ['api/ordinals.rs', 'api/ordinals_mangled.rs', 'mfc/ordinals.rs']) {
    let cur = null;
    for (const line of fs.readFileSync(path.join(src, f), 'utf8').split('\n')) {
      const d = /^\s+\("([a-z0-9_]+\.dll)", &\[$/.exec(line);
      if (d) { cur = tables.get(d[1]) ?? new Map(); tables.set(d[1], cur); continue; }
      const e = /^\s+\((\d+), "(.*)"\),$/.exec(line);
      if (e && cur) cur.set(Number(e[1]), e[2].replace(/\\"/g, '"').replace(/\\\\/g, '\\'));
    }
  }
  return tables;
}

const objdump = execFileSync('xcrun', ['--find', 'llvm-objdump']).toString().trim();
function rawDis(pe, rva, n) {
  const code = pe.img.subarray(rva, rva + n);
  const shstr = Buffer.from('\0.text\0.shstrtab\0', 'latin1');
  const ehsz = 52, shsz = 40, codeOff = ehsz, strOff = codeOff + code.length, shOff = (strOff + shstr.length + 3) & ~3;
  const elf = Buffer.alloc(shOff + shsz * 3);
  elf.write('\x7fELF', 0, 'latin1'); elf[4] = 1; elf[5] = 1; elf[6] = 1;
  elf.writeUInt16LE(1, 16); elf.writeUInt16LE(40, 18); elf.writeUInt32LE(1, 20);
  elf.writeUInt32LE(shOff, 32); elf.writeUInt32LE(0x05000000, 36);
  elf.writeUInt16LE(ehsz, 40); elf.writeUInt16LE(shsz, 46); elf.writeUInt16LE(3, 48); elf.writeUInt16LE(2, 50);
  code.copy(elf, codeOff); shstr.copy(elf, strOff);
  const sh = (i, name, type, flags, addr, off, size) => { const o = shOff + i * shsz; elf.writeUInt32LE(name, o); elf.writeUInt32LE(type, o + 4); elf.writeUInt32LE(flags, o + 8); elf.writeUInt32LE(addr, o + 12); elf.writeUInt32LE(off, o + 16); elf.writeUInt32LE(size, o + 20); elf.writeUInt32LE(4, o + 32); };
  sh(1, 1, 1, 6, rva, codeOff, code.length);
  sh(2, 7, 3, 0, 0, strOff, shstr.length);
  const tmp = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'adis-')), 'code.elf');
  fs.writeFileSync(tmp, elf);
  return execFileSync(objdump, ['-d', '--triple=armv4t', '--no-show-raw-insn', tmp]).toString().split('\n')
    .map((l) => /^\s+([0-9a-f]+):\s+(.*)$/.exec(l)).filter(Boolean).map((m) => ({ rva: parseInt(m[1], 16), text: m[2].replace(/\s*@.*$/, '').replace(/<[^>]*>/g, '').trim() }));
}

export function annotator(pe, dllName, tables) {
  const own = tables.get(dllName) ?? new Map();
  const exp = new Map();
  for (const e of pe.exports) { const n = e.name ?? own.get(e.ord); if (n && !exp.has(e.rva)) exp.set(e.rva, `${e.ord}:${n}`); }
  const impName = (imp) => `${imp.dll}!${imp.name ?? tables.get(imp.dll)?.get(imp.ord) ?? '#' + imp.ord}`;
  const str = (rva) => {
    if (rva < 0 || rva + 4 > pe.size) return null;
    let a = '';
    for (let i = rva; i < pe.size && pe.img[i] >= 0x20 && pe.img[i] < 0x7f && a.length < 60; i++) a += String.fromCharCode(pe.img[i]);
    let w = '';
    for (let i = rva; i + 1 < pe.size && a.length < 2 && w.length < 60; i += 2) { const c = pe.img.readUInt16LE(i); if (c < 0x20 || c > 0xd7ff) break; w += String.fromCharCode(c); }
    if (w.length >= 3) return `L"${w}"`;
    if (a.length >= 4) return `"${a}"`;
    return null;
  };
  const name = (v) => {
    const rva = v - pe.base;
    if (rva < 0 || rva >= pe.size) return null;
    const imp = pe.iat.get(rva);
    if (imp) return `&${impName(imp)}`;
    if (exp.has(rva)) return exp.get(rva);
    const s = str(rva);
    return `${pe.secOf(rva) ?? '?'}:${rva.toString(16)}${s ? ' ' + s : ''}`;
  };
  const target = (t) => {
    const ti = thunkImport(pe, t);
    if (ti) return impName(ti);
    return exp.get(t) ?? `sub_${t.toString(16)}`;
  };
  return { exp, name, target, impName };
}

export function disFunc(pe, rva, ann) {
  const f = pe.funcAt.get(rva) ?? { rva, len: 0x40 };
  const lines = [];
  for (const ins of rawDis(pe, f.rva, f.len)) {
    let note = '';
    const bl = /^(bl|b)(\w*)\s+#?(-?0x[0-9a-f]+|\d+)$/.exec(ins.text);
    if (bl) { const t = Number(bl[3]); if (t < f.rva || t >= f.rva + f.len || bl[1] === 'bl') note = ann.target(t); }
    const lit = /\[pc, #(-?0x[0-9a-f]+|-?\d+)\]/.exec(ins.text);
    if (lit && /^ldr\b/.test(ins.text)) {
      const at = ins.rva + 8 + Number(lit[1]);
      if (at >= 0 && at + 4 <= pe.size) { const v = pe.img.readUInt32LE(at); note = `=0x${v.toString(16)} ${ann.name(v) ?? ''}`; }
    }
    lines.push(`  ${ins.rva.toString(16).padStart(6)}  ${ins.text.padEnd(34)}${note ? '; ' + note : ''}`);
  }
  return { f, lines };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const opt = (k) => { const i = args.indexOf(k); return i >= 0 ? args.splice(i, 2)[1] : null; };
  const dllOpt = opt('--dll'), appPath = opt('--imports-of'), from = opt('--from');
  const [file, ...what] = args;
  const pe = loadPe(file);
  const dll = (dllOpt ?? path.basename(file)).toLowerCase();
  const tables = loadTables();
  const ann = annotator(pe, dll, tables);
  const byOrd = new Map(pe.exports.map((e) => [e.ord, e]));
  let ords = [];
  if (appPath) {
    const app = loadPe(appPath);
    const seen = new Set();
    for (const imp of app.iat.values()) {
      if (imp.dll !== (from ?? dll) || seen.has(imp.ord ?? imp.name)) continue;
      seen.add(imp.ord ?? imp.name);
      ords.push(imp.ord ?? pe.exports.find((e) => e.name === imp.name)?.ord);
    }
  } else ords = what.map(Number);
  for (const w of ords) {
    const e = byOrd.get(w);
    let rva = e ? e.rva : w >= pe.base ? w - pe.base : w;
    const title = e ? `${e.ord} ${e.name ?? tables.get(dll)?.get(e.ord) ?? '?'}` : `rva ${rva.toString(16)}`;
    if (!pe.funcAt.has(rva)) { console.log(`== ${title}  (data at ${pe.secOf(rva)}:${rva.toString(16)})`); continue; }
    const { f, lines } = disFunc(pe, rva, ann);
    console.log(`== ${title}  rva ${rva.toString(16)} len ${f.len}`);
    console.log(lines.join('\n'));
  }
}
