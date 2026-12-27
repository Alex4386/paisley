// For each debug export, the source file names (THIS_FILE strings) its code references; then file ranges by RVA.
import fs from 'node:fs';
import { loadPe, armFeatures } from './pe.mjs';
const D = loadPe(process.argv[2]);
const out = process.argv[3];
const byRva = new Map(D.exports.map((e) => [e.rva, e]));
const fileOf = (v) => {
  const rva = v - D.base;
  if (rva < 0 || rva >= D.size) return null;
  let s = '', a = rva;
  while (a < D.size && D.img[a] >= 0x20 && D.img[a] < 0x7f && s.length < 120) s += String.fromCharCode(D.img[a++]);
  return D.img[a] === 0 && /\.(cpp|inl|h)$/i.test(s) ? s.split(/[\\/]/).pop().toLowerCase() : null;
};
const rows = [];
for (const f of D.funcs) {
  const ft = armFeatures(D, f);
  const files = [...new Set(ft.lits.map(fileOf).filter(Boolean))];
  const e = byRva.get(f.rva);
  rows.push({ rva: f.rva, name: e?.name ?? null, files });
}
// assign each function the file of the nearest function with one (objects are contiguous)
let last = null;
const runs = [];
for (const r of rows) {
  if (r.files.length) last = r.files[0];
  if (!runs.length || runs.at(-1).file !== (r.files[0] ?? runs.at(-1).file)) runs.push({ file: r.files[0] ?? last, start: r.rva, n: 0 });
  runs.at(-1).n++;
}
const counts = {};
for (const r of runs) counts[r.file] = (counts[r.file] ?? 0) + r.n;
console.log(Object.entries(counts).sort((a, b) => b[1] - a[1]).slice(0, 60).map(([f, n]) => `${f}:${n}`).join('  '));
fs.writeFileSync(out, JSON.stringify(rows));
