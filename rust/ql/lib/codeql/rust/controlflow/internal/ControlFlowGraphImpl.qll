private import rust as Rust
private import codeql.Locations
private import codeql.controlflow.ControlFlowGraph
private import codeql.controlflow.SuccessorType
private import codeql.rust.elements.internal.VariableImpl::Impl as VariableImpl

private module Cfg0 = Make0<Location, Ast>;

private module Cfg1 = Make1<Input>;

private module Cfg2 = Make2<Input>;

private import Cfg0
private import Cfg1
private import Cfg2
import Public

class CfgScope = Ast::Callable;

/**
 * Provides an implementation of the shared control-flow AST signature for Rust.
 */
private module Ast implements AstSig<Location> {
  class AstNode = Rust::AstNode;

  AstNode getChild(AstNode parent, int index) {
    index = 0 and
    result = parent.(Rust::Param).getPat()
    or
    index = 0 and
    result = parent.(Rust::SelfParam).getName()
    or
    index = 0 and
    result = parent.(Rust::ExprStmt).getExpr()
    or
    parent =
      any(Rust::LetStmt let |
        index = 0 and result = let.getInitializer()
        or
        index = 1 and result = let.getPat()
        or
        index = 2 and result = let.getLetElse().getBlockExpr()
      )
    or
    not parent.getParentNode() instanceof Rust::MacroPat and
    index = 0 and
    result = parent.(Rust::MacroCall).getMacroCallExpansion()
    or
    parent =
      any(Rust::BlockExpr be |
        not be.isAsync() and
        result = be.getStmtList().getStmtOrExpr(index) and
        not result instanceof Rust::Const and
        not result instanceof Rust::Static
      )
    or
    parent.getParentNode() instanceof Rust::AsyncBlockExpr and
    result = parent.(Rust::StmtList).getStmtOrExpr(index) and
    not result instanceof Rust::Const and
    not result instanceof Rust::Static
    or
    result = parent.(Rust::ArrayExpr).getExpr(index)
    or
    index = 0 and
    result = parent.(Rust::AwaitExpr).getExpr()
    or
    index = 0 and
    result = parent.(Rust::BecomeExpr).getExpr()
    or
    index = 0 and
    result = parent.(Rust::BreakExpr).getExpr()
    or
    index = 0 and result = parent.(Rust::CallExpr).getFunction()
    or
    result = parent.(Rust::CallExpr).getSyntacticPositionalArgument(index - 1)
    or
    parent =
      any(Rust::InvocationExpr ie |
        not ie instanceof Rust::CallExpr and
        (
          index = 0 and result = ie.getSyntacticReceiver()
          or
          result = ie.getSyntacticPositionalArgument(index - 1)
        )
      )
    or
    index = 0 and
    result = parent.(Rust::CastExpr).getExpr()
    or
    index = 0 and
    result = parent.(Rust::FieldExpr).getContainer()
    or
    parent =
      any(Rust::IfExpr ie |
        index = 0 and result = ie.getCondition()
        or
        index = 1 and result = ie.getThen()
        or
        index = 2 and result = ie.getElse()
      )
    or
    parent =
      any(Rust::FormatArgsExpr fa |
        index = -1 and result = fa.getTemplate()
        or
        result = fa.getArg(index).getExpr()
        or
        result =
          any(Rust::FormatTemplateVariableAccess v, Rust::Format f, int i, int kind |
            f = fa.getFormat(i) and
            index = fa.getNumberOfArgs() + i * 3 + kind and
            (
              v.getArgument() = f.getArgumentRef() and kind = 0
              or
              v.getArgument() = f.getWidthArgument() and kind = 1
              or
              v.getArgument() = f.getPrecisionArgument() and kind = 2
            )
          |
            v
          )
      )
    or
    parent =
      any(Rust::LetExpr le |
        index = 0 and result = le.getScrutinee()
        or
        index = 1 and result = le.getPat()
      )
    or
    index = 0 and
    result = parent.(Rust::LoopExpr).getLoopBody()
    or
    parent =
      any(Rust::WhileExpr we |
        index = 0 and result = we.getCondition()
        or
        index = 1 and result = we.getLoopBody()
      )
    or
    parent =
      any(Rust::ForExpr fe |
        index = 0 and result = fe.getIterable()
        or
        index = 1 and result = fe.getPat()
        or
        index = 2 and result = fe.getLoopBody()
      )
    or
    index = 0 and
    result = parent.(Rust::MacroExpr).getMacroCall()
    or
    index = 0 and result = parent.(Rust::MatchExpr).getScrutinee()
    or
    exists(Rust::MatchExpr me, int i | me = parent |
      index = 3 * i + 1 and result = me.getArm(i).getPat()
      or
      index = 3 * i + 2 and
      result = me.getArm(i).getGuard().getCondition()
      or
      index = 3 * i + 3 and result = me.getArm(i).getExpr()
    )
    or
    parent =
      any(Rust::RangeExpr re |
        index = 0 and result = re.getStart()
        or
        index = 1 and result = re.getEnd()
      )
    or
    result = parent.(Rust::StructExpr).getStructExprFieldList().getField(index).getExpr()
    or
    index = 0 and
    result = parent.(Rust::ReturnExpr).getExpr()
    or
    index = 0 and
    result = parent.(Rust::TryExpr).getExpr()
    or
    result = parent.(Rust::TupleExpr).getField(index)
    or
    index = 0 and
    result = parent.(Rust::YieldExpr).getExpr()
    or
    index = 0 and
    result = parent.(Rust::YeetExpr).getExpr()
    or
    parent =
      any(Rust::IdentPat ip |
        index = 0 and result = ip.getPat()
        or
        index = 1 and result = ip.getName()
      )
    or
    index = 0 and
    result = parent.(Rust::BoxPat).getPat()
    or
    index = 0 and
    result = parent.(Rust::DerefPat).getPat()
    or
    index = 0 and
    result = parent.(Rust::LiteralPat).getLiteral()
    or
    index = 0 and
    result = parent.(Rust::MacroPat).getMacroCall().getMacroCallExpansion()
    or
    result = parent.(Rust::OrPat).getPat(index)
    or
    parent =
      any(Rust::RangePat rp |
        index = 0 and result = rp.getStart()
        or
        index = 1 and result = rp.getEnd()
      )
    or
    parent =
      any(Rust::StructPat sp |
        result = sp.getStructPatFieldList().getField(index).getPat()
        or
        index = sp.getStructPatFieldList().getNumberOfFields() and
        result = sp.getStructPatFieldList().getRestPat()
      )
    or
    index = 0 and
    result = parent.(Rust::RefPat).getPat()
    or
    result = parent.(Rust::SlicePat).getPat(index)
    or
    result = parent.(Rust::TuplePat).getField(index)
    or
    result = parent.(Rust::TupleStructPat).getField(index)
  }

