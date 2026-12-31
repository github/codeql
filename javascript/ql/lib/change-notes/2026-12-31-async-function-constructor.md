---
category: minorAnalysis
---
* The constructors of async and generator functions, such as `Object.getPrototypeOf(async function() {}).constructor` and `Reflect.getPrototypeOf(function*() {}).constructor`, are now recognized as code injection sinks.
