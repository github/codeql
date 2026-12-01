type T1 = number;
type T2<A, B = string> = | A | B;
type T3 = & A & B;
opaque type O1 = string;
opaque type O2: Super = string;
interface I1 { m(): void }
interface I2<T> extends I1, Other<T> { p: T }
declare var dv: number;
declare function df<T>(x: T): T;
declare class DC<T> extends Base<T> mixins M { static m(): void; p: T }
declare module 'mod' {
  declare var x: number;
  declare export function f(): void;
  import type { T } from 'other';
  import typeof U from 'other';
}
declare module M { declare module.exports: { f(): void }; }
declare module.exports: number;
declare type DT = string;
declare opaque type DO: string;
declare interface DI { x: number }
declare export default class DEC {}
declare export default (x: number) => void;
declare export var dev: number;
declare export opaque type DEO;
declare export { a, b } from 'c';
declare export * from 'd';
declare export type DET = number;
declare export interface DEI {}
declare = 1;
type = 2;
interface = 3;
opaque = 4;
