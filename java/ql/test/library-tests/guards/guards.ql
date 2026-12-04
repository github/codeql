import java
import semmle.code.java.controlflow.Guards
import utils.test.BasicBlock

from Guard g, boolean testIsTrue, BasicBlock controlled
where
  g.directlyControls(controlled, testIsTrue) and
  g.getEnclosingCallable().getDeclaringType().hasName("Test")
select g, testIsTrue, getFirstAstNode(controlled)
