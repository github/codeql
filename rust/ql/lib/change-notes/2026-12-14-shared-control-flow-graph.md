---
category: breaking
---
* The Rust control-flow graph now uses the shared CFG library. This changes the
  graph's node and basic-block structure and may affect custom CFG- and
  data-flow-based queries. The legacy `CfgNode`, `AstNode.getACfgNode()`,
  `ConditionBasicBlock`, `JoinBasicBlock`, and `JoinPredecessorBasicBlock` APIs
  are deprecated. AST-specific CFG node classes and APIs returning
  `ControlFlowNode` no longer expose the legacy `CfgNode.getScope()`,
  `CfgNode.getAPredecessor(SuccessorType)`, `CfgNode.isCondition()`,
  `CfgNode.isJoin()`, and `CfgNode.isBranch()` members. Use the corresponding
  shared control-flow APIs instead.