  Callable getEnclosingCallable(AstNode node) { result = node.getEnclosingCfgScope() }

  class Callable extends AstNode {
    Callable() {
      this instanceof Rust::AsyncBlockExpr
      or
      this.(Rust::Callable).hasBody() and
      this.fromSource()
      or
      this instanceof Rust::SourceFile
    }
  }

  AstNode callableGetBody(Callable c) {
    result = c.(Rust::Callable).getBody()
    or
    result = c.(Rust::AsyncBlockExpr).getStmtList()
  }

  class Parameter extends AstNode instanceof Rust::ParamBase {
    AstNode getPattern() {
      result = this.(Rust::Param).getPat()
      or
      not this instanceof Rust::Param and
      result = this
    }

    Expr getDefaultValue() { none() }
  }

  Parameter callableGetParameter(Callable c, int index) {
    index = 0 and
    result = c.(Rust::Callable).getSelfParam()
    or
    result = c.(Rust::Callable).getParam(index - 1)
  }

  class Stmt extends AstNode {
    Stmt() {
      this instanceof Rust::Stmt
      or
      this instanceof Rust::Expr
      or
      this instanceof Rust::StmtList
    }
  }

  class LabeledStmt extends Stmt instanceof Rust::LabelableExpr {
    Stmt getStmt() { result = this }
  }

  class Expr extends AstNode {
    Expr() {
      this instanceof Rust::Expr
      or
      this instanceof Rust::Pat
    }
  }

  class BlockStmt extends Stmt {
    BlockStmt() {
      this = any(Rust::BlockExpr be | not be.isAsync())
      or
      this.(Rust::StmtList).getParentNode() instanceof Rust::AsyncBlockExpr
    }

    Stmt getStmt(int n) {
      result = this.(Rust::BlockExpr).getStmtList().getStmtOrExpr(n)
      or
      result = this.(Rust::StmtList).getStmtOrExpr(n)
    }

    Stmt getLastStmt() {
      result = this.(Rust::BlockExpr).getStmtList().getTailExpr()
      or
      result = this.(Rust::StmtList).getTailExpr()
    }
  }

  class ExprStmt extends Stmt instanceof Rust::ExprStmt {
    Expr getExpr() { result = Rust::ExprStmt.super.getExpr() }
  }

