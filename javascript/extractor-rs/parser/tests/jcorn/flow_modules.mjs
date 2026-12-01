import type { A, B as C } from 'a';
import typeof D from 'd';
import { type E, typeof F, G } from 'e';
import type, { H } from 'h';
import { type } from 'i';
import { type as J } from 'j';
import {} from 'k';
import type * as K from 'k';
export type T = number;
export type { A, C } from 'a';
export type * from 'x';
export type * as NS from 'x';
export opaque type O = string;
export interface I {}
export const v: number = 1;
export function f(x: number): string { return ''; }
export class Cl<T> {}
export default (x: number): number => x;
