// Dumps vtables of the release MFC DLL with the names of the functions in their slots (from mfc/ordinals.rs and
// the DLL's own exports). A vtable ends at the first word that is not a code address.
// usage: node vtables.mjs <mfcce400.dll> <name=rva>...     e.g. CWnd=0x51400
import { loadPe } from './pe.mjs';
import { loadTables, annotator } from './adis.mjs';

const [file, ...specs] = process.argv.slice(2);
const pe = loadPe(file);
const ann = annotator(pe, 'mfcce400.dll', loadTables());
const text = pe.secs.find((s) => s.name === '.text');
for (const spec of specs) {
  const [name, at] = spec.split('=');
  const rva = Number(at);
  console.log(`== ${name} @${rva.toString(16)}`);
  for (let i = 0; ; i++) {
    const v = pe.u32(rva + i * 4) - pe.base;
    if (v < text.va || v >= text.end || (i > 0 && specs.some((s) => Number(s.split('=')[1]) === rva + i * 4))) break;
    console.log(`  +0x${(i * 4).toString(16).padStart(3, '0')} ${ann.target(v)}`);
  }
}
