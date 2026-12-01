// Expressions of every precedence level.
a = b ? c : d, e += f **= 2, g ||= h, i &&= j, k ??= l;
x = !y + -z * ~w / v % u - t << 1 >> 2 >>> 3 < 4 > 5 <= 6 >= 7 == 8 != 9 === 10 !== 11 & 12 ^ 13 | 14 && 15 || 16 ?? 17;
o = typeof p, void q, delete r.s, ++t, u--, (-v) ** 2, 2 ** -v;
w = a?.b?.[c]?.(d), new X.Y(1)(2), new.target, new Z;
f = function* g() { yield; yield* h(); const s = function.sent; }, async () => await i;
k = async function () { for await (const x of y) {} }, async (a, b) => a, async x => x;
l = (m, n = 1, ...o) => ({ ...m, n, [o]: 1, get p() { return 1; }, set p(v) {}, async *q() {}, 'r': 2, 3: 4 });
[a, , b = 1, ...c] = d; ({ a, b: { c = 2 }, ...e } = f);
t = tag`a${b}c${d}e`, `plain`, `x\
y`;
r = /a[/]b/gimsuy, 1 / 2 / 3, 0x1F, 0o17, 0b11, 017, 0.0, 1_000_000, 1.5e-3, .5, 10n, 0xFFn, 1e21;
s = "\x41\u0042\u{43}\101\0\n\r\t\b\v\f\'\"\\\
", '\uD800', "\u{1F600}";
v = this, super_ = 1, #priv in obj, a::b.c, ::d.e;
(((x))); (a, b); (a, b) => 1; async (x) => x;
