import java
import semmle.code.java.controlflow.Guards
import utils.test.BasicBlock

query predicate hasBranchEdge(
  Guard g, ControlFlowNode bb1ref, ControlFlowNode bb2ref, GuardValue branch
) {
  exists(BasicBlock bb1, BasicBlock bb2 |
    getFirstAstNodeOrSynth(bb1) = bb1ref and
    getFirstAstNodeOrSynth(bb2) = bb2ref and
    g.hasValueBranchEdge(bb1, bb2, branch)
  )
}

query predicate nullGuardMethodCall(Guard g, GuardValue branch, MethodCall call) {
  exists(BasicBlock bb |
    g.valueControls(bb, branch) and
    bb.getANode() = call.getControlFlowNode() and
    branch.isNullness(_)
  )
}

from Guard g, BasicBlock bb, GuardValue branch, Expr e1, Expr e2, GuardValue eqval
where
  g.valueControls(bb, branch) and
  g.isEquality(e1, e2, eqval) and
  not e1 instanceof Literal and
  not e1 instanceof PatternExpr and
  not e2 instanceof PatternExpr
select g, e1, e2, eqval, branch, getFirstAstNodeOrSynth(bb)
