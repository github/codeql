import java
import semmle.code.java.controlflow.Guards
import utils.test.BasicBlock

from Guard condition, boolean testIsTrue, BasicBlock controlled
where
  condition.controls(controlled, testIsTrue) and
  condition.getEnclosingCallable().getDeclaringType().hasName("Test")
select condition, testIsTrue, getFirstAstNode(controlled)
