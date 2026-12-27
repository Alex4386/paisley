// Names the NONAME exports of a release MFC DLL from its debug build.
// 1) unique code-similarity matches, 2) release ordinals follow case-insensitive name order in long runs: align the
// unknown ordinals between ordered anchors with the debug names between them (DP over code similarity), iterate.
// usage: node map.mjs <release.dll> <debug.dll> <dbgfiles.json> [app.exe] --json out.json
import fs from 'node:fs';
import { loadPe, armFeatures, classify, thunkImport } from './pe.mjs';
import { vtableNames } from './vt.mjs';

const args = process.argv.slice(2);
const ji = args.indexOf('--json');
const jsonOut = ji >= 0 ? args.splice(ji, 2)[1] : null;
const [relPath, dbgPath, filesPath, appPath] = args;
const R = loadPe(relPath), D = loadPe(dbgPath);
const key = (n) => n.toLowerCase();

const DEBUG_ONLY = /AssertValid@|^\?Dump@|AfxAssert|AfxTrace|afxTrace|AfxDump|afxDump|AfxCheckMemory|AfxDoForAllObjects|CMemoryState|AfxIsMemoryBlock|afxMemDF|AfxDiagnostic|AfxEnableMemoryTracking|AfxSetAllocHook|AfxDumpStack|DumpElements|^\?\?2@YAPAXIPBDH@Z|^\?\?2@YAPAXIHPBDH@Z|AfxOutputDebugString|DumpAllObjectsSince|AfxSetAllocStop|afxAllocStop|_AfxDebug/;
const inlRva = new Set();
{
  const rows = JSON.parse(fs.readFileSync(filesPath, 'utf8'));
  let last = null;
  for (const r of rows) { if (r.files.length) last = r.files[0]; const f = r.files[0] ?? last; if (f && /\.inl$|afxtls_\.h$/.test(f)) inlRva.add(r.rva); }
}

function strAt(pe, rva) {
  if (rva < 0 || rva + 2 > pe.size) return null;
  let s = '', a = rva;
  while (a < pe.size && pe.img[a] >= 0x20 && pe.img[a] < 0x7f && s.length < 80) s += String.fromCharCode(pe.img[a++]);
  if (s.length >= 3 && pe.img[a] === 0) return 'a:' + s;
  s = ''; a = rva;
  while (a + 1 < pe.size && pe.img[a] >= 0x20 && pe.img[a] < 0x7f && pe.img[a + 1] === 0 && s.length < 80) { s += String.fromCharCode(pe.img[a]); a += 2; }
  if (s.length >= 2 && pe.img[a] === 0 && pe.img[a + 1] === 0) return 'w:' + s;
  return null;
}
function side(pe) {
  const byRva = new Map(pe.exports.map((e) => [e.rva, e]));
  const fns = pe.funcs.filter((f) => f.arm).map((f) => ({ ...f, exp: byRva.get(f.rva) ?? null, ft: armFeatures(pe, f) }));
  return { pe, byRva, fns, fnAt: new Map(fns.map((f) => [f.rva, f])), match: new Map() };
}
const SR = side(R), SD = side(D);
const dataName = (S, rva) => { const e = S.byRva.get(rva); return e && e.name && S.pe.secOf(rva) !== '.text' ? e.name : null; };
function tokens(S, f) {
  const t = [];
  const call = (x) => {
    const imp = thunkImport(S.pe, x);
    if (imp) return t.push(`I:${imp.dll}:${imp.ord ?? imp.name}`);
    const m = S.match.get(x);
    if (m) return t.push('F:' + m);
  };
  for (const v of f.ft.lits) {
    const c = classify(S.pe, v);
    if (c.kind === 'imp') t.push(`I:${c.imp.dll}:${c.imp.ord ?? c.imp.name}`);
    else if (c.kind === 'num') { if (v !== 0) t.push('N:' + v); }
    else {
      const dn = dataName(S, c.rva);
      if (dn) { t.push('D:' + dn); continue; }
      const m = S.match.get(c.rva);
      if (m) { t.push('P:' + m); continue; }
      const s = strAt(S.pe, c.rva);
      if (s) t.push('S:' + s);
    }
  }
  for (const x of f.ft.calls) call(x);
  for (const x of f.ft.jumps) call(x);
  return t;
}
const bag = (list) => { const m = new Map(); for (const x of list) m.set(x, (m.get(x) ?? 0) + 1); return m; };

