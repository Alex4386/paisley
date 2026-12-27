// Virtual function names from vtables: a class's release vtable (slot 0 = its GetRuntimeClass) is paired with its debug
// vtable slot by slot (CE MFC keeps AssertValid/Dump slots in release too).
import { armFeatures } from './pe.mjs';

function findVtables(pe) {
  const starts = new Set(pe.funcs.map((f) => f.rva));
  const res = new Map();
  for (const s of pe.secs) {
    if (['.text', '.pdata', '.reloc', '.rsrc'].includes(s.name)) continue;
    for (let a = s.va; a + 4 <= s.end; a += 4) {
      const v = pe.img.readUInt32LE(a) - pe.base;
      if (!starts.has(v)) continue;
      if (a - 4 >= s.va && starts.has(pe.img.readUInt32LE(a - 4) - pe.base)) continue;
      const slots = [];
      for (let b = a; b + 4 <= s.end; b += 4) { const w = pe.img.readUInt32LE(b) - pe.base; if (!starts.has(w)) break; slots.push(w); }
      if (slots.length >= 3) (res.get(slots[0]) ?? res.set(slots[0], []).get(slots[0])).push(slots);
    }
  }
  return res;
}

// Returns Map(release ordinal -> {name, strong}); strong = class anchored by a named classX export.
export function vtableNames(R, D, ordName) {
  const vR = findVtables(R), vD = findVtables(D);
  const nameOfD = new Map(D.exports.filter((e) => e.name).map((e) => [e.rva, e.name]));
  const ordsAt = new Map();
  for (const e of R.exports) if (!e.name) (ordsAt.get(e.rva) ?? ordsAt.set(e.rva, []).get(e.rva)).push(e.ord);
  const dbgGrc = new Map();
  for (const [rva, n] of nameOfD) { const m = /^\?GetRuntimeClass@(\w+)@@UBAPAUCRuntimeClass@@XZ$/.exec(n); if (m) dbgGrc.set(m[1], rva); }
  const relClassData = new Map(R.exports.filter((e) => e.name && /^\?class(\w+)@\1@@2UCRuntimeClass/.test(e.name)).map((e) => [e.rva + R.base, /^\?class(\w+)@/.exec(e.name)[1]]));
  const relGrc = new Map();
  for (const f of R.funcs) {
    if (f.len > 12) continue;
    for (const v of armFeatures(R, f).lits) {
      const c = relClassData.get(v);
      // GetRuntimeClass of X is slot 0 of some vtable; _GetBaseClass of a child returns &classX too but is no slot 0
      if (c && vR.has(f.rva)) relGrc.set(c, { rva: f.rva, strong: true });
    }
  }
  for (const [o, n] of ordName) {
    const m = /^\?GetRuntimeClass@(\w+)@@UBAPAUCRuntimeClass@@XZ$/.exec(n);
    const e = m && R.exports.find((x) => x.ord === o);
    if (e && !relGrc.has(m[1])) relGrc.set(m[1], { rva: e.rva, strong: false });
  }
  const got = new Map();
  for (const [cls, drva] of dbgGrc) {
    const rg = relGrc.get(cls);
    if (!rg) continue;
    const dv = vD.get(drva) ?? [], rv = vR.get(rg.rva) ?? [];
    if (dv.length !== 1 || rv.length !== 1) continue;
    const ds = dv[0], rs = rv[0];
    const n = Math.min(ds.length, rs.length);
    for (let i = 0; i < n; i++) {
      const name = nameOfD.get(ds[i]);
      if (!name) continue;
      for (const o of ordsAt.get(rs[i]) ?? []) {
        const cur = got.get(o);
        if (!cur) got.set(o, { names: new Set([name]), strong: rg.strong });
        else { cur.names.add(name); cur.strong &&= rg.strong; }
      }
    }
  }
  const out = new Map();
  for (const [o, v] of got) if (v.names.size === 1) out.set(o, { name: [...v.names][0], strong: v.strong });
  return out;
}
