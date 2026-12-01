class A extends (B, C) {
  constructor(x) { super(x); }
  static s = 1;
  #p = 2;
  q;
  [computed] = 3
  static { init(); }
  static #m() { return this.#p; }
  get g() { return 1; }
  set g(v) {}
  static async *gen() {}
  async m() {}
  'str'() {}
  42() {}
  get() {}
  static() {}
  @dec field = 1;
  @dec.a(1) @(b) method() {}
}
@outer class D {}
const F = class G {};
const H = @dec class {};
