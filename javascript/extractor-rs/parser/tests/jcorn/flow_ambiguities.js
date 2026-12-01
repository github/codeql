// explicit type arguments or comparisons
f<T>(x);
f<T>
(x);
a < b > c;
a < b > (c);
1 < b > (c);
(1) < b > (c);
-a < b > (c);
a + b < c > (d);
new C<T>();
new C<T>;
new C < D;
o.m<T, U>(x).n<V>();
// arrow return types in conditionals
var r1 = c ? (x): number => x : y;
var r2 = c ? (x) : y;
var r3 = c ? (x) : (y): z => w;
var r4 = c ? (x) /* comment */ : /* comment in speculation */ y;
var r5 = c ? (x, y) : z;
var r6 = (x): %checks => typeof x === 'string';
var r7 = c ? (x): string %checks => !!x : y;
var r8 = async (x): Promise<T> => x;
var r9 = async (x);
var v: void = void 0;
var w = (x: void) => void x;
