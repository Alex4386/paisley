// Lists the MFC message maps of an image: AFX_MSGMAP {pfnGetBaseMap, lpEntries} with AFX_MSGMAP_ENTRY
// {nMessage, nCode, nID, nLastID, nSig, pfn} records ending in an all-zero one. Also counts the signatures used.
// usage: node msgmaps.mjs <image>
import { loadPe } from './pe.mjs';

const pe = loadPe(process.argv[2]);
const text = pe.secs.find((s) => s.name === '.text');
const inText = (v) => v - pe.base >= text.va && v - pe.base < text.end;
const inImage = (v) => v - pe.base >= 0 && v - pe.base < pe.size;
const sigs = new Map();
for (const s of pe.secs.filter((x) => x.name !== '.text' && x.name !== '.reloc' && x.name !== '.rsrc')) {
  for (let a = s.va; a + 8 <= s.end && a + 8 <= pe.size; a += 4) {
    const fn = pe.u32(a), ents = pe.u32(a + 4);
    if (!inText(fn) || !inImage(ents)) continue;
    const list = [];
    let ok = false;
    for (let e = ents - pe.base; e + 24 <= pe.size && list.length < 200; e += 24) {
      const r = [0, 4, 8, 12, 16, 20].map((o) => pe.u32(e + o));
      if (r.every((x) => x === 0)) { ok = list.length > 0; break; }
      const [msg, , , , sig, pfn] = r;
      if (msg > 0xffff || !inText(pfn) || (sig > 60 && !inImage(sig))) break;
      list.push(r);
    }
    if (!ok) continue;
    console.log(`map @${a.toString(16)} base() ${(fn - pe.base).toString(16)} entries @${(ents - pe.base).toString(16)}`);
    for (const [msg, code, id, last, sig, pfn] of list) {
      const sigS = sig > 60 ? `&${(sig - pe.base).toString(16)}` : String(sig);
      sigs.set(sigS, (sigs.get(sigS) ?? 0) + 1);
      console.log(`  msg 0x${msg.toString(16)} code ${code | 0} id ${id}${last !== id ? '-' + last : ''} sig ${sigS} pfn ${(pfn - pe.base).toString(16)}`);
    }
  }
}
console.log('signatures:', [...sigs].map(([k, v]) => `${k}x${v}`).join(' '));
