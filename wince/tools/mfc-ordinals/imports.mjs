// Lists what an image imports from the MFC DLLs, with the names from hle/src/mfc/ordinals.rs.
// usage: node wince/tools/mfc-ordinals/imports.mjs <image.exe|dll> [...more images]
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadPe } from './pe.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));
const rs = fs.readFileSync(path.join(here, '..', '..', 'hle', 'src', 'mfc', 'ordinals.rs'), 'utf8');
const tables = new Map();
let cur = null;
for (const line of rs.split('\n')) {
  const d = /^\s+\("([a-z0-9]+\.dll)", &\[$/.exec(line);
  if (d) { cur = new Map(); tables.set(d[1], cur); continue; }
  const e = /^\s+\((\d+), "(.*)"\),$/.exec(line);
  if (e && cur) cur.set(Number(e[1]), e[2].replace(/\\"/g, '"').replace(/\\\\/g, '\\'));
}
for (const img of process.argv.slice(2)) {
  const pe = loadPe(img);
  console.log(`== ${path.basename(img)}`);
  const seen = new Set();
  for (const imp of pe.iat.values()) {
    const t = tables.get(imp.dll);
    if (!t) continue;
    const key = `${imp.dll}:${imp.ord ?? imp.name}`;
    if (seen.has(key)) continue;
    seen.add(key);
    console.log(`${imp.dll}\t${imp.ord ?? '-'}\t${imp.name ?? t.get(imp.ord) ?? '?'}`);
  }
}
