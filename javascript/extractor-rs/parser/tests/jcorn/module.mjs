import a, { b, c as d, "e" as f, default as g } from "m";
import * as ns from "n" with { type: "json" };
import {} from "empty";
import "side-effect" assert { type: "css" };
import defer * as lazy from "lazy";
export { a, b as "string name", c as default };
export * from "all";
export * as nsx from "nsx";
export v, { w } from "ext";
export default async function f() {}
export const x = 1, [y] = z, { q: r } = s;
export class K {}
export function fn() {}
export { t } from "u";
import.meta.url;
import("dyn", { with: {} });
module legacy from "legacy";
