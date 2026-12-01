//! Node.js module and ES2015 module detection on parsed sources.
//!
//! Port of the Java extractor's `NodeJSDetectorTests` and `ES2015DetectorTests`: sources parsed
//! with jcorn in `AutoBuild`'s configuration (as `.jsx`, as a script and as a module
//! respectively) and checked with `NodeJSDetector`/`ES2015Detector`.

use codeql_js_extractor::extract::ast::{looks_like_es2015, looks_like_nodejs};
use codeql_js_parser::jcorn::{Config, SourceType, parse};

fn check(source: &str, source_type: SourceType, expected: bool) {
    let result = parse(&Config::new(true), source_type, ".jsx", source.into()).unwrap();
    let root = result.root.expect("an AST");
    let actual = match source_type {
        SourceType::Module => looks_like_es2015(&result.ast, root),
        _ => looks_like_nodejs(&result.ast, root),
    };
    assert_eq!(actual, expected, "{source}");
}

fn is_nodejs(source: &str, expected: bool) {
    check(source, SourceType::Script, expected);
}

fn is_es2015(source: &str, expected: bool) {
    check(source, SourceType::Module, expected);
}

#[test]
fn nodejs_modules() {
    for source in [
        "require('fs');",
        "var fs = require('fs');",
        "var foo, fs = require('fs');",
        "\"use strict\"; require('fs');",
        "/** My awesome package.\n* (C) me.\n*/\n\nvar isArray = require(\"isArray\");",
        "exports.foo = 0; console.log('Hello, world!');",
        "module.exports.foo = 0; console.log('Hello, world!');",
        "module.exports = {}; console.log('Hello, world!');",
        "console.log('Hello, world!'); exports.foo = 0;",
        "console.log('Hello, world!'); module.exports.foo = 0;",
        "console.log('Hello, world!'); module.exports = {};",
        "mystuff = module.exports = {}; mystuff.foo = 0;",
        "var mystuff = module.exports = exports = {}; mystuff.foo = 0;",
        "console.log('Hello, world!'); var fs = require('fs');",
        "console.log('Hello'); exports.foo = 0; console.log('world!');",
        "var foo = require('./b').foo;",
        "module.exports = require('./e');",
        "var fs; fs = require('fs');",
        "let fs = require('fs');",
        "let fs; fs = require('fs');",
        "const fs = require('fs');",
        ";(function() { require('fs'); })()",
        "!function() { require('fs'); }()",
        "if (typeof define !== 'function') define = require('amdefine')(module, require);",
        "var readFileSync = require('fs').readFileSync;",
        "var fs;try {  fs = require('graceful-fs');} catch(e) {  fs = require('fs');}",
        "var fs;if (useGracefulFs) {  fs = require('graceful-fs');} else {  fs = require('fs');}",
        "var foo = require('foo')();",
        "var foo = require('foo').bar();",
    ] {
        is_nodejs(source, true);
    }
}

#[test]
fn not_nodejs_modules() {
    for source in [
        "(function(define) {\n  define(function (require, exports, module) {\n    \
         var b = require('b');\n    return function () {};\n  });\n}(\n  \
         typeof module === 'object' && module.exports && typeof define !== 'function' ?\n  \
         function (factory) { module.exports = factory(require, exports, module); } :\n  \
         define\n));",
        "(function(require) { require('fs'); })(myRequire);",
        "require(['foo'], function(foo) { });",
    ] {
        is_nodejs(source, false);
    }
}

#[test]
fn es2015_modules() {
    is_es2015("import * as fs from 'fs';", true);
    is_es2015("export function foo() { };", true);
    is_es2015("import('fs');", true);
    is_es2015("var fs = import('fs');", true);
    is_es2015("import('o').then((o) => {});", true);
    is_es2015(
        "/*\n  import * from 'fs';\n*/\nconst fs = require('fs');",
        false,
    );
}
