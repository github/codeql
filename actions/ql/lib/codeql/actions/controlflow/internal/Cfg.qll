private import codeql.actions.Ast
private import codeql.controlflow.ControlFlowGraph as CfgShared
private import codeql.Locations
private import codeql.util.Void

private class ActionsAstNode = AstNode;

module CfgImpl {
  private predicate isDeclaredEnvExpr(AstNode parent, string varName, Expression child) {
    exists(Env env |
      (
        env = parent.(Workflow).getEnv() or
        env = parent.(Job).getEnv() or
        env = parent.(Step).getEnv()
      ) and
      child = env.getEnvVarExpr(varName)
    )
  }

  /**
   * Holds if `child` is a CFG child of `parent` with structural ordering key
   * `(category, stringKey, intKey)`.
   *
   * Categories reflect evaluation order within a parent:
   * - `0`: inputs
   * - `1`: declared `env` expressions
   * - `2`: `strategy`
   * - `3`: `uses` (`with`) argument expressions
   * - `4`: primary body children (`runs`, jobs, steps, script/output/matrix expressions)
   * - `5`: `run` shell script
   * - `6`: `outputs`
   */
  private predicate cfgChildKey(
    AstNode parent, AstNode child, int category, string stringKey, int intKey
  ) {
    category = 0 and
    intKey = 0 and
    (
      child = parent.(CompositeAction).getAnInput() or
      child = parent.(ReusableWorkflow).getAnInput()
    ) and
    stringKey = child.(InputImpl).getNode().getValue()
    or
    category = 1 and
    isDeclaredEnvExpr(parent, _, child) and
    stringKey = min(string name | isDeclaredEnvExpr(parent, name, child) | name) and
    intKey = child.(ExpressionImpl).getOffset()
    or
    category = 2 and
    stringKey = "" and
    intKey = 0 and
    (
      child = parent.(Workflow).getStrategy() or
      child = parent.(LocalJob).getStrategy() or
      child = parent.(ExternalJob).getStrategy()
    )
    or
    category = 3 and
    exists(Uses uses |
      parent = uses and
      child = uses.getArgumentExpr(_) and
      stringKey = min(string arg | child = uses.getArgumentExpr(arg) | arg) and
      intKey = child.(ExpressionImpl).getOffset()
    )
    or
    category = 4 and
    (
      child = parent.(CompositeAction).getRuns() and
      stringKey = "" and
      intKey = 0
      or
      child = parent.(Workflow).getAJob() and
      stringKey = child.(Job).getId() and
      intKey = 0
      or
      child = parent.(StepsContainer).getStep(intKey) and
      stringKey = ""
      or
      exists(Outputs outputs |
        parent = outputs and
        child = outputs.getAnOutputExpr() and
        stringKey = min(string name | child = outputs.getOutputExpr(name) | name) and
        intKey = child.(ExpressionImpl).getOffset()
      )
      or
      child = parent.(Strategy).getAMatrixVarExpr() and
      stringKey = "" and
      intKey = child.(ExpressionImpl).getOffset()
      or
      child = parent.(Run).getAnScriptExpr() and
      stringKey = "" and
      intKey = child.(ExpressionImpl).getOffset()
    )
    or
    category = 5 and
    child = parent.(Run).getScript() and
    stringKey = "" and
    intKey = 0
    or
    category = 6 and
    stringKey = "" and
    intKey = 0 and
    (
      child = parent.(CompositeAction).getOutputs() or
      child = parent.(ReusableWorkflow).getOutputs() or
      child = parent.(LocalJob).getOutputs() or
      child = parent.(ExternalJob).getOutputs()
    )
  }

  private Location getEntryLocation0(AstNode child) {
    if child instanceof Expression
    then result = child.getParentNode().getLocation()
    else result = child.getLocation()
  }

  /**
   * Gets the syntactic entry location of `child`, falling back to `EmptyLocation`
   * so CFG construction never drops a child without a location. Used only as a
   * final tie-breaker if malformed YAML contains duplicate keys or anchors.
   */
  private Location getEntryLocation(AstNode child) {
    result = getEntryLocation0(child)
    or
    not exists(getEntryLocation0(child)) and result instanceof EmptyLocation
  }

  private Location getValueLocation0(AstNode child) {
    if child instanceof Expression
    then result = child.getParentNode().(AstNodeImpl).getNode().getLocation()
    else result = child.(AstNodeImpl).getNode().getLocation()
  }

