// Dump words at an rva (vtable) with the names of the functions they point to; also print given ordinals' names.
// usage: node vtdump.mjs <pe> <map.json> <rva> <count> [ord...]
import fs from 'node:fs';
import { loadPe } from './pe.mjs';
const [pePath, mapPath, rvaS, nS, ...ords] = process.argv.slice(2);
const R = loadPe(pePath);
const m = JSON.parse(fs.readFileSync(mapPath, 'utf8'));
const byRva = new Map(m.filter((x) => x.name).map((x) => [x.rva, `${x.ord} ${x.name}`]));
for (const e of R.exports) if (e.name) byRva.set(e.rva, `${e.ord} ${e.name}`);
const rva = Number(rvaS);
for (let i = 0; i < Number(nS); i++) {
  const v = R.img.readUInt32LE(rva + i * 4) - R.base;
  console.log(String(i).padStart(3), `+0x${(i * 4).toString(16)}`, v.toString(16), byRva.get(v) ?? '');
}
for (const o of ords) console.log('ord', o, m.find((x) => x.ord === Number(o))?.name);
