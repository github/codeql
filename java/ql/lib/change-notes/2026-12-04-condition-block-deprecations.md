---
category: deprecated
---
* The predicates `ConditionBlock.controls/2` and `ConditionBlock.getTestSuccessor/1` have been deprecated. Use `ConditionBlock.controls/3` and `ConditionBlock.getTestSuccessor/2`, which take the condition explicitly, instead. Preferably, use `Guard` and its member predicates instead.
