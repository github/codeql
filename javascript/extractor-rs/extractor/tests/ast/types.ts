import fs = require("fs");
type Elem<T> = T extends (infer U)[] ? U : T extends ReadonlyArray<infer V> ? V : never;
type Fn<A, R> = (a: A, ...rest: [first: string, second?: number]) => R;
type Ctor = new (x: number) => object;
type Both = { a: number } & { b: string };
type Either = "x" | 1 | true | null | undefined | 10n;
type Keys = keyof typeof config;
type Ro = readonly string[];
type Mapped<T> = { readonly [K in keyof T]?: T[K] };
type Tpl<S extends string> = `prefix-${S}-suffix`;
type Imported = import("./other").Thing;
type Paren = (string | number)[];
type Opt = [string, number?, ...boolean[]];

const config = { debug: true };

function isString(x: unknown): x is string {
  return typeof x === "string";
}

function assertDefined(x: unknown): asserts x {
  if (x === undefined) throw new Error();
}

function assertString(x: unknown): asserts x is string {}

interface Shape<T = number> extends Base<T> {
  readonly area: T;
  scale?(factor: T): void;
  [key: string]: unknown;
  (call: number): T;
  new (x: T): Shape<T>;
}

interface Base<T> {
  id: T;
}

abstract class Animal<T> implements Base<T> {
  static count = 0;
  #secret = 1;
  declare tag: string;
  opt?: number;
  definite!: string;
  abstract speak(): string;
  constructor(public readonly id: T, private name?: string) {}
  get label() { return this.name!; }
  set label(v) { this.name = v as string; }
  has(other: Animal<T>) { return #secret in other; }
}

enum Color { Red, Green = 2, Blue = Green + 1 }
const enum Flags { None = 0 }
declare enum Ambient { A }

namespace Outer.Inner {
  export const value = 1;
  export namespace Deep { export type T = number; }
}
namespace TypesOnly { export interface I {} }

declare module "ambient-module" {
  export function f(): void;
}

declare global {
  interface Window { extra: Shape; }
}

import type { Thing } from "./other";
import { type Other, value as v2 } from "./other";
export type { Thing };
export * as ns from "./other";
export = Color;

let n = <number>config.debug ? 1 : 2;
let s = config satisfies object;
let nn = config!.debug;
function generic<T extends object = {}>(this: Window, x: T, y = 2, @dec z?: string): T { return x; }
function overloaded(x: string): string;
function overloaded(x: any) { return x; }
declare function ambient(x: number): void;
declare let declared: number;
export default class {}
