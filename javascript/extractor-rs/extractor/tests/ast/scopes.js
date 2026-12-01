var hoisted = 1;
let lexical = 2;
const constant = 3;
outer: for (let i = 0, j = i; i < 10; i++) {
  inner: for (const k of [i, j]) {
    if (k) continue outer;
    else break inner;
  }
  let fn = () => i + lexical;
  function nested(a, { b, c: [d = 1, ...e] }, ...f) { return arguments.length + a + b + d + e + f; }
}
for (var x in { a: 1 }) { break; }
switch (hoisted) {
  case 1: let inSwitch = 1; break;
  default: { class Local {} }
}
try { throw 1; } catch ({ message }) { message; } finally { undeclared = 4; }
label: { break label; }
do { hoisted--; } while (hoisted > 0);
while (false) {}
with ({}) {}
const C = class Named extends Object { m() { return Named; } static s = this; field = this; };
(function iife(p = this) { var local; })();
var re = /a(b)?c/gi, str = "x" + "\\d+" + 'y', tag = String.raw`a${1}b`;
async function* gen() { yield* other(); await 1; for await (const v of gen()) {} }
function nt() { "use strict"; return new.target; }
label2: if (x) ;
obj?.a?.[b]?.(c);
a ??= b ||= c &&= d;
