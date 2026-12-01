label: for (var i = 0; i < 10; i++) { if (i) continue label; else break label; }
outer: inner: while (true) { do { break outer; } while (false) }
for (let [k, v] of m) ; for (const k in o) ; for (x of y) ; for (x.y in z) ; for (;;) break;
switch (x) { case 1: case 2: f(); break; default: g(); }
try { throw new Error("x"); } catch ({ message }) { } finally { }
try { } catch { }
with (o) { p; }
debugger;
if (a) function f() {} else function g() {}
let x = 1, y; const z = 2; var w;
let
q = 3;
using res = r;
function h(a = 1, { b }, [c], ...d) { "use strict"; return; }
