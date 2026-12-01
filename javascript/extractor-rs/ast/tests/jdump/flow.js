// @flow
// Synthetic input for the loader tests.
type T<X> = { a: X, b?: ?string, [key: string]: number };
opaque type O = string;
function g<U>(x: U, ...rest: Array<number>): Promise<U> { return (x: any); }
class C<V> implements I { prop: V; static s: number = 1; }
declare function h(x: number): void;
export type { T };
