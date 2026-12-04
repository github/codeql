/** Provides utility predicates relating to switch cases. */
overlay[local?]
module;

import java

/**
 * Gets the `i`th `PatternCase` defined on `switch`, if one exists.
 */
private PatternCase getPatternCase(SwitchBlock switch, int i) {
  result =
    rank[i + 1](PatternCase pc, int caseIdx | pc.isNthCaseOf(switch, caseIdx) | pc order by caseIdx)
}

/**
 * Gets the first `PatternCase` defined on `switch`, if one exists.
 */
PatternCase getFirstPatternCase(SwitchBlock switch) { result = getPatternCase(switch, 0) }

/**
 * Gets the PatternCase after pc, if one exists.
 */
PatternCase getNextPatternCase(PatternCase pc) {
  exists(int idx, SwitchBlock switch |
    pc = getPatternCase(switch, idx) and result = getPatternCase(switch, idx + 1)
  )
}

int lastCaseIndex(SwitchBlock switch) {
  result = max(int i | any(SwitchCase c).isNthCaseOf(switch, i))
}

/**
 * Holds if the `i`th child of `parent` performs a type test at `typeTest`, and when
 * successful binds the value at `lvd`.
 *
 * In this case want the CFG to first visit the type test, and only if it succeeds do
 * we proceed to bind the value at `lvd`.
 */
predicate isBindingTypeTest(Element parent, Expr typeTest, int i, LocalVariableDeclExpr lvd) {
  parent = any(InstanceOfExpr ioe | lvd = ioe.getPattern() and typeTest = ioe.getTypeName()) and
  i = 0
  or
  exists(RecordPatternExpr rpe |
    rpe = parent and
    lvd = rpe.getSubPattern(i) and
    typeTest.isNthChildOf(rpe, -i - 1)
  )
  or
  lvd = parent.(PatternCase).getPattern(i) and
  typeTest = lvd.getTypeAccess()
}

Expr getSwitchCasePattern(SwitchCase sc, int index) {
  isBindingTypeTest(sc, result, index, _)
  or
  not isBindingTypeTest(sc, _, _, result) and
  result = sc.(PatternCase).getPattern(index)
  or
  result = sc.(ConstCase).getValue(index)
}

Expr getInstanceOfExprPattern(InstanceOfExpr ioe) {
  isBindingTypeTest(ioe, result, _, _)
  or
  not isBindingTypeTest(ioe, _, _, _) and
  result = ioe.getPattern()
  or
  not ioe.isPattern() and
  result = ioe.getTypeName()
}
