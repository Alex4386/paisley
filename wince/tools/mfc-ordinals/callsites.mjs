// Shows the instructions right after each call an image makes to one import (to see which fields of a returned
// structure the caller reads). usage: node callsites.mjs <image> <dll> <ordinal|name> [after=4]
import { loadPe, thunkImport } from './pe.mjs';
import { execFileSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const [file, dll, what, afterS] = process.argv.slice(2);
const after = Number(afterS ?? 4);
const pe = loadPe(file);
const text = pe.secs.find((s) => s.name === '.text');
const stubs = new Set();
for (let a = text.va; a + 12 <= text.end; a += 4) {
  const imp = thunkImport(pe, a);
  if (imp && imp.dll === dll && String(imp.ord ?? imp.name) === what) stubs.add(a);
}
const here = path.dirname(fileURLToPath(import.meta.url));
let n = 0;
for (let a = text.va; a + 4 <= text.end; a += 4) {
  const w = pe.img.readUInt32LE(a);
  if ((w & 0x0f000000) !== 0x0b000000 || w >>> 28 === 0xf) continue;
  const t = a + 8 + (((w & 0xffffff) << 8) >> 6);
  if (!stubs.has(t)) continue;
  n++;
  const out = execFileSync(process.execPath, [path.join(here, 'dis.mjs'), file, String(a + 4), String(after * 4)]).toString();
  console.log(`-- call at ${a.toString(16)}\n${out.trimEnd()}`);
}
console.log(`${n} calls through ${[...stubs].map((s) => s.toString(16)).join(', ')}`);