  class IfStmt extends Stmt {
    IfStmt() { none() }

    Expr getCondition() { none() }

    Stmt getThen() { none() }

    Stmt getElse() { none() }
  }

  class LoopStmt extends Stmt instanceof Rust::LoopingExpr {
    Stmt getBody() { result = super.getLoopBody() }
  }

  class WhileStmt extends LoopStmt instanceof Rust::WhileExpr {
    Expr getCondition() { result = super.getCondition() }
  }

  class DoStmt extends LoopStmt instanceof Rust::LoopExpr {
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

  class ForEachStmt extends LoopStmt instanceof Rust::ForExpr {
    Expr getVariable() { result = super.getPat() }

    Expr getCollection() { result = super.getIterable() }
  }

  class BreakStmt extends Stmt instanceof Rust::BreakExpr { }

  class ContinueStmt extends Stmt instanceof Rust::ContinueExpr { }

  class FallthroughStmt extends Stmt {
    FallthroughStmt() { none() }
  }

  class GotoStmt extends Stmt {
    GotoStmt() { none() }
  }

  class ReturnStmt extends Stmt instanceof Rust::ReturnExpr {
    Expr getExpr() { result = super.getExpr() }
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

  additional class DivergingMatchExpr extends Rust::MatchExpr {
    DivergingMatchExpr() { not exists(super.getAnArm()) }
  }

  class Switch extends AstNode instanceof Rust::MatchExpr {
    Switch() { not this instanceof DivergingMatchExpr }

    Expr getExpr() { result = super.getScrutinee() }

    Case getCase(int index) { result = super.getArm(index) }

    Stmt getStmt(int index) { none() }
  }

  predicate switchConsumeBreaks() { none() }

  class Case extends AstNode instanceof Rust::MatchArm {
    AstNode getPattern(int index) {
      result = super.getPat() and
      index = 0
    }

    Expr getGuard() { result = super.getGuard().getCondition() }

    AstNode getBody() { result = super.getExpr() }
  }

  class DefaultCase extends Case {
    DefaultCase() { none() }
  }

  class ConditionalExpr extends Expr instanceof Rust::IfExpr {
    Expr getCondition() { result = super.getCondition() }

    Expr getThen() { result = super.getThen() }

    Expr getElse() { result = super.getElse() }
  }

  class BinaryExpr extends Expr instanceof Rust::BinaryExpr {
    Expr getLeftOperand() { result = super.getLhs() }

    Expr getRightOperand() { result = super.getRhs() }
  }

  class LogicalAndExpr extends BinaryExpr instanceof Rust::LogicalAndExpr { }

  class LogicalOrExpr extends BinaryExpr instanceof Rust::LogicalOrExpr { }

  class NullCoalescingExpr extends BinaryExpr {
    NullCoalescingExpr() { none() }
  }

  class UnaryExpr extends Expr instanceof Rust::PrefixExpr {
    Expr getOperand() { result = super.getExpr() }
  }

  class LogicalNotExpr extends UnaryExpr instanceof Rust::LogicalNotExpr { }

  class Assignment extends BinaryExpr instanceof Rust::AssignmentOperation { }

  class AssignExpr extends Assignment instanceof Rust::AssignmentExpr { }

  class CompoundAssignment extends Assignment instanceof Rust::CompoundAssignmentExpr { }

  class AssignLogicalAndExpr extends CompoundAssignment {
    AssignLogicalAndExpr() { none() }
  }

  class AssignLogicalOrExpr extends CompoundAssignment {
    AssignLogicalOrExpr() { none() }
  }

  class AssignNullCoalescingExpr extends CompoundAssignment {
    AssignNullCoalescingExpr() { none() }
  }

  class BooleanLiteral extends Expr instanceof Rust::BooleanLiteralExpr {
    boolean getValue() {
      super.getTextValue() = "true" and result = true
      or
      super.getTextValue() = "false" and result = false
    }
  }

  final class Pattern = PatternImpl;

  abstract private class PatternImpl extends AstNode { }

  private class PatPattern extends PatternImpl instanceof Rust::Pat { }

  class AndPattern extends Pattern {
    AndPattern() { none() } // does not exist in Rust
  }

  class OrPattern extends Pattern instanceof Rust::OrPat { }

  class NotPattern extends Pattern {
    NotPattern() { none() } // does not exist in Rust

    Pattern getNegatedPattern() { none() }
  }

  class BindingPattern extends PatternImpl instanceof Rust::Name {
    BindingPattern() { VariableImpl::variableDecl(_, this, _) }
  }

  class PatternMatchExpr extends Expr instanceof Rust::LetExpr {
    Expr getExpr() { result = super.getScrutinee() }

