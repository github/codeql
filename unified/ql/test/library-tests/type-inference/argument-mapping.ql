import unified
private import codeql.unified.internal.ParameterEx
private import codeql.unified.internal.ParameterPositions
private import codeql.unified.internal.typeinference.TypeInference as T

from CallExpr call, Callable target, int argument, int slot
where
  call.getFile().getBaseName() = "trailing-closures.swift" and
  target = T::resolveCallTarget(call) and
  exists(ParameterEx p, ParameterPosition pos |
    p.getCallable() = target and
    pos = p.getPosition() and
    slot = pos.getPosition() + 1 and
    typeInferenceParameterMatch(pos, getArgumentPosition(call, call.getArgument(argument)))
  )
select call, target, argument, slot
