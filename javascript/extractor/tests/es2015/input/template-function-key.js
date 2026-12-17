var a = 1;
var s = `x${JSON.stringify({type: "t", function: {name: a}})}y`;
var t = `${{function: 1}}`;
var u = {function: function() { return 1; }, v: [1, function() {}]};
var w = `${u.function()}${{x: function() {}, function: 2}}`;
/re/.test(s);
const r = flag ? null : { x: 0, function: {} / 2 };
