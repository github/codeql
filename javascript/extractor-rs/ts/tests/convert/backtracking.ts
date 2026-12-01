// Synthetic test input: comments in the whitespace that Java matches with backtracking regexes.
export // the default theme
const theme = 1;
export //default
class A {}
export /* a */ default /* b */ class {}
export // nothing here
function f() {}
type T = import("./a" // see f()
  , { with: { "resolution-mode": "import" } }).X;
type U = import("./b" /* c */ ).Y;
export // /*
default function g() { return "*/ default "; }
type V = import("./c" // /*
).X<"*/)">;
