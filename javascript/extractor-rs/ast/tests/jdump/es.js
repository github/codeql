#!/usr/bin/env node
// Synthetic input for the loader tests.
import def, { a as b, c } from "./m.js";
import * as ns from "./ns.js";
export { b as default2, c };
export * from "./all.js";
export default class K extends def {
  static #count = 0;
  #priv = 1;
  static { K.#count++; }
  constructor(x = 1, ...rest) { super(x); this.rest = rest; }
  get v() { return this.#priv; }
  set v(z) { this.#priv = z; }
  async *gen() { yield* [1, 2]; await null; }
  ["computed" + 1]() {}
}
/** @param {number} n */
function f({ p, q: [r, s = 2] = [], ...o }, n = 0x10, m = 1.5e3, big = 10n) {
  label: for (const k in o) { if (k) continue label; else break label; }
  for (let i of [1, , 3]) i?.x?.[0]?.(i);
  try { throw new Error(`t${n}\u{1F600}\uD800`); } catch ({ message }) { } finally { debugger; }
  switch (n) { case 1: case 2: return; default: n ??= 3; }
  do { n--; } while (n > 0 && !n || typeof n === "x");
  const re = /a[b-c]+(?<g>d)\1/giu, fn = async (a, b) => a ** b, o2 = { a, b() {}, get c() { return 1; }, ...o };
  new.target; import.meta.url; import("./dyn.js");
  return void delete o.p, n << 2 >>> 1, (n), "\x41\u00e9";
}
/* block */ var x = 1, y;
