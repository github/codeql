import go
import semmle.go.controlflow.Guards
private import semmle.go.dataflow.ExternalFlow

predicate sinkCall(DataFlow::CallNode call, string label) {
  call.getTarget().getName() = "sink" and
  label = call.getArgument(0).getExactValue()
}

query predicate controlsResult(Guard guard, string label, string outcome) {
  exists(DataFlow::CallNode call, boolean branch |
    sinkCall(call, label) and
    guard.controls(call.getBasicBlock(), branch) and
    outcome = branch.toString()
  )
}

query predicate valueControlsResult(Guard guard, string label, string outcome) {
  exists(DataFlow::CallNode call, GuardValue value |
    sinkCall(call, label) and
    guard.valueControls(call.getBasicBlock(), value) and
    outcome = value.toString()
  )
}

query predicate ensuresEqResult(Guard guard, string label, string outcome) {
  exists(GuardValue value, DataFlow::Node left, DataFlow::Node right |
    guardValueEnsuresEq(guard, value, left, right) and
    label = left.toString() + " = " + right.toString() and
    outcome = value.toString()
  )
}

query predicate ensuresValueResult(Guard guard, string label, string relationship, string outcome) {
  exists(DataFlow::CallNode call, GuardValue value, DataFlow::Node left, DataFlow::Node right |
    sinkCall(call, label) and
    label in [
        "tagged zero", "tagged one or two", "tagged other", "fallthrough default", "at most ten",
        "above ten"
      ] and
    guard.valueControls(call.getBasicBlock(), value) and
    (
      guardValueEnsuresEq(guard, value, left, right) and
      relationship = left.toString() + " = " + right.toString()
      or
      guardValueEnsuresNeq(guard, value, left, right) and
      relationship = left.toString() + " != " + right.toString()
      or
      guardValueEnsuresLeq(guard, value, left, right, 0) and
      relationship = left.toString() + " <= " + right.toString()
    ) and
    outcome = value.toString()
  )
}

query predicate modelBarrierResult(DataFlow::Node node, string label, string kind) {
  exists(DataFlow::CallNode call |
    call.getTarget().getName() = "valueSink" and
    label = call.getArgument(0).getExactValue() and
    node = call.getArgument(1) and
    barrierNode(node, kind, _)
  )
}

deprecated query predicate legacyConditionGuardCount(int guardCount) {
  guardCount = count(ControlFlow::ConditionGuardNode guard)
}
