// Show an ordinal's neighbours (names) and the release function's literal/call tokens.
import fs from 'node:fs';
import { loadPe, armFeatures, classify, thunkImport } from './pe.mjs';
const [relPath, mapPath, ...ords] = process.argv.slice(2);
const R = loadPe(relPath);
const map = JSON.parse(fs.readFileSync(mapPath, 'utf8'));
const byOrd = new Map(map.map((x) => [x.ord, x]));
const named = new Map(R.exports.filter((e) => e.name).map((e) => [e.ord, e.name]));
const nameOf = (o) => named.get(o) ?? byOrd.get(o)?.name ?? '?';
const ordAt = new Map(); for (const x of map) if (x.name) ordAt.set(x.rva, x.name);
for (const os of ords) {
  const o = Number(os);
  console.log(`== ${o}`);
  for (let k = o - 3; k <= o + 3; k++) console.log(`   ${k === o ? '>' : ' '} ${k} ${nameOf(k)}`);
  const x = byOrd.get(o);
  const f = R.funcAt.get(x.rva);
  const ft = armFeatures(R, f);
  const toks = [];
  for (const v of ft.lits) { const c = classify(R, v); toks.push(c.kind === 'imp' ? `imp ${c.imp.dll}:${c.imp.ord ?? c.imp.name}` : c.kind === 'num' ? `#${v.toString(16)}` : `@${c.sec}:${(c.rva).toString(16)}${R.exports.find((e) => e.rva === c.rva && e.name) ? ' ' + R.exports.find((e) => e.rva === c.rva).name : ''}`); }
  for (const t of [...ft.calls, ...ft.jumps]) { const imp = thunkImport(R, t); toks.push(imp ? `call ${imp.dll}:${imp.ord ?? imp.name}` : `call ${t.toString(16)} ${ordAt.get(t) ?? ''}`); }
  console.log(`   rva ${x.rva.toString(16)} len ${f.len}:`, toks.join(' | '));
}
