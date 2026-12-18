---
category: deprecated
---
* The classes `ConditionNode` and `ConditionBlock` have been deprecated. Use `Guard` from `semmle.code.java.controlflow.Guards` instead. Use `Guard.controls` to determine which blocks a condition controls, and `Guard.hasBranchEdge` to identify its true and false successor edges.
