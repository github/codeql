#!/usr/bin/env node
// Synthetic test input: declarations, modules and classes.
import def, { a as b, type c, "str" as d } from "./m" with { type: "json" };
import * as ns from "./ns";
import type { T } from "./t";
import e = require("./e");
import f = ns.g.h;
export { b, d as "other" };
export * as all from "./all";
export * from "./star";
export type { T };
export default class {}
export = e;
export as namespace Lib;

declare module "ext" {
    export const x: number;
}
declare global {
    interface Window { y: string }
}
namespace A.B.C {
    export const z = 1;
}
export declare namespace D {
    type U = string;
}
module E {}

@decorate
@other.decorator(1)
export abstract class K<T extends object = {}> extends Base<T> implements I, ns.J<T> {
    static #count = 0;
    declare readonly prop?: string;
    definite!: number;
    [key: string]: unknown;
    @log accessor value = 1;
    constructor(private readonly p: number, public q = 2, @inject() r?: string) {
        super();
    }
    get v(): number { return this.p; }
    set v(x) {}
    static { K.#count++; }
    abstract m<U>(this: K<T>, u: U, ...rest: U[]): void;
    async *gen() { yield* other(); await null; }
    ["computed"]() {}
    ;
}

interface I extends ns.Base<string>, Other {
    (x: number): string;
    new (x: number): I;
    readonly [index: number]: string;
    method?(): void;
    prop: number;
}

const enum Color { Red, Green = "g", "Blue" = 3, [4] = 5 }
declare enum Fx { A }
export type Alias<T> = T extends (infer U)[] ? U : never;
function overload(x: string): void;
function overload(x: any) {}
export default function () {}
export function* g() {}
let [x1, , ...x2] = arr, { a1, b1: { c1 } = {}, ...r1 } = obj;
var v1 = 1, v2;
using res = getResource();