  private Location getValueLocation(AstNode child) {
    result = getValueLocation0(child)
    or
    not exists(getValueLocation0(child)) and result instanceof EmptyLocation
  }

  private AstNode getCfgChild(AstNode parent, int index) {
    result =
      rank[index](AstNode child, int category, string stringKey, int intKey, Location el,
        Location vl |
        cfgChildKey(parent, child, category, stringKey, intKey) and
        el = getEntryLocation(child) and
        vl = getValueLocation(child)
      |
        child
        order by
          category, stringKey, intKey, el.getStartLine(), el.getStartColumn(), el.getEndLine(),
          el.getEndColumn(), vl.getStartLine(), vl.getStartColumn(), vl.getEndLine(),
          vl.getEndColumn()
      )
  }

  private module CfgAst implements CfgShared::AstSig<Location> {
    class AstNode = ActionsAstNode;

    AstNode getChild(AstNode node, int index) { result = getCfgChild(node, index) }

    class Callable extends AstNode {
      Callable() {
        this instanceof CompositeAction
        or
        this instanceof Workflow and
        not exists(CompositeAction action | action.getLocation() = this.getLocation())
      }
    }

    AstNode callableGetBody(Callable callable) { result = callable }

    /**
     * Gets the unique callable containing `node`.
     */
    Callable getEnclosingCallable(AstNode node) {
      result = node
      or
      not node instanceof Callable and
      result = getEnclosingCallable(node.getParentNode())
    }

    class Parameter extends AstNode {
      Parameter() { none() }

      AstNode getPattern() { none() }

      Expr getDefaultValue() { none() }
    }

    Parameter callableGetParameter(Callable callable, int index) { none() }

    class Stmt extends AstNode {
      Stmt() { none() }
    }

    class LabeledStmt extends Stmt {
      LabeledStmt() { none() }

      Stmt getStmt() { none() }
    }

    class Expr extends AstNode {
      Expr() { none() }
    }

    class BlockStmt extends Stmt {
      BlockStmt() { none() }

      Stmt getStmt(int index) { none() }

      Stmt getLastStmt() { none() }
    }

    class ExprStmt extends Stmt {
      ExprStmt() { none() }

      Expr getExpr() { none() }
    }

    class IfStmt extends Stmt {
      IfStmt() { none() }

      Expr getCondition() { none() }

      Stmt getThen() { none() }

      Stmt getElse() { none() }
    }

    class LoopStmt extends Stmt {
      LoopStmt() { none() }

      Stmt getBody() { none() }
    }

    class WhileStmt extends LoopStmt {
      WhileStmt() { none() }

      Expr getCondition() { none() }
    }

    class DoStmt extends LoopStmt {
      DoStmt() { none() }

      Expr getCondition() { none() }
    }

    class UntilStmt extends LoopStmt {
      UntilStmt() { none() }

      Expr getCondition() { none() }
    }

    class ForStmt extends LoopStmt {
      ForStmt() { none() }

      AstNode getInit(int index) { none() }

      Expr getCondition() { none() }

      AstNode getUpdate(int index) { none() }
    }

    class ForEachStmt extends LoopStmt {
      ForEachStmt() { none() }

      Expr getVariable() { none() }

      Expr getCollection() { none() }
    }

    class BreakStmt extends Stmt {
      BreakStmt() { none() }
    }

    class ContinueStmt extends Stmt {
      ContinueStmt() { none() }
    }

    class FallthroughStmt extends Stmt {
      FallthroughStmt() { none() }
    }

    class GotoStmt extends Stmt {
      GotoStmt() { none() }
    }

    class ReturnStmt extends Stmt {
      ReturnStmt() { none() }

      Expr getExpr() { none() }
    }

    class Throw extends AstNode {
      Throw() { none() }

      Expr getExpr() { none() }
    }

    class TryStmt extends Stmt {
      TryStmt() { none() }

      AstNode getBody(int index) { none() }

      CatchClause getCatch(int index) { none() }

      Stmt getFinally() { none() }
    }

    class CatchClause extends AstNode {
      CatchClause() { none() }

      AstNode getPattern() { none() }

      AstNode getVariable() { none() }

      Expr getCondition() { none() }

      Stmt getBody() { none() }
    }

    class Switch extends AstNode {
      Switch() { none() }

      Expr getExpr() { none() }

      Case getCase(int index) { none() }

      Stmt getStmt(int index) { none() }
    }

    class Case extends AstNode {
      Case() { none() }

      AstNode getPattern(int index) { none() }

      Expr getGuard() { none() }

      AstNode getBody() { none() }
    }

