import unified
private import codeql.unified.internal.typeinference.TypeInference as T
private import codeql.unified.internal.typeinference.CallSignatures as Signatures

from CallExpr call, Callable target, int argument, int slot
where
  call.getFile().getBaseName() = "trailing-closures.swift" and
  target = T::resolveCallTarget(call) and
  exists(call.getArgument(argument)) and
  Signatures::argumentParameter(call, target, argument, slot)
select call, target, argument, slot
