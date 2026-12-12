---
category: breaking
---
* The `InputSig3` signature now uses language-defined `ArgumentPosition` and `ParameterPosition` types for invocation arguments and callable parameters, matched by a `parameterMatch` predicate. Argument type inference predicates also use `ArgumentPosition`. The signature no longer requires `Argument.getName` or `Parameter.getExternalName`.
