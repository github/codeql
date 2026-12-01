// @flow
var a: number = 1, b: ?string, c: Array<Map<string, number>>;
let d: { x: number, y?: string, [key: string]: mixed, (): void, m<T>(x: T): T };
const e: {| exact: boolean |} = { exact: true };
let f: (x: number, y?: string, ...rest: Array<any>) => void;
let g: <T>(x: T) => T = (x) => x;
let h: typeof a | 'lit' | 42 | -1 | true | null | this | * = null;
let i: [number, string,] & Object = [];
let j: { ...Spread, ...{ k: string }, ... } = {};
let k: number[][] = [];
let l: (number) => void, m: ((x: number) => void) | null;
let n: { @@iterator(): Iterator<number> };
let o: A.B.C<D> = p;
let q: & A & B, r: | A | B;
function fn<T, +U: Object = {}, -V>(x: T, y?: U, { z }: V = {}, ...rest: Array<T>): Promise<void> {
  return (x: any);
}
function checks(x: mixed): boolean %checks { return typeof x === 'string'; }
function checks2(x: mixed): %checks { return !!x; }
async function af(): Promise<void> {}
const arrow = async (x: number): Promise<number> => x;
const arrow2 = (x?: number, y: string): void => {};
const cast = ((x: any): string);
const opt = (x?) => x;
class C<+T, -U> extends D<T> implements I<T>, J {
  prop: T;
  static sprop: number = 1;
  +covariant: number;
  method<V>(x: V): V { return x; }
  get<W>(): W { return this.prop; }
  static m(): void {}
}
var obj = { m<T>(x: T): T { return x; }, +p: 1 };
for (const [x, y]: [number, number] of pairs) {}
