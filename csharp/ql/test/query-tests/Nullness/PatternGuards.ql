import csharp
import semmle.code.csharp.controlflow.Guards

from MethodCall call, string status
where
  call.getTarget().getName().regexpMatch("Observe(|Number|Result)") and
  (
    call.getArgument(1) instanceof NullGuardedExpr and status = "non-null"
    or
    not call.getArgument(1) instanceof NullGuardedExpr and status = "may be null"
  )
select call.getArgument(0), status