const relFns = R.exports.filter((e) => !e.name && SR.fnAt.has(e.rva)).map((e) => ({ ...SR.fnAt.get(e.rva), exp: e }));
const ordName = new Map();
const relByOrd = new Map(relFns.map((f) => [f.exp.ord, f]));
const dbgByName = new Map(SD.fns.filter((f) => f.exp?.name).map((f) => [f.exp.name, f]));
const how = new Map(); // release rva -> method

function assign(rf, name, method, score) {
  const df = dbgByName.get(name);
  ordName.set(rf.exp.ord, name); SR.match.set(rf.rva, name); if (df) SD.match.set(df.rva, name);
  how.set(rf.exp.ord, { method, score });
}

// similarity context, rebuilt each round
let ctx;
function buildCtx() {
  const rb = new Map(relFns.map((f) => [f.rva, bag(tokens(SR, f))]));
  const db = new Map([...dbgByName.values()].map((f) => [f.rva, bag(tokens(SD, f))]));
  const vr = new Map(), vd = new Map();
  for (const b of rb.values()) for (const k of b.keys()) vr.set(k, (vr.get(k) ?? 0) + 1);
  for (const b of db.values()) for (const k of b.keys()) vd.set(k, (vd.get(k) ?? 0) + 1);
  const N = rb.size + db.size;
  const w = (k) => (vr.has(k) && vd.has(k) ? Math.log(1 + N / (vr.get(k) + vd.get(k))) : 0);
  const norm = new Map();
  for (const [r, b] of [...rb, ...db]) { let s = 0; for (const [k, n] of b) s += w(k) * n; norm.set(r, s); }
  ctx = { rb, db, w, norm };
}
function sim(rf, df) {
  const a = ctx.rb.get(rf.rva), b = ctx.db.get(df.rva);
  const na = ctx.norm.get(rf.rva), nb = ctx.norm.get(df.rva);
  if (!na && !nb) return 0.5; // both featureless: neutral
  if (!na || !nb) return 0.1;
  let s = 0;
  for (const [k, n] of a) { const m = b.get(k); if (m) s += ctx.w(k) * Math.min(n, m); }
  return s / Math.sqrt(na * nb);
}
function rbag(f) { return ctx.rb.get(f.rva); }

// Phase A: unique mutual-best similarity
function phaseA() {
  let added = 0;
  const rc = relFns.filter((f) => !ordName.has(f.exp.ord) && ctx.norm.get(f.rva) >= 2);
  const dc = [...dbgByName.values()].filter((f) => !SD.match.has(f.rva) && !inlRva.has(f.rva) && !DEBUG_ONLY.test(f.exp.name));
  const index = new Map();
  for (const f of dc) for (const k of ctx.db.get(f.rva).keys()) if (ctx.w(k) > 0) (index.get(k) ?? index.set(k, []).get(k)).push(f);
  const rindex = new Map();
  for (const f of rc) for (const k of ctx.rb.get(f.rva).keys()) if (ctx.w(k) > 0) (rindex.get(k) ?? rindex.set(k, []).get(k)).push(f);
  const best = (bagx, idx, simf) => {
    const seen = new Set(); let b1 = null, s1 = 0, s2 = 0;
    for (const k of bagx.keys()) for (const g of idx.get(k) ?? []) { if (seen.has(g)) continue; seen.add(g); const v = simf(g); if (v > s1) { s2 = s1; s1 = v; b1 = g; } else if (v > s2) s2 = v; }
    return { b1, s1, s2 };
  };
  for (const rf of rc) {
    const r = best(ctx.rb.get(rf.rva), index, (g) => sim(rf, g));
    if (!r.b1 || r.s1 < 0.6 || r.s1 - r.s2 < 0.15 || SD.match.has(r.b1.rva)) continue;
    const back = best(ctx.db.get(r.b1.rva), rindex, (g) => sim(g, r.b1));
    if (back.b1 !== rf) continue;
    assign(rf, r.b1.exp.name, 'sim', r.s1); added++;
  }
  return added;
}

