import csharp
import semmle.code.csharp.controlflow.Guards

from MethodCall call, Guard guard, GuardValue value
where
  call.getTarget().getName() = "Sink" and
  guard instanceof PatternExpr and
  value.isMatch(_) and
  guard.valueControls(call.getBasicBlock(), value)
select call.getArgument(0), guard, value
