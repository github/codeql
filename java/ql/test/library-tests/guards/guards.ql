import java
import semmle.code.java.controlflow.Guards
import utils.test.BasicBlock

from ConditionBlock cb, ExprParent condition, boolean testIsTrue, BasicBlock controlled
where
  cb.controls(condition, controlled, testIsTrue) and
  cb.getEnclosingCallable().getDeclaringType().hasName("Test")
select condition, testIsTrue, getFirstAstNode(controlled)