// Phase B: ordered alignment between anchors
const relData = R.exports.filter((e) => e.name);
const allOrds = R.exports.map((e) => e.ord).sort((a, b) => a - b);
function anchors() {
  const known = new Map();
  for (const e of relData) known.set(e.ord, e.name);
  for (const [o, n] of ordName) known.set(o, n);
  const ko = [...known.keys()].sort((a, b) => a - b);
  // longest increasing subsequence by key
  const tails = [], ti = [], prev = new Array(ko.length);
  ko.forEach((o, i) => {
    const k = key(known.get(o));
    let lo = 0, hi = tails.length;
    while (lo < hi) { const m = (lo + hi) >> 1; if (tails[m] < k) lo = m + 1; else hi = m; }
    tails[lo] = k; ti[lo] = i; prev[i] = lo ? ti[lo - 1] : null;
  });
  const seq = [];
  for (let i = ti[tails.length - 1]; i != null; i = prev[i]) seq.push(ko[i]);
  return { known, seq: seq.reverse() };
}
function phaseB(minSim) {
  const { known, seq } = anchors();
  const used = new Set(known.values());
  const cands = [...dbgByName.keys()].filter((n) => !used.has(n) && !DEBUG_ONLY.test(n) && !inlRva.has(dbgByName.get(n).rva)).sort((a, b) => (key(a) < key(b) ? -1 : key(a) > key(b) ? 1 : 0));
  const ck = cands.map(key);
  const lb = (k) => { let lo = 0, hi = ck.length; while (lo < hi) { const m = (lo + hi) >> 1; if (ck[m] < k) lo = m + 1; else hi = m; } return lo; };
  const ub = (k) => { let lo = 0, hi = ck.length; while (lo < hi) { const m = (lo + hi) >> 1; if (ck[m] <= k) lo = m + 1; else hi = m; } return lo; };
  let added = 0;
  for (let s = 0; s + 1 < seq.length; s++) {
    const a = seq[s], b = seq[s + 1];
    const U = allOrds.filter((o) => o > a && o < b && !known.has(o) && relByOrd.has(o)).map((o) => relByOrd.get(o));
    if (!U.length) continue;
    const C = cands.slice(ub(key(known.get(a))), lb(key(known.get(b)))).map((n) => dbgByName.get(n));
    if (!C.length) continue;
    // DP: align U (each must match or be skipped with penalty) to C (skips free)
    const n = U.length, m = C.length, SKIPU = -0.2;
    const S = Array.from({ length: n + 1 }, () => new Float64Array(m + 1));
    const P = Array.from({ length: n + 1 }, () => new Int8Array(m + 1));
    for (let i = 1; i <= n; i++) { S[i][0] = S[i - 1][0] + SKIPU; P[i][0] = 1; }
    for (let i = 1; i <= n; i++) for (let j = 1; j <= m; j++) {
      const v = sim(U[i - 1], C[j - 1]);
      let best = S[i - 1][j - 1] + v, p = 0;
      if (S[i][j - 1] > best) { best = S[i][j - 1]; p = 2; }
      if (S[i - 1][j] + SKIPU > best) { best = S[i - 1][j] + SKIPU; p = 1; }
      S[i][j] = best; P[i][j] = p;
    }
    const pairs = [];
    for (let i = n, j = m; i > 0 && j > 0;) { const p = P[i][j]; if (p === 0) { pairs.push([U[i - 1], C[j - 1]]); i--; j--; } else if (p === 1) i--; else j--; }
    const exact = n === m;
    for (const [u, c] of pairs) {
      const v = sim(u, c);
      if (exact ? v >= minSim * 0.5 : v >= minSim) { assign(u, c.exp.name, exact ? 'order-exact' : 'order-dp', v); added++; }
    }
  }
  return added;
}

