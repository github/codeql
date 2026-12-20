import unified
private import codeql.unified.internal.typeinference.CallSignatures as Signatures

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
  (if Signatures::matchesCall(call, target) then matches = true else matches = false) and
  mapping =
    concat(int argument, int slot |
      exists(call.getArgument(argument)) and
      Signatures::argumentParameter(call, target, argument, slot)
    |
      argument + "->" + slot, ", " order by argument, slot
    )
select call, target, matches, mapping
