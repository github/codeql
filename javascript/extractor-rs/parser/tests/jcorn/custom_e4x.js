<?xml version="1.0"?>
<?xml-stylesheet href="a.css"?>
// E4X operators (synthetic).
var a = x..y;
var b = x..@attr;
var c = x.@id;
var d = x.@[expr + 1];
var e = x.*;
var f = x.@*;
var g = x..*;
var h = x.(@id == 3);
var i = x.child.(name == "n")..leaf;
var j = @foo;
var k = @[bar];
var l = x.y.z;
var m = a.b().c..d;
@dec class C {}
var n = @dec1 @dec2 class {};
var o = @dec class {};
