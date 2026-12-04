import csharp
import semmle.code.csharp.controlflow.Guards

from DefaultValueExpr value, string status
where
  value.getEnclosingCallable().getName() = "DefaultValues" and
  (
    Internal::nonNullValue(value) and status = "non-null"
    or
    not Internal::nonNullValue(value) and status = "not proven non-null"
  )
select value, status