    AstNode getPattern() { result = super.getPat() }
  }
}

private module Input implements InputSig1, InputSig2 {
  private import codeql.util.Void

  predicate cfgCachedStageRef = CfgCachedStage::ref/0;

  predicate cfgCachedStageRevRef() { preSucc(_, _) implies any() }

  class Label = string;

  predicate hasLabel(Ast::AstNode n, Label l) {
    l = n.(Rust::BreakExpr).getLifetime().getText()
    or
    l = n.(Rust::ContinueExpr).getLifetime().getText()
    or
    l = n.(Rust::LabelableExpr).getLabel().getLifetime().getText()
  }

  class CallableContext = Void;

  predicate isExhaustive(Ast::Switch switch) { any() }

  /**
   * Holds if `pat` cannot itself cause a match failure.
   */
  private predicate cannotCauseMatchFailure(Rust::Pat pat) {
    pat instanceof Rust::RangePat
    or
    pat =
      any(Rust::IdentPat p |
        p.hasPat() or
        VariableImpl::variableDecl(_, p.getName(), _)
      )
    or
    pat instanceof Rust::WildcardPat
    or
    pat instanceof Rust::RestPat
    or
    pat instanceof Rust::RefPat
    or
    pat instanceof Rust::TuplePat
    or
    pat instanceof Rust::MacroPat
  }

  predicate patternPerformsTest(Ast::Pattern pattern) {
    not pattern instanceof Ast::BindingPattern and
    not cannotCauseMatchFailure(pattern)
  }

  predicate patternIsExhaustive(Ast::Pattern pattern) {
    pattern = any(Rust::LetStmt let | not let.hasLetElse()).getPat()
    or
    pattern = any(Rust::ForExpr for).getPat()
    or
    pattern = any(Rust::Param p).getPat()
  }

  predicate postOrInOrder(Ast::AstNode n) { n instanceof Rust::MacroCall }

  private predicate letStmtStep(PreControlFlowNode n1, PreControlFlowNode n2) {
    exists(Rust::LetStmt let |
      n1.isBefore(let) and
      (
        n2.isBefore(let.getInitializer())
        or
        not let.hasInitializer() and n2.isBefore(let.getPat())
      )
      or
      n1.isAfter(let.getInitializer()) and
      n2.isBefore(let.getPat())
      or
      n1.isAfterMatch(let.getPat()) and n2.isAfter(let)
      or
      n1.isAfterNonMatch(let.getPat()) and
      n2.isBefore(let.getLetElse().getBlockExpr())
    )
  }

  private predicate emptyMatchStep(PreControlFlowNode n1, PreControlFlowNode n2) {
    exists(Ast::DivergingMatchExpr match |
      n1.isBefore(match) and n2.isBefore(match.getScrutinee())
      or
      n1.isAfter(match.getScrutinee()) and
      n2.isIn(match)
    )
  }

  predicate beginAbruptCompletion(
    Ast::AstNode ast, PreControlFlowNode n, AbruptCompletion c, boolean always
  ) {
    ast instanceof Rust::TryExpr and
    n.isIn(ast) and
    c.asSimpleAbruptCompletion() instanceof ReturnSuccessor and
    always = false
    or
    ast instanceof Ast::DivergingMatchExpr and
    n.isIn(ast) and
    c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
    always = true
    or
    ast = any(Rust::LetStmt let).getLetElse().getBlockExpr() and
    n.isAfter(ast) and
    c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
    always = true
  }

  predicate endAbruptCompletion(Ast::AstNode ast, PreControlFlowNode n, AbruptCompletion c) {
    none()
  }

  predicate step(PreControlFlowNode n1, PreControlFlowNode n2) {
    letStmtStep(n1, n2)
    or
    emptyMatchStep(n1, n2)
  }
}

/** Successor relation for edges out of nodes that do not uniquely represent an AST node. */
private predicate syntheticSucc(Unpruned::ControlFlowNode n1, Unpruned::ControlFlowNode n2) {
  not n1.injects(_) and
  n2 = n1.getASuccessor()
}

/**
 * Holds if `b` follows `a` in the control flow graph, including unreachable
 * AST nodes.
 */
cached
predicate preSucc(Rust::AstNode a, Rust::AstNode b) {
  exists(Unpruned::ControlFlowNode n1, Unpruned::ControlFlowNode mid, Unpruned::ControlFlowNode n2 |
    n1.injects(a) and
    mid = n1.getASuccessor() and
    syntheticSucc*(mid, n2) and
    n2.injects(b)
  )
}