const appNeed = new Set();
if (appPath) { const A = loadPe(appPath); for (const imp of A.iat.values()) if (imp.dll === relPath.split('/').pop().toLowerCase() && imp.ord) appNeed.add(imp.ord); }
const report = (tag, n) => {
  const app = relFns.filter((f) => appNeed.has(f.exp.ord) && ordName.has(f.exp.ord)).length;
  console.log(`${tag}: +${n} matched ${ordName.size}/${relFns.length} app ${app}/${appNeed.size}`);
};
const relOfOrd = new Map(relFns.map((f) => [f.exp.ord, f]));
function unassign(o) {
  const n = ordName.get(o);
  if (n == null) return;
  ordName.delete(o); how.delete(o);
  const f = relOfOrd.get(o);
  if (f && SR.match.get(f.rva) === n) SR.match.delete(f.rva);
  const df = dbgByName.get(n);
  if (df) SD.match.delete(df.rva);
}
function applyVt(strongOnly) {
  const vt = vtableNames(R, D, ordName);
  let added = 0, fixed = 0;
  const conflicts = [];
  for (const [o, v] of vt) {
    if (strongOnly && !v.strong) continue;
    const f = relOfOrd.get(o);
    if (!f) continue;
    const cur = ordName.get(o);
    if (cur === v.name) { how.set(o, { method: 'vtable', score: 1 }); continue; }
    if (cur && !v.strong) { conflicts.push(`${o} map=${cur} vt=${v.name}`); continue; }
    if (cur) { unassign(o); fixed++; }
    // the name may sit on another ordinal: free it
    for (const [o2, n2] of ordName) if (n2 === v.name && o2 !== o) { unassign(o2); fixed++; }
    assign(f, v.name, 'vtable', 1); added++;
  }
  console.log(`vtable(${strongOnly ? 'strong' : 'all'}): +${added} replaced ${fixed} weak conflicts ${conflicts.length}`);
  for (const c of conflicts.slice(0, 20)) console.log('   ', c);
}
function rounds(first) {
  for (let round = first; round < 40; round++) {
    buildCtx();
    const a = phaseA(); report(`round ${round} sim`, a);
    buildCtx();
    const b = phaseB(round < 3 ? 0.7 : round < 6 ? 0.5 : 0.35); report(`round ${round} order`, b);
    if (!a && !b && round >= 6) break;
  }
}
applyVt(true);
rounds(0);
applyVt(false);
rounds(3);
applyVt(false);
// sanity: GetRuntimeClass@X must reference classX
let rtOk = 0, rtBad = [];
for (const f of relFns) {
  const n = ordName.get(f.exp.ord);
  const m = n && /^\?GetRuntimeClass@(\w+)@@/.exec(n);
  if (!m) continue;
  const toks = rbag(f);
  if ([...toks.keys()].some((k) => k.startsWith(`D:?class${m[1]}@${m[1]}@@`))) rtOk++; else rtBad.push(`${f.exp.ord} ${n}`);
}
console.log('GetRuntimeClass check ok', rtOk, 'bad', rtBad.length, rtBad.slice(0, 10));
const out = relFns.map((f) => ({ ord: f.exp.ord, rva: f.rva, name: ordName.get(f.exp.ord) ?? null, ...(how.get(f.exp.ord) ?? {}), app: appNeed.has(f.exp.ord) })).sort((a, b) => a.ord - b.ord);
if (jsonOut) fs.writeFileSync(jsonOut, JSON.stringify(out, null, 1));
