// Mozilla JavaScript 1.8 extensions (synthetic).
let (a = 1, b = 2) {
  print(a + b);
}
let (c = 3) print(c);
var v = let (d = 4) d * 2;
var o = let (e = 5) { e: e };
var squares = [x * x for (x of xs) if (x > 0)];
var pairs = [[k, w] for each (w in obj) for (k in obj)];
var post = [y for (y in obj)];
var arr = [1, , 3];
var arr2 = [, 1];
var arr3 = [...rest, 2];
var gen = (z + 1 for (z of zs));
var gen2 = (for (q of qs) q);
var gen3 = foo((t for (t in u)));
for each (var item in list) {
  sum += item;
}
for each (item in list) sum += item;
try {
  risky();
} catch (e if e instanceof TypeError) {
  handleType(e);
} catch (e if e.code == 1) {
} catch (e) {
  other(e);
} finally {
  cleanup();
}
try { a(); } catch (e if e) {}
try { a(); } catch { b(); }
function closure(x) x * 2;
var exprClosure = function (y) y + 1;
var obj2 = { m: function () 42 };
function notGen() {
  yield 1;
  var r = yield;
}
var n = new Foo(1, 2) { bar: 3 };
var n2 = new Foo { bar: 4 };
var n3 = new Foo
{ }
const k = 1;
