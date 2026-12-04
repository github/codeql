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
    if
      exists(ControlFlowNode node |
        node.isAfterValue(pattern, any(MatchingSuccessor ms | ms.getValue() = true))
      )
    then matches = true
    else matches = false
  ) and
  (
    if
      exists(ControlFlowNode node |
        node.isAfterValue(pattern, any(MatchingSuccessor ms | ms.getValue() = false))
      )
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
        after.isAfterValue(pattern, any(MatchingSuccessor ms | ms.getValue() = false))
      )
    then directFailure = true
    else directFailure = false
  ) and
  (
    if
      exists(ControlFlowNode node |
        node.isAfterValue(pattern, any(MatchingSuccessor ms | ms.getValue() = true))
      )
    then matches = true
    else matches = false
  ) and
  (
    if
      exists(ControlFlowNode node |
        node.isAfterValue(pattern, any(MatchingSuccessor ms | ms.getValue() = false))
      )
    then fails = true
    else fails = false
  ) and
  (
    if
      exists(ControlFlowNode child, ControlFlowNode after |
        child.isAfterValue(pattern.getPattern(), any(MatchingSuccessor ms | ms.getValue() = false)) and
        child.getASuccessor() = after and
        after.isAfterValue(pattern, any(MatchingSuccessor ms | ms.getValue() = false))
      )
    then childFailure = true
    else childFailure = false
  )
}
