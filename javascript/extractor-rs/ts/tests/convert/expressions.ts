// Synthetic test input: expressions, statements and types.
x = a?.b?.[c]?.(d) ?? e!;
y = new Foo<number>(1, ...args) as const satisfies Bar;
z = <any>w, z2 = typeof import("./mod"), z3 = import.meta.url, z4 = new.target;
[p, { q, r: [s] }, ...t] = u;
({ a = 1, ...b } = c);
for (const [k, v] of Object.entries(o)) for (k2 in o) for (let i = 0; i < 10; i++) continue;
label: while (true) { do { break label; } while (false); }
switch (n) { case 1: case 2: f(); break; default: g(); }
try { throw new Error("e"); } catch ({ message }) {} finally {}
if (a) b; else if (c) d; else { e; }
with (obj) {}
debugger;
const tmpl = tag<T>`a${1}b${`nested ${2}`}c`, raw = `\u{1F600} \x41`;
const re = /ab+c/gi, big = 123n, neg = -0x10, num = 1_000.5e-3, str = 'it\'s', bad = "\uD800";
const fn = async <T,>(x: T, y?: number): Promise<T> => x;
const obj2 = { a, b: 1, [c]: 2, get d() { return 1; }, set d(v) {}, m() {}, async *n() {}, ...rest };
let tuple: [a: string, b?: number, ...c: boolean[]] = [] as unknown as [string, number?];
let fnType: new (...args: any[]) => object;
let mapped: { readonly [K in keyof T]?: T[K] };
let lit: "a" | -1 | `t${string}` | true | null | undefined | void | never | unknown | bigint | symbol | object;
let pred: (x: unknown) => x is string;
let asserts: (x: unknown) => asserts x;
let unique: unique symbol;
let idx: T["key"][number];
let opt: readonly string[] & keyof typeof obj;
let it: import("./mod").A.B<string>;
let q2: typeof a.b.c<number>;
x = a, b, c;
x += 1; x ||= 2; x &&= 3; x ??= 4; x **= 2; x >>>= 1; x = y >> 2 >= z;
x = !a && ~b || +c - -d * void 0 / (delete e.f) % typeof g;
x++; --y;
async function af() { for await (const x of y) {} }
