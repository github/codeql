import csharp
import ControlFlow

query predicate negationBranches(Expr label, boolean reachable) {
  exists(MethodCall call |
    call.getFile().getStem() = "Negations" and
    call.getTarget().getName() = "Sink" and
    label = call.getArgument(0) and
    if call.isLive() then reachable = true else reachable = false
  )
}

query predicate negationOutcomes(NotPatternExpr pattern, boolean matches, boolean fails) {
  pattern.getFile().getStem() = "Negations" and
  pattern.isLive() and
  (
    if exists(ControlFlowNode node | node.isAfterMatch(pattern))
    then matches = true
    else matches = false
  ) and
  (
    if exists(ControlFlowNode node | node.isAfterNonMatch(pattern))
    then fails = true
    else fails = false
  )
}

query predicate sliceOutcomes(
  SlicePatternExpr pattern, boolean reachesChild, boolean directFailure, boolean matches,
  boolean fails, boolean childFailure
) {
  pattern.getFile().getStem() = "Slices" and
  pattern.isLive() and
  (if pattern.getPattern().isLive() then reachesChild = true else reachesChild = false) and
  (
    if
      exists(ControlFlowNode before, ControlFlowNode after |
        before.isBefore(pattern) and
        before.getASuccessor() = after and
        after.isAfterNonMatch(pattern)
      )
    then directFailure = true
    else directFailure = false
  ) and
  (
    if exists(ControlFlowNode node | node.isAfterMatch(pattern))
    then matches = true
    else matches = false
  ) and
  (
    if exists(ControlFlowNode node | node.isAfterNonMatch(pattern))
    then fails = true
    else fails = false
  ) and
  (
    if
      exists(ControlFlowNode child, ControlFlowNode after |
        child.isAfterNonMatch(pattern.getPattern()) and
        child.getASuccessor() = after and
        after.isAfterNonMatch(pattern)
      )
    then childFailure = true
    else childFailure = false
  )
}
