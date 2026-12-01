import fs = require("fs");
export = fs;
declare function decl(x: number): void;
declare class DC { m(): void; }
declare namespace DN { const x: number; }
declare var dv: string;
namespace NS { export function f() { return g(); } function g() { return 1; } export const c = f(); }
module M.N { export let v = 1; }
enum Color { Red, Green = Red + 1, Blue = "b".length }
const enum CE { A = 1 }
@decorate class K<T> extends Base<T> implements I {
  @prop field!: T;
  constructor(private readonly p: number, @inject public q?: string) { super(); }
  @method m(@param a: number = 1): T { return this.field!; }
  abstract?: number;
}
abstract class Ab { abstract am(): void; static x = 1; }
let s = { a: 1 } satisfies object;
let t = <any>s as unknown as T;
function over(a: string): void;
function over(a: any) { }
type Alias = { a: number };
interface I { x: number; }
export * as ns from "mod";
let o = obj!.prop!.call()!;
