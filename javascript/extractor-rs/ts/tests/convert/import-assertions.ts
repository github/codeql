// Synthetic test input: import assertions, which TypeScript 5.9 accepted and TypeScript 7 reports.
import data from "./data.json" assert { type: "json" };
export { other } from "./other.json" assert { type: "json" };
type T = typeof import("./types", { assert: { "resolution-mode": "import" } });
