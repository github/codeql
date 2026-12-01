import def, { a as b, c } from "m";
export { b };
export * from "n";
export default function () { return def; }
function hoisted(x, y = x + 1, ...rest) {
  if (!(x && y) || rest.length) return;
  outer: for (let i = 0; i < x; i++) {
    inner: while (y--) {
      if (i % 2) continue outer;
      if (y > 10) break inner;
      do { y -= 2; } while (y > 5 && i);
    }
  }
  for (const k in x) { if (k) { break; } }
  for (const [p, q = 1] of rest) ;
  switch (x) {
    case 1:
    case 2: y = 3; break;
    default:
    case 3: y = 4;
    case 4:
  }
  try {
    if (x) throw new Error("e");
    return y ?? x;
  } catch ({ message }) {
    y ||= message;
  } finally {
    x &&= y;
    x ??= 0;
  }
  label: { break label; }
  with (x) { y; }
  var { u, v: [w] = [], ...others } = x, z;
  return (x, y) ? `t${x}u${y}` : tag`v${z}`;
}
function* gen() { const r = yield 1; yield* gen(); return r; }
async function asy(o) { await o?.p?.q(); o?.[0]?.(); return !o ? null : o.a.b; }
const arrow = (a, { b } = {}) => a?.b ?? b;
let obj = { m() {}, get g() { return 1; }, [b]: 2, ...c, s: [1, , ...c] };
x: for (;;) { if (obj) break x; else continue; }
new Foo(1, ...c);
delete obj.m, void 0, typeof obj, -1, ++obj.n;
if (0) {} else if ("") {} else if (null) {} else if (1n) {}
function declaredTwice() {}
{ function inBlock() {} }
