/** Provides commonly used BarrierGuards. */

private import python
private import semmle.python.dataflow.new.DataFlow

private predicate singleComparison(CompareNode cn) { not exists(cn.getNode().getComparator(1)) }

private predicate constCompare(DataFlow::GuardNode g, ControlFlowNode node, boolean branch) {
  exists(CompareNode cn | cn = g |
    exists(ImmutableLiteral const, Cmpop op, ControlFlowNode c |
      c.getNode() = const and
      (
        op = any(Eq eq) and branch = true
        or
        op = any(NotEq ne) and branch = false and singleComparison(cn)
      )
    |
      cn.operands(c, op, node)
      or
      cn.operands(node, op, c)
    )
    or
    exists(NameConstant const, Cmpop op, ControlFlowNode c |
      c.getNode() = const and
      (
        op = any(Is is_) and branch = true
        or
        op = any(IsNot isn) and branch = false and singleComparison(cn)
      )
    |
      cn.operands(c, op, node)
      or
      cn.operands(node, op, c)
    )
    or
    exists(IterableNode const_iterable, Cmpop op |
      op = any(In in_) and branch = true
      or
      op = any(NotIn ni) and branch = false and singleComparison(cn)
    |
      forall(ControlFlowNode elem | elem = const_iterable.getAnElement() |
        elem.getNode() instanceof ImmutableLiteral
      ) and
      cn.operands(node, op, const_iterable)
    )
  )
}

/** A validation of unknown node by comparing with a constant value. */
class ConstCompareBarrier extends DataFlow::Node {
  ConstCompareBarrier() { this = DataFlow::BarrierGuard<constCompare/3>::getABarrierNode() }
}
