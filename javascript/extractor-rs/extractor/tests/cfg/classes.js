class A { }
class B extends A { f = 1; static s = 2; #p = 3; g; constructor() { super(); this.x = 1; } m() { return this.#p; } static { B.t = 1; } }
class C { a = 1; b = this.a; }
class D extends C { c = 1; }
export default class { m() {} }
const E = class Named extends (B, A) { static [Symbol.iterator]() {} };
const F = class {};
const G = class extends A {};
