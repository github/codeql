import unified
private import codeql.unified.internal.ParameterEx
private import codeql.unified.internal.ParameterPositions
private import codeql.unified.internal.typeinference.TypeInference as T

from CallExpr call, Callable target, boolean matches, string mapping
where
  call.getFile().getBaseName() = "test.swift" and
  target.getFile().getBaseName() = "test.swift" and
  (
    target.(FunctionDeclaration).getName() = call.getCallee().(Identifier).getValue()
    or
    target.(ConstructorDeclaration).getEnclosingClass().getName() =
      call.getCallee().(Identifier).getValue()
  ) and
  (if target = T::resolveCallTarget(call) then matches = true else matches = false) and
  mapping =
    concat(int argument, int slot |
      exists(ParameterEx p, ParameterPosition pos |
        p.getCallable() = target and
        pos = p.getPosition() and
        (if p.isParameter() then slot = pos.getPosition() + 1 else slot = pos.getPosition()) and
        typeInferenceParameterMatch(pos, getArgumentPosition(call, call.getArgument(argument)))
      )
    |
      argument + "->" + slot, ", " order by argument, slot
    )
select call, target, matches, mapping