    class DefaultCase extends Case {
      DefaultCase() { none() }
    }

    class ConditionalExpr extends Expr {
      ConditionalExpr() { none() }

      Expr getCondition() { none() }

      Expr getThen() { none() }

      Expr getElse() { none() }
    }

    class BinaryExpr extends Expr {
      BinaryExpr() { none() }

      Expr getLeftOperand() { none() }

      Expr getRightOperand() { none() }
    }

    class LogicalAndExpr extends BinaryExpr {
      LogicalAndExpr() { none() }
    }

    class LogicalOrExpr extends BinaryExpr {
      LogicalOrExpr() { none() }
    }

    class NullCoalescingExpr extends BinaryExpr {
      NullCoalescingExpr() { none() }
    }

    class UnaryExpr extends Expr {
      UnaryExpr() { none() }

      Expr getOperand() { none() }
    }

    class LogicalNotExpr extends UnaryExpr {
      LogicalNotExpr() { none() }
    }

    class Assignment extends BinaryExpr {
      Assignment() { none() }
    }

    class AssignExpr extends Assignment {
      AssignExpr() { none() }
    }

    class CompoundAssignment extends Assignment {
      CompoundAssignment() { none() }
    }

    class AssignLogicalAndExpr extends CompoundAssignment {
      AssignLogicalAndExpr() { none() }
    }

    class AssignLogicalOrExpr extends CompoundAssignment {
      AssignLogicalOrExpr() { none() }
    }

    class AssignNullCoalescingExpr extends CompoundAssignment {
      AssignNullCoalescingExpr() { none() }
    }

    class BooleanLiteral extends Expr {
      BooleanLiteral() { none() }

      boolean getValue() { none() }
    }

    class Pattern extends AstNode {
      Pattern() { none() }
    }

    class AndPattern extends Pattern {
      AndPattern() { none() }
    }

    class OrPattern extends Pattern {
      OrPattern() { none() }
    }

    class NotPattern extends Pattern {
      NotPattern() { none() }

      Pattern getNegatedPattern() { none() }
    }

    class BindingPattern extends Pattern {
      BindingPattern() { none() }
    }

    class PatternMatchExpr extends Expr {
      PatternMatchExpr() { none() }

      Expr getExpr() { none() }

      AstNode getPattern() { none() }
    }
  }

  private module Cfg0 = CfgShared::Make0<Location, CfgAst>;

  private module Input1 implements Cfg0::InputSig1 {
    predicate cfgCachedStageRef() { CfgCachedStage::ref() }

    class Label = Void;

    class CallableContext = Void;
  }

  private module Cfg1 = Cfg0::Make1<Input1>;

  private module Input2 implements Cfg1::InputSig2 {
    predicate beginAbruptCompletion(
      AstNode ast, PreControlFlowNode node, AbruptCompletion completion, boolean always
    ) {
      none()
    }

    predicate endAbruptCompletion(AstNode ast, PreControlFlowNode node, AbruptCompletion completion) {
      none()
    }

    predicate step(PreControlFlowNode predecessor, PreControlFlowNode successor) { none() }
  }

  private module Cfg2 = Cfg1::Make2<Input2>;

  private import Cfg0
  private import Cfg1
  private import Cfg2
  import Public
  import ControlFlow

  class CfgScope = CfgAst::Callable;

  /** A CFG scope for a workflow. */
  class WorkflowScope extends CfgScope instanceof Workflow { }

  /** A CFG scope for a composite action. */
  class CompositeActionScope extends CfgScope instanceof CompositeAction { }

  /** A control flow node. */
  class Node = ControlFlowNode;

  /** The control flow node at the entry point of a scope. */
  class EntryNode = ControlFlow::EntryNode;

  /** A control flow node indicating normal or exceptional termination of a scope. */
  class AnnotatedExitNode = ControlFlow::AnnotatedExitNode;

  /** A control flow node indicating normal termination of a scope. */
  class NormalExitNode = ControlFlow::NormalExitNode;

  /** A control flow node indicating exceptional termination of a scope. */
  class ExceptionalExitNode = ControlFlow::ExceptionalExitNode;

  /** A control flow node indicating the termination of a scope. */
  class ExitNode = ControlFlow::ExitNode;

  /**
   * A node that uniquely represents an AST node.
   *
   * Unreachable AST nodes do not have an `AstCfgNode`.
   */
  class AstCfgNode extends Node {
    AstCfgNode() { this.injects(_) }

    AstNode getAstNode() { this.injects(result) }
  }
}
