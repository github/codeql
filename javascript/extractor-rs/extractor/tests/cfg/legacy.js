var a = [for (x of xs) if (x) x * 2];
var g = (for (x of xs) for (y of x) y);
function f() { for each (var v in obj) print(v); try { f(); } catch (e if e instanceof TypeError) { g(); } catch (e) { h(); } }
let (x = 1, y = 2) x + y;
let (z = 3) { z; }
var xml = <a b="c">{x}</a>;
xml.@attr; xml..child; xml.(child == 1); xml.*::name;
