---
category: breaking
---
* `SsaDefinition` and `SsaSourceVariable` now include synthetic temporary variables created for `defer` statements and unnamed `return` values. `SsaSourceVariable` no longer extends `LocalVariable`; use `SsaSourceVariable.asLocalVariable()` to obtain the underlying `LocalVariable` when one exists.
* For `defer` calls, `DataFlow::CallNode.getArgument`, `getSyntacticArgument`, and `getCalleeNode`, as well as `DataFlow::MethodCallNode.getReceiver`, now return synthetic `InstructionNode`s rather than `ExprNode`s. In functions containing `defer`, `DataFlow::ResultNode` for unnamed `return` values also returns synthetic `InstructionNode`s rather than `ExprNode`s.
