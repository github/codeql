// Synthetic input for the loader tests.
import fs = require("fs");
import type { X } from "./x";
export = ns;
declare global { interface Window { w: number } }
declare module "mod" { export const m: number; }
namespace ns.inner { export enum E { A = 1, B = A << 1, C = "c" } }
abstract class A<T extends object = {}> implements I<T> {
  private readonly x?: number;
  protected static y!: string;
  declare z: number;
  constructor(public p: number, @dec() q?: string) { super(); }
  abstract m(this: A<T>, ...r: [a: number, b?: string, ...c: boolean[]]): asserts r is never;
  @dec get g(): unique symbol { return null!; }
  overload(a: string): void;
  overload(a: any) {}
}
type M<T> = { readonly [K in keyof T as `get${string & K}`]-?: T[K] extends infer U extends string ? U : never };
type F = new (...args: any[]) => typeof import("./x").X | (() => void) & { a: 1n; b: -1; c: `x${number}` };
let v = <string>w satisfies string as unknown as Array<string>;
let n = obj!.prop!;
function isS(x: unknown): x is string { return typeof x === "string"; }
const o = { "\uD800": 1, [Symbol.iterator]: 2 } as const;
enum Empty {}
