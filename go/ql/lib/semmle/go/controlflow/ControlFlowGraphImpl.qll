/**
 * Provides the shared CFG library instantiation for Go.
 */
overlay[local]
module;

private import codeql.controlflow.ControlFlowGraph as CfgLib
private import codeql.controlflow.SuccessorType
private import codeql.util.Void

/** Contains the shared CFG library instantiation for Go. */
module CfgImpl {
  private import go as Go

  private module Cfg0 = CfgLib::Make0<Go::Location, Ast>;

  private module Cfg1 = Cfg0::Make1<Input1>;

  private module EarlyCfg2 = Cfg1::Make2<EarlyInput2>;

  private module Cfg2 = Cfg1::Make2<FinalInput2>;

  private import Cfg0
  private import Cfg1
  private import Cfg2
  import Public

  class CfgScope = Ast::Callable;

  /** Gets the cached enclosing callable of `node`. */
  CfgScope getEnclosingCallable(Go::AstNode node) { result = Ast::getEnclosingCallable(node) }

  /** Holds if `e` has an implicit field selection at `index` for `implicitField`. */
  predicate implicitFieldSelection(Go::AstNode e, int index, Go::Field implicitField) {
    Input1::implicitFieldSelection(e, index, implicitField)
  }

  /** Holds if `fd` contains at least one `defer` statement. */
  predicate funcHasDefer(Go::FuncDef fd) { Input1::funcHasDefer(fd) }

  /**
   * Holds if `fd` has an unnamed result at index `i` that needs a synthetic
   * temporary because `fd` contains a `defer` statement.
   */
  predicate hasUnnamedResultTemp(Go::FuncDef fd, int i) { Input1::hasUnnamedResultTemp(fd, i) }

  /** Gets `e` stripped of enclosing parentheses and generic instantiation arguments. */
  pragma[inline]
  Go::Expr unwrapCallee(Go::Expr e) { result = Input1::unwrapCallee(e) }

  /** Holds if `d` saves a dynamically evaluated callee at registration. */
  predicate deferHasSavedCallee(Go::DeferStmt d) { Input1::deferHasSavedCallee(d) }

  /** Holds if `d` saves a method-call receiver at registration. */
  predicate deferHasSavedReceiver(Go::DeferStmt d) { Input1::deferHasSavedReceiver(d) }

  /** Holds if `d` saves syntactic argument `arg` at index `i` (when not tuple-spread). */
  predicate deferSavedExprArg(Go::DeferStmt d, int i, Go::Expr arg) {
    Input1::deferSavedExprArg(d, i, arg)
  }

  /** Holds if `d` saves an argument (either syntactic or tuple-extracted) at index `i`. */
  predicate deferHasSavedArg(Go::DeferStmt d, int i) { Input1::deferHasSavedArg(d, i) }

  /** Holds if `d` may recover a panic in its enclosing function. */
  predicate deferMayRecover(Go::DeferStmt d) { Input1::deferMayRecover(d) }

  /** Holds if `d` may be entered while panicking and recover that panic. */
  predicate deferRecoversPanic(Go::DeferStmt d) { Input1::deferRecoversPanic(d) }

  /**
   * Holds if `root` is a constant root: a constant expression (with any
   * enclosing parentheses stripped) whose parent expression is not itself
   * constant. The strict sub-expressions of a constant root are folded at
   * compile time and are not evaluated at run time, so they get no evaluation
   * node; the constant root itself is evaluated as a single leaf value.
   */
  private predicate constantRoot(Go::Expr root) {
    exists(Go::Expr c |
      c.isConst() and
      not c.getParent().(Go::Expr).isConst() and
      root = c.stripParens()
    )
  }

  private predicate insideConstantRoot(Go::AstNode node) {
    constantRoot(node.getParent())
    or
    insideConstantRoot(node.getParent())
  }

  private predicate inArrayLength(Go::AstNode node) {
    node = any(Go::ArrayTypeExpr array).getLength()
    or
    inArrayLength(node.getParent())
  }

  /** Provides an implementation of the AST signature for Go. */
  private module Ast implements CfgLib::AstSig<Go::Location> {
    class AstNode = Go::AstNode;

    /**
     * Holds if `e` is excluded from ordinary AST child traversal by `getChild`.
     * This does not exclude `e` from the CFG entirely: specialized accessors and
     * explicit control-flow steps can still use it, for example as a type-switch
     * pattern or a select-receive assignment target.
     */
    private predicate skipCfg(AstNode e) {
      e instanceof Go::TypeExpr and not e instanceof Go::FuncTypeExpr
      or
      e = any(Go::FieldDecl f).getTag()
      or
      e instanceof Go::KeyValueExpr and not e = any(Go::CompositeLit lit).getAnElement()
      or
      e = any(Go::SelectorExpr sel).getSelector()
      or
      e = any(Go::StructLit sl).getKey(_)
      or
      e instanceof Go::Ident and not e instanceof Go::ReferenceExpr
      or
      e instanceof Go::SelectorExpr and not e instanceof Go::ReferenceExpr
      or
      e instanceof Go::ReferenceExpr and
      not e.(Go::ReferenceExpr).isRvalue() and
      not e instanceof Go::SelectorExpr and
      not e = any(Go::SelectorExpr sel).getBase() and
      not e instanceof Go::IndexExpr and
      not e = any(Go::IndexExpr idx).getBase() and
      not e = any(Go::IndexExpr idx).getIndex()
      or
      e instanceof Go::CommentGroup
      or
      e instanceof Go::Comment
      or
      e = any(Go::ImportSpec is).getPathExpr()
      or
      inArrayLength(e)
      or
      // The shared switch model wires control flow directly from the switch to
      // its case clauses (in control-flow order) and between cases, so the
      // enclosing block must not introduce its own nodes or default
      // left-to-right sequencing of the case clauses.
      e = any(Go::SwitchStmt sw).getBody()
      or
      // The test statement of a type switch (`y := x.(type)` or the bare
      // `x.(type)` expression statement) is transparent: the shared switch
      // model evaluates the underlying type-assertion expression directly as
      // the switch expression (see `Switch.getExpr`), so the wrapping
      // statement must not introduce its own assignment or expression nodes.
      e = any(Go::TypeSwitchStmt ts).getTest()
      or
      // The strict sub-expressions of a constant expression are not evaluated
      // at run time, so they must not get their own evaluation nodes.
      insideConstantRoot(e.(Go::Expr))
    }

    /** Holds if `e` is skipped during CFG construction. */
    additional predicate isSkipped(AstNode e) { skipCfg(e) }

    AstNode getChild(AstNode n, int index) {
      (
        not n instanceof Go::FuncDef and
        not n instanceof Go::ImportDecl and
        not n instanceof Go::TypeDecl and
        not skipCfg(n) and
        result = n.getChild(index)
        or
        exists(Go::Assignment assgn, Go::Expr lhs |
          n = assgn and lhs = assgn.getLhs(_) and lhs = n.getChild(index) and skipCfg(lhs)
        |
          result = lhs.(Go::StarExpr).getBase()
          or
          result = lhs.(Go::DerefExpr).getOperand()
        )
        or
        // The body block of a switch (expression or type) is transparent (see
        // `skipCfg`), so it is not itself a child and contributes no children.
        // Expose the case clauses directly as children of the switch instead,
        // so that the AST child chain stays connected for abrupt-completion
        // propagation (e.g. a panicking call in a case body reaching the
        // enclosing function's exceptional exit).
        result = n.(Go::SwitchStmt).getBody().getChild(index)
        or
        // The type-switch test statement is transparent (see `skipCfg`), so
        // expose the underlying type-assertion expression directly as a child
        // of the type switch, keeping the AST child chain connected.
        result = n.(Go::TypeSwitchStmt).getExpr() and index = 1
      ) and
      not skipCfg(result)
    }

    class Callable extends AstNode {
      Callable() {
        exists(this.(Go::FuncDef).getBody())
        or
        exists(this.(Go::File).getADecl())
      }
    }

    AstNode callableGetBody(Callable c) {
      result = c.(Go::FuncDef).getBody()
      or
      result = c.(Go::File)
    }

    class Parameter extends AstNode {
      Parameter() { this = any(Go::Parameter p).getDeclaration() }

      AstNode getPattern() { result = this }

      Expr getDefaultValue() { none() }
    }

    Parameter callableGetParameter(Callable c, int index) {
      result = c.(Go::FuncDef).getParameter(index).getDeclaration()
    }

    cached
    Callable getEnclosingCallable(AstNode node) {
      result = node.getEnclosingFunction()
      or
      not exists(node.getEnclosingFunction()) and
      result = node.getFile()
    }

    class Stmt = Go::Stmt;

    class LabeledStmt = Go::LabeledStmt;

    class Expr = Go::Expr;

    class BlockStmt extends Go::BlockStmt {
      BlockStmt() {
        not this = any(Go::FuncDef fd).getBody() and
        not this = any(Go::SwitchStmt sw).getBody() and
        not this = any(Go::SelectStmt sel).getBody()
      }

      Stmt getLastStmt() {
        exists(int last | result = this.getStmt(last) and not exists(this.getStmt(last + 1)))
      }
    }

    class ExprStmt extends Stmt instanceof Go::ExprStmt {
      // The `x.(type)` test statement of a type switch is transparent (see
      // `skipCfg`): the shared switch model evaluates the underlying
      // type-assertion expression directly as the switch expression. It must
      // therefore not be treated as an ordinary expression statement, whose
      // value would otherwise be propagated from the expression to the
      // statement (creating a spurious flow into the transparent wrapper).
      ExprStmt() { not this = any(Go::TypeSwitchStmt ts).getTest() }

      Expr getExpr() { result = Go::ExprStmt.super.getExpr() }
    }

    class IfStmt = Go::IfStmt;

    AstNode getIfInit(IfStmt ifstmt) { result = ifstmt.(Go::IfStmt).getInit() }

    class LoopStmt = Go::LoopStmt;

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

    class ForStmt extends LoopStmt instanceof Go::ForStmt {
      AstNode getInit(int index) { index = 0 and result = this.(Go::ForStmt).getInit() }

      Expr getCondition() { result = this.(Go::ForStmt).getCond() }

      AstNode getUpdate(int index) { index = 0 and result = this.(Go::ForStmt).getPost() }
    }

    class ForEachStmt extends LoopStmt instanceof Go::RangeStmt {
      Expr getVariable() { result = this.(Go::RangeStmt).getPattern() }

      Expr getCollection() { result = this.(Go::RangeStmt).getDomain() }
    }

    class BreakStmt = Go::BreakStmt;

    class ContinueStmt = Go::ContinueStmt;

    class FallthroughStmt = Go::FallthroughStmt;

    class GotoStmt = Go::GotoStmt;

    class ReturnStmt = Go::ReturnStmt;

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

    class Switch extends AstNode instanceof Go::SwitchStmt {
      Expr getExpr() { result = this.(Go::SwitchStmt).getExpr() }

      Case getCase(int index) { result = this.(Go::SwitchStmt).getCase(index) }

      Stmt getStmt(int index) {
        // Go nests each case clause's body statements under the clause rather
        // than in a flat list, so we expose a flattened view in which every
        // case clause is immediately followed by its own body statements. This
        // lets the shared library compute the body of a case as the statements
        // between it and the next clause.
        result =
          rank[index + 1](Go::Stmt s, int caseIdx, int inner |
            switchFlatItem(this, s, caseIdx, inner)
          |
            s order by caseIdx, inner
          )
      }
    }

    class Case extends AstNode {
      Case() { this = any(Go::SwitchStmt sw).getACase() }

      AstNode getPattern(int index) { result = this.(Go::CaseClause).getExpr(index) }

      Expr getGuard() { none() }

      AstNode getBody() { none() }
    }

    class DefaultCase extends Case {
      DefaultCase() { not exists(this.(Go::CaseClause).getAnExpr()) }
    }

    AstNode getSwitchInit(Switch switch) { result = switch.(Go::SwitchStmt).getInit() }

    predicate fallsThrough(Case c) { none() }

    /**
     * Holds if `s` is the flattened body element at position (`caseIdx`,
     * `inner`) of switch `sw`: either the `caseIdx`-th case clause itself (with
     * `inner` = -1) or its `inner`-th body statement.
     */
    private predicate switchFlatItem(Go::SwitchStmt sw, Go::Stmt s, int caseIdx, int inner) {
      s = sw.getCase(caseIdx) and inner = -1
      or
      s = sw.getCase(caseIdx).getStmt(inner)
    }

    class ConditionalExpr extends Expr {
      ConditionalExpr() { none() }

      Expr getCondition() { none() }

      Expr getThen() { none() }

      Expr getElse() { none() }
    }

    class BinaryExpr = Go::BinaryExpr;

    // Constant short-circuiting operators are folded at compile time and their
    // operands are not evaluated at run time, so they are not treated as
    // logical operators here (which would give their operands their own
    // evaluation nodes via `getLeftOperand`/`getRightOperand`/`getOperand`,
    // bypassing `skipCfg`). Instead they are handled as constant-root leaf
    // value nodes (see `postOrInOrder`).
    class LogicalAndExpr extends Go::LandExpr {
      LogicalAndExpr() { not this.isConst() }
    }

    class LogicalOrExpr extends Go::LorExpr {
      LogicalOrExpr() { not this.isConst() }
    }

    class NullCoalescingExpr extends BinaryExpr {
      NullCoalescingExpr() { none() }
    }

    class UnaryExpr = Go::UnaryExpr;

    class LogicalNotExpr extends Go::NotExpr {
      LogicalNotExpr() { not this.isConst() }
    }

    class BooleanLiteral extends Expr {
      boolean val;

      BooleanLiteral() {
        this.(Go::Ident).getName() = "true" and val = true
        or
        this.(Go::Ident).getName() = "false" and val = false
      }

      boolean getValue() { result = val }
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

  /** Predicates shared by the two stages of Go CFG construction. */
  private module Input1 implements Cfg0::InputSig1 {
    predicate cfgCachedStageRef() { CfgCachedStage::ref() }

    class CallableContext = Void;

    class Label = string;

    predicate hasLabel(Ast::AstNode n, Label l) {
      l = n.(Go::LabeledStmt).getLabel()
      or
      l = n.(Go::BreakStmt).getLabel()
      or
      l = n.(Go::ContinueStmt).getLabel()
      or
      l = n.(Go::GotoStmt).getLabel()
    }

    predicate preOrderExpr(Ast::Expr e) {
      // The call of a `defer` statement is not invoked at the statement
      // itself; its callee expression and arguments are evaluated in place,
      // but the call is only invoked later, at function exit (modeled by the
      // `defer-invoke` node and the final-stage defer steps). Marking it as
      // pre-order means no in-order "invocation" node (and hence no inline
      // exceptional-exit edge) is created at the `defer` statement.
      e = any(Go::DeferStmt s).getCall()
    }

    predicate postOrInOrder(Ast::AstNode n) {
      // References other than plain identifiers need an in-order value node
      // even when they have no CFG children. Basic literals, function literals,
      // and plain identifiers instead evaluate at their before node.
      n instanceof Go::ReferenceExpr and not n instanceof Go::Ident
      or
      // An empty composite literal (e.g. `T{}`) has no CFG children, so it too
      // needs an explicit in-order (allocation) node.
      n instanceof Go::CompositeLit
      or
      // A constant expression is folded at compile time and its sub-expressions
      // are not evaluated (they are pruned by `skipCfg`), so the constant root
      // has no CFG children. Except for basic literals and identifiers, it
      // needs an explicit in-order node to remain a single value-producing
      // leaf (e.g. `unsafe.Sizeof(test())`, `1 << 10`, or `!d` for constant `d`).
      constantRoot(n) and not n instanceof Go::BasicLit and not n instanceof Go::Ident
      or
      // Statements/declarations that compute a value or perform an operation and
      // are not among the statements the shared library makes post-order by
      // default.
      n instanceof Go::DeferStmt
      or
      n instanceof Go::GoStmt
      or
      n instanceof Go::CompoundAssignStmt
      or
      n instanceof Go::IncDecStmt
      or
      n instanceof Go::SelectStmt
      or
      n instanceof Go::SendStmt
    }

    predicate additionalNode(Ast::AstNode n, string tag, NormalSuccessor t) {
      t instanceof DirectSuccessor and
      (
        // Assignment write nodes: one per LHS
        exists(int i |
          (
            notBlankIdent(n.(Go::Assignment).getLhs(i)) and
            // A compound assignment (`x += y`) performs its write at its
            // post-order operation node rather than emitting a separate
            // `assign:i` write node (see
            // `IR::EvalCompoundAssignRhsInstruction`).
            not n instanceof Go::CompoundAssignStmt and
            // The `y := x.(type)` test statement of a type switch is transparent
            // (see `skipCfg`): the per-case implicit variables are written at the
            // case match nodes (see `IR::TypeSwitchImplicitVariableInstruction`),
            // so the guard itself emits no assignment write node.
            not n = any(Go::TypeSwitchStmt ts).getAssign() and
            // A tuple-destructuring assignment (`x, y = f()`) folds its per-target
            // write into the `extract` node (see `IR::ExtractWriteInstruction`).
            not extractNodeCondition(n, i)
            or
            // A `ValueSpec` without an initializer is written by its `zero-init`
            // node directly (see `IR::EvalImplicitInitInstruction`), and a
            // tuple-destructuring declaration (`var x, y = f()`) is written by its
            // `extract` node; only specs with a per-name initializer emit
            // `assign:i`.
            notBlankIdent(n.(Go::ValueSpec).getNameExpr(i)) and
            exists(n.(Go::ValueSpec).getAnInit()) and
            not extractNodeCondition(n, i)
          ) and
          tag = "assign:" + i.toString()
        )
        or
        // Get the next key-value pair produced by a `range` statement.
        n instanceof Go::RangeElementExpr and tag = "next"
        or
        // Tuple extraction nodes
        exists(int i |
          extractNodeCondition(n, i) and
          tag = "extract:" + i.toString()
        )
        or
        // Zero initialization (on the ValueSpec)
        exists(int i, Go::ValueSpec spec |
          n = spec and
          not exists(spec.getAnInit()) and
          exists(spec.getNameExpr(i)) and
          tag = "zero-init:" + i.toString()
        )
        or
        // Result write nodes in return statements
        exists(int i, Go::ReturnStmt ret |
          n = ret and
          hasResultSlot(ret.getEnclosingFunction(), i) and
          exists(ret.getAnExpr()) and
          tag = "result-write:" + i.toString()
        )
        or
        // Result read nodes (on the function body)
        exists(int i, Go::FuncDef fd |
          n = fd.getBody() and
          exists(fd.getBody()) and
          hasResultSlot(fd, i) and
          tag = "result-read:" + i.toString()
        )
        or
        // Result-variable zero-initialization (on the function body). This single
        // node computes the zero value and writes it to the result variable (see
        // `IR::EvalImplicitInitInstruction`); it is the same kind of node as the
        // `zero-init` of an uninitialised local variable.
        exists(int i, Go::FuncDef fd |
          n = fd.getBody() and
          exists(fd.getBody()) and
          exists(fd.getResultVar(i)) and
          tag = "zero-init:" + i.toString()
        )
        or
        // Implicit deref
        implicitDerefCondition(n) and tag = "implicit-deref"
        or
        // Literal element initialization
        n = any(Go::CompositeLit lit).getAnElement() and
        tag = "lit-init"
        or
        // Implicit field selection for promoted fields
        exists(int i, Go::Field implicitField |
          implicitFieldSelection(n, i, implicitField) and
          tag = "implicit-field:" + i.toString()
        )
        or
        // Deferred-call registration save nodes and exit-time restore/invocation nodes
        exists(Go::DeferStmt d | n = d.getCall() |
          deferHasSavedCallee(d) and tag = ["defer-callee-write", "defer-callee-read"]
          or
          deferHasSavedReceiver(d) and tag = ["defer-recv-write", "defer-recv-read"]
          or
          exists(int i |
            deferHasSavedArg(d, i) and
            tag = ["defer-arg-write:" + i.toString(), "defer-arg-read:" + i.toString()]
          )
          or
          tag = "defer-invoke"
        )
        or
        n instanceof Go::DeferStmt and tag = "catch-defer-panic"
        or
        catchesRegistrationPanic(n) and tag = "catch-panic"
        or
        mayReturn(n) and mayDeferParent(n) and tag = "catch-return"
      )
    }

    /** Helper: condition for MkExtractNode */
    private predicate extractNodeCondition(Ast::AstNode s, int i) {
      exists(Go::Assignment assgn |
        s = assgn and
        exists(assgn.getRhs()) and
        assgn.getNumLhs() > 1 and
        exists(assgn.getLhs(i))
      )
      or
      exists(Go::ValueSpec spec |
        s = spec and
        exists(spec.getInit()) and
        spec.getNumName() > 1 and
        exists(spec.getNameExpr(i))
      )
      or
      exists(Go::RangeElementExpr p | s = p |
        exists(p.getKey()) and i = 0
        or
        exists(p.getValue()) and i = 1
      )
      or
      exists(Go::ReturnStmt ret, Go::SignatureType rettp |
        s = ret and
        exists(ret.getExpr()) and
        rettp = ret.getEnclosingFunction().getType() and
        rettp.getNumResult() > 1 and
        exists(rettp.getResultType(i))
      )
      or
      exists(Go::CallExpr outer, Go::CallExpr inner | s = outer |
        inner = outer.getArgument(0).stripParens() and
        outer.getNumArgument() = 1 and
        exists(inner.getType().(Go::TupleType).getComponentType(i))
      )
    }

    /** Helper: condition for implicit dereference */
    private predicate implicitDerefCondition(Ast::AstNode e) {
      e.(Go::Expr).getType().getUnderlyingType() instanceof Go::PointerType and
      (
        exists(Go::SelectorExpr sel | e = sel.getBase() |
          sel = any(Go::Field f).getAReference()
          or
          exists(Go::Method m, Go::Type tp |
            sel = m.getAReference() and
            tp = m.getReceiver().getType().getUnderlyingType() and
            not tp instanceof Go::PointerType
          )
        )
        or
        e = any(Go::IndexExpr ie).getBase()
        or
        e = any(Go::SliceExpr se).getBase()
      )
    }

    /** Helper: blank identifier check */
    private predicate notBlankIdent(Go::Expr e) { not e instanceof Go::BlankIdent }

    /** Holds if `e` is invoked in a newly started goroutine. */
    private predicate isGoStmtCall(Ast::AstNode e) { e = any(Go::GoStmt s).getCall() }

    /** Helper: implicit field selection for promoted selectors */
    additional predicate implicitFieldSelection(Ast::AstNode e, int index, Go::Field implicitField) {
      exists(Go::StructType baseType, Go::PromotedField child, int implicitFieldDepth |
        baseType = e.(Go::PromotedSelector).getSelectedStructType() and
        (
          e.(Go::PromotedSelector).refersTo(child)
          or
          implicitFieldSelection(e, implicitFieldDepth + 1, child)
        )
      |
        child = baseType.getFieldOfEmbedded(implicitField, _, implicitFieldDepth + 1, _) and
        exists(Go::PromotedField explicitField, int explicitFieldDepth |
          e.(Go::PromotedSelector).refersTo(explicitField) and
          baseType.getFieldAtDepth(_, explicitFieldDepth) = explicitField
        |
          index = explicitFieldDepth - implicitFieldDepth and index > 0
        )
      )
      or
      exists(
        Go::StructType baseType, Go::PromotedMethod method, int mDepth, int implicitFieldDepth
      |
        baseType = e.(Go::PromotedSelector).getSelectedStructType() and
        e.(Go::PromotedSelector).refersTo(method) and
        baseType.getMethodAtDepth(_, mDepth) = method and
        index = mDepth - implicitFieldDepth and
        index > 0
      |
        method = baseType.getMethodOfEmbedded(implicitField, _, implicitFieldDepth + 1)
        or
        exists(Go::PromotedField child |
          child = baseType.getFieldOfEmbedded(implicitField, _, implicitFieldDepth + 1, _) and
          implicitFieldSelection(e, implicitFieldDepth + 1, child)
        )
      )
    }

    /**
     * Holds if `call` invokes a function that terminates the process or
     * goroutine without panicking (for example `os.Exit` or `log.Fatal`).
     */
    private predicate isProcessExitCall(Go::CallExpr call) {
      exists(Go::Function target | target = call.getTarget() |
        target.mustNotReturnNormally() and not target.mustPanic()
      )
    }

    additional predicate beginAbruptCompletion(
      Ast::AstNode ast, PreControlFlowNode n, AbruptCompletion c, boolean always
    ) {
      ast instanceof Go::CallExpr and
      not isGoStmtCall(ast) and
      not isProcessExitCall(ast) and
      (
        not exists(ast.(Go::CallExpr).getTarget()) or
        ast.(Go::CallExpr).getTarget().mayPanic()
      ) and
      n.isIn(ast) and
      c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
      always = false
      or
      ast instanceof Go::CallExpr and
      ast = any(Go::DeferStmt defer).getCall() and
      not isProcessExitCall(ast) and
      (
        not exists(ast.(Go::CallExpr).getTarget()) or
        ast.(Go::CallExpr).getTarget().mayPanic()
      ) and
      n.isAdditional(ast, "defer-invoke") and
      c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
      always = false
      or
      // Calls that always panic (e.g. `panic`, `log.Panic`) suppress normal
      // flow past the call site and unwind through active `defer` statements.
      ast instanceof Go::CallExpr and
      not isGoStmtCall(ast) and
      ast.(Go::CallExpr).getTarget().mustPanic() and
      n.isIn(ast) and
      c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
      always = true
      or
      ast instanceof Go::CallExpr and
      ast = any(Go::DeferStmt defer).getCall() and
      ast.(Go::CallExpr).getTarget().mustPanic() and
      n.isAdditional(ast, "defer-invoke") and
      c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
      always = true
      or
      // Calls that terminate without panicking (e.g. `os.Exit`, `log.Fatal`)
      // bypass `defer` statements and exit immediately.
      ast instanceof Go::CallExpr and
      not isGoStmtCall(ast) and
      isProcessExitCall(ast) and
      n.isIn(ast) and
      c.asSimpleAbruptCompletion() instanceof ExitSuccessor and
      always = true
      or
      ast instanceof Go::CallExpr and
      ast = any(Go::DeferStmt defer).getCall() and
      isProcessExitCall(ast) and
      n.isAdditional(ast, "defer-invoke") and
      c.asSimpleAbruptCompletion() instanceof ExitSuccessor and
      always = true
      or
      ast instanceof Go::DivExpr and
      not ast.(Go::Expr).isConst() and
      n.isIn(ast) and
      c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
      always = false
      or
      ast instanceof Go::DerefExpr and
      n.isIn(ast) and
      c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
      always = false
      or
      ast instanceof Go::TypeAssertExpr and
      not exists(Go::Assignment assgn |
        assgn.getNumLhs() = 2 and ast = assgn.getRhs().stripParens()
      ) and
      not exists(Go::ValueSpec vs | vs.getNumName() = 2 and ast = vs.getInit().stripParens()) and
      not exists(Go::TypeSwitchStmt ts | ast = ts.getExpr()) and
      n.isIn(ast) and
      c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
      always = false
      or
      ast instanceof Go::IndexExpr and
      n.isIn(ast) and
      c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
      always = false
      or
      ast instanceof Go::ConversionExpr and
      ast.(Go::ConversionExpr).getType().(Go::PointerType).getBaseType() instanceof Go::ArrayType and
      n.isIn(ast) and
      c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
      always = false
    }

    additional predicate endAbruptCompletion(
      Ast::AstNode ast, PreControlFlowNode n, AbruptCompletion c
    ) {
      ast instanceof Go::DeferStmt and
      n.isAdditional(ast, "catch-defer-panic") and
      c.getSuccessorType() instanceof ExceptionSuccessor
      or
      catchesRegistrationPanic(ast) and
      n.isAdditional(ast, "catch-panic") and
      c.getSuccessorType() instanceof ExceptionSuccessor
      or
      mayReturn(ast) and
      mayDeferParent(ast) and
      n.isAdditional(ast, "catch-return") and
      c.getSuccessorType() instanceof ReturnSuccessor
      or
      // An unlabeled `break` in a communication clause body terminates the
      // enclosing `select`. Labeled breaks are handled by the shared
      // `LabeledStmt` logic.
      exists(Go::SelectStmt sel, Go::CommClause cc |
        cc = sel.getACommClause() and
        ast = cc.getStmt(_) and
        n.isAfter(sel) and
        c.getSuccessorType() instanceof BreakSuccessor
      |
        not c.hasLabel(_)
      )
      or
      exists(Go::FuncDef fd |
        ast = fd.getBody() and
        not funcHasDefer(fd) and
        c.getSuccessorType() instanceof ReturnSuccessor and
        // If the function has result variables, route the return completion
        // through the result-read epilogue before reaching the function exit.
        exists(fd.getResultVar(0)) and
        n.isAdditional(fd.getBody(), "result-read:0")
      )
    }

    /** Holds if `ast` or one of its CFG children may panic. */
    private predicate mayPanic(Ast::AstNode ast) {
      ast instanceof Go::CallExpr and
      not ast = any(Go::DeferStmt s).getCall() and
      not isGoStmtCall(ast) and
      (not exists(ast.(Go::CallExpr).getTarget()) or ast.(Go::CallExpr).getTarget().mayPanic()) and
      not exists(Go::Function target | target = ast.(Go::CallExpr).getTarget() |
        target.mustNotReturnNormally() and not target.mustPanic()
      )
      or
      ast instanceof Go::DivExpr and not ast.(Go::Expr).isConst()
      or
      ast instanceof Go::DerefExpr
      or
      ast instanceof Go::TypeAssertExpr and
      not exists(Go::Assignment assgn |
        assgn.getNumLhs() = 2 and ast = assgn.getRhs().stripParens()
      ) and
      not exists(Go::ValueSpec vs | vs.getNumName() = 2 and ast = vs.getInit().stripParens()) and
      not exists(Go::TypeSwitchStmt ts | ast = ts.getExpr())
      or
      ast instanceof Go::IndexExpr
      or
      ast instanceof Go::ConversionExpr and
      ast.(Go::ConversionExpr).getType().(Go::PointerType).getBaseType() instanceof Go::ArrayType
      or
      mayPanic(Ast::getChild(ast, _))
    }

    /** Holds if `ast` or one of its CFG children may return abruptly. */
    private predicate mayReturn(Ast::AstNode ast) {
      ast instanceof Go::ReturnStmt
      or
      mayReturn(Ast::getChild(ast, _))
    }

    /** Holds if `ast` or one of its CFG children registers a deferred call. */
    private predicate mayDefer(Ast::AstNode ast) {
      ast instanceof Go::DeferStmt
      or
      mayDefer(Ast::getChild(ast, _))
    }

    /** Holds if the CFG parent of `ast` may register a deferred call. */
    private predicate mayDeferParent(Ast::AstNode ast) {
      exists(Ast::AstNode parent | ast = Ast::getChild(parent, _) and mayDefer(parent))
    }

    /**
     * Holds if `ast` catches panics occurring during normal execution so they
     * enter the enclosing function's deferred-call epilogue.
     *
     * `d.getCall()` itself is excluded because `"defer-invoke"` is attached to
     * `d.getCall()` and its exit-time panics must bubble to `d`'s
     * `"catch-defer-panic"` node instead; registration-time panics in subexpressions
     * of `d.getCall()` are caught on its direct CFG children.
     */
    private predicate catchesRegistrationPanic(Ast::AstNode ast) {
      not ast instanceof Go::DeferStmt and
      not ast = any(Go::DeferStmt d).getCall() and
      mayPanic(ast) and
      (
        mayDeferParent(ast)
        or
        ast = Ast::getChild(any(Go::DeferStmt d).getCall(), _)
      )
    }

    /** Holds if `fd` contains at least one `defer` statement. */
    cached
    additional predicate funcHasDefer(Go::FuncDef fd) {
      exists(Go::DeferStmt s | s.getEnclosingFunction() = fd) and
      CfgCachedStage::ref()
    }

    /**
     * Holds if `fd` has a result slot at index `i` that is written on `return`
     * and read at function exit: either a named result variable, or any result
     * of a function containing a `defer` statement.
     */
    private predicate hasResultSlot(Go::FuncDef fd, int i) {
      exists(fd.getResultVar(i))
      or
      hasUnnamedResultTemp(fd, i)
    }

    /**
     * Holds if `fd` has an unnamed result at index `i` that uses a synthetic
     * temporary because `fd` contains a `defer` statement.
     */
    cached
    additional predicate hasUnnamedResultTemp(Go::FuncDef fd, int i) {
      funcHasDefer(fd) and
      not exists(fd.getResultVar(i)) and
      exists(fd.getType().getResultType(i))
    }

    private Go::Expr getCalleeWrapper(Go::Expr inner) {
      result.(Go::ParenExpr).getExpr() = inner
      or
      result.(Go::GenericFunctionInstantiationExpr).getBase() = inner
    }

    pragma[inline]
    additional Go::Expr unwrapCallee(Go::Expr e) {
      not e instanceof Go::ParenExpr and
      not e instanceof Go::GenericFunctionInstantiationExpr and
      result = e
      or
      e = getCalleeWrapper+(result) and
      not result instanceof Go::ParenExpr and
      not result instanceof Go::GenericFunctionInstantiationExpr
    }

    /** Holds if `d` saves a method-call receiver at registration. */
    cached
    additional predicate deferHasSavedReceiver(Go::DeferStmt d) {
      exists(Go::SelectorExpr sel |
        sel = unwrapCallee(d.getCall().getCalleeExpr()) and
        not Ast::isSkipped(sel) and
        not Ast::isSkipped(sel.getBase().stripParens()) and
        sel.getSelector() = any(Go::Method m).getAReference() and
        sel.getBase().stripParens() instanceof Go::ValueExpr
      ) and
      CfgCachedStage::ref()
    }

    /** Holds if `d` saves a dynamically evaluated callee at registration. */
    cached
    additional predicate deferHasSavedCallee(Go::DeferStmt d) {
      not unwrapCallee(d.getCall().getCalleeExpr()) = any(Go::Function fn).getAReference() and
      not Ast::isSkipped(d.getCall().getCalleeExpr().stripParens()) and
      CfgCachedStage::ref()
    }

    /** Holds if `d` saves syntactic argument `arg` at index `i` (when not tuple-spread). */
    cached
    additional predicate deferSavedExprArg(Go::DeferStmt d, int i, Go::Expr arg) {
      not extractNodeCondition(d.getCall(), _) and
      arg =
        rank[i + 1](Go::Expr a, int j |
          a = d.getCall().getArgument(j) and
          not a.stripParens() instanceof Go::TypeExpr
        |
          a order by j
        ) and
      not Ast::isSkipped(arg.stripParens()) and
      CfgCachedStage::ref()
    }

    /** Holds if `d` saves an argument (either syntactic or tuple-extracted) at index `i`. */
    cached
    additional predicate deferHasSavedArg(Go::DeferStmt d, int i) {
      (
        extractNodeCondition(d.getCall(), i)
        or
        deferSavedExprArg(d, i, _)
      ) and
      CfgCachedStage::ref()
    }

    /**
     * Holds if `n` is the registration node of `defer` statement `s` (the
     * post-order node of the statement, reached once its call's arguments have
     * been evaluated).
     */
    private predicate deferRegistration(PreControlFlowNode n, Go::DeferStmt s) { n.isIn(s) }

    /**
     * Holds if `n` is the deferred-invocation node for `defer` statement `s`,
     * which models the deferred call running at function exit.
     */
    private predicate deferInvoke(PreControlFlowNode n, Go::DeferStmt s) {
      n.isAdditional(s.getCall(), "defer-invoke")
    }

    private string getDeferInvokeTag(Go::DeferStmt d, int ord) {
      deferHasSavedCallee(d) and result = "defer-callee-read" and ord = -2
      or
      deferHasSavedReceiver(d) and result = "defer-recv-read" and ord = -1
      or
      exists(int i |
        deferHasSavedArg(d, i) and
        result = "defer-arg-read:" + i.toString() and
        ord = i
      )
      or
      exists(d) and
      result = "defer-invoke" and
      ord = 1 + max(int k | k = -1 or deferHasSavedArg(d, k))
    }

    private string getRankedDeferInvokeTag(Go::DeferStmt d, int rnk) {
      result = rank[rnk](string tag, int ord | tag = getDeferInvokeTag(d, ord) | tag order by ord)
    }

    /**
     * Holds if `n` is the entry node of the exit-time invocation sequence of
     * `defer` statement `d` (first saved-value restore node, or `defer-invoke`
     * itself if `d` has no saved values).
     */
    private predicate deferInvokeEntry(PreControlFlowNode n, Go::DeferStmt d) {
      n.isAdditional(d.getCall(), getRankedDeferInvokeTag(d, 1))
    }

    /** Holds if invoking deferred call `s` may return normally. */
    additional predicate deferInvocationMayReturnNormally(Go::DeferStmt s) {
      not exists(Go::Function target | target = s.getCall().getTarget() |
        target.mustPanic() or target.mustNotReturnNormally()
      )
    }

    /** Holds if invoking deferred call `s` terminates without panic unwinding. */
    private predicate deferInvocationStopsUnwinding(Go::DeferStmt s) {
      isProcessExitCall(s.getCall())
    }

    /** Holds if invoking deferred call `s` may panic. */
    additional predicate deferInvocationMayPanic(Go::DeferStmt s) {
      not deferInvocationStopsUnwinding(s) and
      (
        not exists(s.getCall().getTarget()) or
        s.getCall().getTarget().mayPanic()
      )
    }

    /**
     * Holds if `d` may recover a panic in its enclosing function.
     *
     * In Go, `recover` only stops panicking when called directly by a deferred
     * function (and built-in functions cannot be used as function values).
     */
    cached
    additional predicate deferMayRecover(Go::DeferStmt d) {
      exists(Go::CallExpr call | call = d.getCall() |
        not call.getTarget() instanceof Go::BuiltinFunction and
        (
          exists(Go::FuncLit fl, Go::CallExpr rec |
            fl = unwrapCallee(call.getCalleeExpr()) and
            rec.getTarget() = Go::Builtin::recover() and
            rec.getEnclosingFunction() = fl
          )
          or
          not unwrapCallee(call.getCalleeExpr()) instanceof Go::FuncLit and
          (
            not exists(call.getTarget().getBody())
            or
            call.getTarget().getBody().getFile().hasBuildConstraints()
            or
            exists(Go::FuncDecl targetDecl, Go::CallExpr rec |
              targetDecl = call.getTarget().getFuncDecl() and
              rec.getTarget() = Go::Builtin::recover() and
              rec.getEnclosingFunction() = targetDecl
            )
          )
        )
      ) and
      CfgCachedStage::ref()
    }

    /**
     * Gets a defer-free successor of `n` that is not a `defer` registration
     * node. Walking this relation from a node stops at the next registration
     * node, which is how the reachability gate for deferred calls is computed.
     *
     * This is computed over the early CFG, before deferred-invocation edges are
     * added to the final CFG.
     */
    private PreControlFlowNode succBeforeNextDeferRegistration(PreControlFlowNode n) {
      earlySuccessor(n) = result and
      not deferRegistration(result, _)
    }

    /** Gets a successor of `n` in the early CFG, before deferred invocations are added. */
    private PreControlFlowNode earlySuccessor(PreControlFlowNode n) {
      exists(EarlyCfg2::ControlFlowNode early | early = n and result = early.getASuccessor())
    }

    /** Gets a node reachable from `start` over `succBeforeNextDeferRegistration`, reflexively. */
    private PreControlFlowNode reachableBeforeNextDeferRegistration(PreControlFlowNode start) {
      result = start
      or
      result = succBeforeNextDeferRegistration(reachableBeforeNextDeferRegistration(start))
    }

    /** Gets the entry node of `fd`. */
    private PreControlFlowNode funcEntry(Go::FuncDef fd) {
      result.(EntryNodeImpl).getEnclosingCallable() = fd
    }

    /**
     * Holds if `s` can be the first `defer` statement registered in `fd`, and
     * hence the last to run: its registration node is reachable from the entry
     * node without passing through another registration node.
     */
    additional predicate firstRegisteredDefer(Go::DeferStmt s, Go::FuncDef fd) {
      s.getEnclosingFunction() = fd and
      exists(PreControlFlowNode reg, PreControlFlowNode m |
        deferRegistration(reg, s) and
        m = reachableBeforeNextDeferRegistration(funcEntry(fd)) and
        earlySuccessor(m) = reg
      )
    }

    /**
     * Holds if the registration node of `laterRegistered` is the next registration
     * node reachable from the registration node of `earlierRegistered`. The later
     * registration therefore runs immediately before the earlier one (deferred calls
     * run in last-in-first-out order).
     */
    private predicate nextRegisteredDefer(
      Go::DeferStmt laterRegistered, Go::DeferStmt earlierRegistered
    ) {
      exists(
        PreControlFlowNode laterRegistration, PreControlFlowNode earlierRegistration,
        PreControlFlowNode m
      |
        deferRegistration(laterRegistration, laterRegistered) and
        deferRegistration(earlierRegistration, earlierRegistered) and
        m = reachableBeforeNextDeferRegistration(earlierRegistration) and
        earlySuccessor(m) = laterRegistration
      )
    }

    /**
     * Holds if `n` is a normal-exit predecessor of `fd`: a `return` statement
     * node, or the normal fall-through from the body's last statement.
     */
    private predicate normalExitPred(PreControlFlowNode n, Go::FuncDef fd) {
      exists(Ast::AstNode ast |
        ast.getEnclosingFunction() = fd and n.isAdditional(ast, "catch-return")
      )
      or
      n.isAfter(getLastRankedChild(fd.getBody()))
    }

    /**
     * Holds if `n` is an exceptional-exit predecessor of `fd`: the in-order
     * node of an operation that may panic. In Go, deferred functions run on
     * panic, so these nodes must also enter the deferred-call chain. Other
     * nonreturning calls, such as `os.Exit`, do not run deferred functions.
     */
    private predicate exceptionalExitPred(PreControlFlowNode n, Go::FuncDef fd) {
      exists(Ast::AstNode ast |
        ast.getEnclosingFunction() = fd and n.isAdditional(ast, "catch-panic")
      )
    }

    /**
     * Holds if, after running its deferred calls, `fd` should continue at
     * `target` on a normal exit. For functions with result slots this is the
     * start of the result-read epilogue; otherwise it is the function body's
     * `After` node.
     */
    private predicate deferChainExitTarget(Go::FuncDef fd, PreControlFlowNode target) {
      hasResultSlot(fd, 0) and target.isAdditional(fd.getBody(), "result-read:0")
      or
      not hasResultSlot(fd, _) and target.isAfter(fd.getBody())
    }

    /**
     * Holds if deferred statement `d` may be entered from a normal exit of its
     * enclosing function or after a later-registered `defer` finishes normally.
     */
    private predicate deferEnteredNormally(Go::DeferStmt d) {
      exists(PreControlFlowNode n, PreControlFlowNode reg |
        deferRegistration(reg, d) and
        reg instanceof EarlyCfg2::ControlFlowNode and
        normalExitPred(n, d.getEnclosingFunction()) and
        n = reachableBeforeNextDeferRegistration(reg)
      )
      or
      exists(Go::DeferStmt later |
        nextRegisteredDefer(later, d) and
        deferExitsNormally(later)
      )
    }

    /**
     * Holds if deferred statement `d` may be entered while an unrecovered panic
     * is unwinding.
     */
    private predicate deferEnteredPanicking(Go::DeferStmt d) {
      exists(PreControlFlowNode n, PreControlFlowNode reg |
        deferRegistration(reg, d) and
        reg instanceof EarlyCfg2::ControlFlowNode and
        exceptionalExitPred(n, d.getEnclosingFunction()) and
        n = reachableBeforeNextDeferRegistration(reg)
      )
      or
      exists(Go::DeferStmt later | nextRegisteredDefer(later, d) |
        deferExitsWithPriorPanic(later)
        or
        (deferEnteredNormally(later) or deferEnteredPanicking(later)) and
        deferInvocationMayPanic(later)
      )
    }

    /**
     * Holds if `d` may be entered while panicking and recover that panic.
     */
    cached
    additional predicate deferRecoversPanic(Go::DeferStmt d) {
      deferEnteredPanicking(d) and
      deferMayRecover(d) and
      deferInvocationMayReturnNormally(d)
    }

    /**
     * Holds if `d` may finish with normal control flow (either because it was
     * entered normally and returns normally, or because it recovers a panic).
     */
    additional predicate deferExitsNormally(Go::DeferStmt d) {
      deferInvocationMayReturnNormally(d) and
      (deferEnteredNormally(d) or deferRecoversPanic(d))
    }

    /**
     * Holds if `d` may return normally while an earlier panic remains active.
     */
    additional predicate deferExitsWithPriorPanic(Go::DeferStmt d) {
      deferInvocationMayReturnNormally(d) and
      deferEnteredPanicking(d)
    }

    additional predicate finalDeferStep(PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(Go::FuncDef fd | funcHasDefer(fd) |
        // restore saved callee/receiver/arguments in order before invoking the deferred call
        exists(Go::DeferStmt d, int rnk |
          d.getEnclosingFunction() = fd and
          n1.isAdditional(d.getCall(), getRankedDeferInvokeTag(d, rnk)) and
          n2.isAdditional(d.getCall(), getRankedDeferInvokeTag(d, rnk + 1))
        )
        or
        // an exit predecessor with no active defer flows straight to the exit target
        normalExitPred(n1, fd) and
        n1 = reachableBeforeNextDeferRegistration(funcEntry(fd)) and
        deferChainExitTarget(fd, n2)
        or
        // an exit predecessor flows to the invocation of the last-registered active defer
        exists(Go::DeferStmt d, PreControlFlowNode reg |
          deferRegistration(reg, d) and
          d.getEnclosingFunction() = fd and
          normalExitPred(n1, fd) and
          n1 = reachableBeforeNextDeferRegistration(reg) and
          deferInvokeEntry(n2, d)
        )
        or
        // deferred invocations chain in last-in-first-out order
        exists(Go::DeferStmt laterRegistered, Go::DeferStmt earlierRegistered |
          laterRegistered.getEnclosingFunction() = fd and
          nextRegisteredDefer(laterRegistered, earlierRegistered) and
          (deferExitsNormally(laterRegistered) or deferExitsWithPriorPanic(laterRegistered)) and
          deferInvoke(n1, laterRegistered) and
          deferInvokeEntry(n2, earlierRegistered)
        )
        or
        // a panic in a deferred invocation continues unwinding through earlier defers
        exists(Go::DeferStmt laterRegistered, Go::DeferStmt earlierRegistered |
          laterRegistered.getEnclosingFunction() = fd and
          nextRegisteredDefer(laterRegistered, earlierRegistered) and
          (deferEnteredNormally(laterRegistered) or deferEnteredPanicking(laterRegistered)) and
          deferInvocationMayPanic(laterRegistered) and
          n1.isAdditional(laterRegistered, "catch-defer-panic") and
          deferInvokeEntry(n2, earlierRegistered)
        )
        or
        // the invocation of the first-registered (last to run) defer flows to the exit target
        exists(Go::DeferStmt firstD |
          firstRegisteredDefer(firstD, fd) and
          deferExitsNormally(firstD) and
          deferInvoke(n1, firstD) and
          deferChainExitTarget(fd, n2)
        )
        or
        // a panic in or unwinding through the first-registered defer finishes at the exceptional exit
        exists(Go::DeferStmt firstD |
          firstRegisteredDefer(firstD, fd) and
          (
            (deferEnteredNormally(firstD) or deferEnteredPanicking(firstD)) and
            deferInvocationMayPanic(firstD)
            or
            deferExitsWithPriorPanic(firstD)
          ) and
          n1.isAdditional(firstD, "catch-defer-panic") and
          n2.(ExceptionalExitNodeImpl).getEnclosingCallable() = fd
        )
        or
        // a possible panic with active defers flows to the last-registered active defer
        exists(Go::DeferStmt d, PreControlFlowNode reg |
          deferRegistration(reg, d) and
          d.getEnclosingFunction() = fd and
          exceptionalExitPred(n1, fd) and
          n1 = reachableBeforeNextDeferRegistration(reg) and
          deferInvokeEntry(n2, d)
        )
        or
        // a possible panic with no active defer flows to the exceptional exit
        exceptionalExitPred(n1, fd) and
        n1 = reachableBeforeNextDeferRegistration(funcEntry(fd)) and
        n2.(ExceptionalExitNodeImpl).getEnclosingCallable() = fd
      )
    }

    additional predicate step(PreControlFlowNode n1, PreControlFlowNode n2) {
      rangeStmtStep(n1, n2) or
      selectStmtStep(n1, n2) or
      assignmentStep(n1, n2) or
      returnStep(n1, n2) or
      callExprStep(n1, n2) or
      indexExprStep(n1, n2) or
      sliceExprStep(n1, n2) or
      selectorExprStep(n1, n2) or
      compositeLitStep(n1, n2) or
      funcDefStep(n1, n2)
    }

    /**
     * Gets the non-skipped child of `parent` at rank `rnk` (1-based).
     * This mimics the shared library's getRankedChild for explicit sequencing of
     * function bodies and nodes with epilogues.
     */
    private Ast::AstNode getRankedChild(Ast::AstNode parent, int rnk) {
      (
        parent = any(Go::FuncDef fd).getBody()
        or
        exists(getEpilogueTag(parent, _))
      ) and
      result = rank[rnk](Ast::AstNode c, int ix | c = Ast::getChild(parent, ix) | c order by ix)
    }

    /** Gets the last non-skipped child of `parent`, or fails if none. */
    private Ast::AstNode getLastRankedChild(Ast::AstNode parent) {
      exists(int i |
        result = getRankedChild(parent, i) and
        not exists(getRankedChild(parent, i + 1))
      )
    }

    /** Routes into and between the children of `parent` in evaluation order. */
    private predicate childSequenceStep(
      Ast::AstNode parent, PreControlFlowNode n1, PreControlFlowNode n2
    ) {
      n1.isBefore(parent) and n2.isBefore(getRankedChild(parent, 1))
      or
      exists(int i |
        n1.isAfter(getRankedChild(parent, i)) and n2.isBefore(getRankedChild(parent, i + 1))
      )
    }

    /** Routes between consecutive epilogue nodes of `parent`. */
    private predicate epilogueSequenceStep(
      Ast::AstNode parent, PreControlFlowNode n1, PreControlFlowNode n2
    ) {
      exists(string tag1, string tag2 |
        epilogueTagSucc(parent, tag1, tag2) and
        n1.isAdditional(parent, tag1) and
        n2.isAdditional(parent, tag2)
      )
    }

    /** Routes into and between the epilogue nodes of `parent`. */
    private predicate epilogueStep(Ast::AstNode parent, PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(getFirstEpilogueTag(parent)) and childSequenceStep(parent, n1, n2)
      or
      n1.isAfter(getLastRankedChild(parent)) and
      n2.isAdditional(parent, getFirstEpilogueTag(parent))
      or
      not exists(getRankedChild(parent, _)) and
      n1.isBefore(parent) and
      n2.isAdditional(parent, getFirstEpilogueTag(parent))
      or
      epilogueSequenceStep(parent, n1, n2)
    }

    /**
     * Assignment flow: routes through LHS/RHS children, then through
     * additional nodes for extract, zero-init, and assign operations.
     */
    private predicate assignmentStep(PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(Ast::AstNode assgn |
        assgn instanceof Go::Assignment and
        not assgn instanceof Go::RecvStmt and
        // The `y := x.(type)` test statement of a type switch is transparent
        // (see `skipCfg`); the shared switch model evaluates the underlying
        // type-assertion expression directly, so this statement has no
        // assignment flow of its own.
        not assgn = any(Go::TypeSwitchStmt ts).getAssign()
        or
        assgn instanceof Go::ValueSpec
      |
        epilogueStep(assgn, n1, n2)
        or
        n1.isAdditional(assgn, getLastEpilogueTag(assgn)) and
        n2.isAfter(assgn)
      )
    }

    /** Gets a tuple-extraction epilogue tag and its order. */
    private string getExtractionEpilogueTag(Ast::AstNode node, int ord) {
      exists(int i |
        extractNodeCondition(node, i) and
        result = "extract:" + i.toString() and
        ord = 2 * i
      )
    }

    /** Gets an assignment epilogue tag and its order. */
    private string getAssignmentEpilogueTag(Ast::AstNode assgn, int ord) {
      exists(int j |
        (
          exists(Go::ValueSpec spec |
            assgn = spec and
            not exists(spec.getAnInit()) and
            exists(spec.getNameExpr(j)) and
            result = "zero-init:" + j.toString() and
            ord = 2 * j
          )
          or
          (
            notBlankIdent(assgn.(Go::Assignment).getLhs(j)) and
            // Compound assignments perform their write at their post-order
            // operation node, so they emit no separate `assign:j` node.
            not assgn instanceof Go::CompoundAssignStmt and
            // Tuple-destructuring targets are written by their `extract` node.
            not extractNodeCondition(assgn, j)
            or
            // A `ValueSpec` without an initializer is written by its `zero-init`
            // node directly, and a tuple-destructuring declaration by its
            // `extract` node, so only specs with a per-name initializer emit
            // `assign:j`.
            notBlankIdent(assgn.(Go::ValueSpec).getNameExpr(j)) and
            exists(assgn.(Go::ValueSpec).getAnInit()) and
            not extractNodeCondition(assgn, j)
          ) and
          result = "assign:" + j.toString() and
          ord = 2 * j + 1
        )
      )
    }

    /** Gets a result-write epilogue tag and its order. */
    private string getResultWriteEpilogueTag(Ast::AstNode node, int ord) {
      exists(int i, Go::ReturnStmt ret |
        node = ret and
        hasResultSlot(ret.getEnclosingFunction(), i) and
        exists(ret.getAnExpr()) and
        result = "result-write:" + i.toString() and
        ord = 2 * i + 1
      )
    }

    /** Gets a deferred-call registration save tag and its order. */
    private string getDeferWriteEpilogueTag(Ast::AstNode node, int ord) {
      exists(Go::DeferStmt d | node = d.getCall() |
        deferHasSavedCallee(d) and result = "defer-callee-write" and ord = -2
        or
        deferHasSavedReceiver(d) and result = "defer-recv-write" and ord = -1
        or
        exists(int i |
          deferHasSavedArg(d, i) and
          result = "defer-arg-write:" + i.toString() and
          ord = 2 * i + 1
        )
      )
    }

    /** Gets an epilogue tag and its order. */
    private string getEpilogueTag(Ast::AstNode node, int ord) {
      result = getExtractionEpilogueTag(node, ord)
      or
      result = getAssignmentEpilogueTag(node, ord)
      or
      result = getResultWriteEpilogueTag(node, ord)
      or
      result = getDeferWriteEpilogueTag(node, ord)
    }

    private string getRankedEpilogueTag(Ast::AstNode node, int rnk) {
      result = rank[rnk](string tag, int ord | tag = getEpilogueTag(node, ord) | tag order by ord)
    }

    private string getFirstEpilogueTag(Ast::AstNode node) { result = getRankedEpilogueTag(node, 1) }

    private string getLastEpilogueTag(Ast::AstNode node) {
      exists(int i |
        result = getRankedEpilogueTag(node, i) and
        not exists(getRankedEpilogueTag(node, i + 1))
      )
    }

    private predicate epilogueTagSucc(Ast::AstNode node, string tag1, string tag2) {
      exists(int i |
        tag1 = getRankedEpilogueTag(node, i) and
        tag2 = getRankedEpilogueTag(node, i + 1)
      )
    }

    /**
     * Return statement: evaluate expressions, extract tuples, write results,
     * then the return node.
     */
    private predicate returnStep(PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(Go::ReturnStmt ret |
        epilogueStep(ret, n1, n2)
        or
        n1.isAdditional(ret, getLastEpilogueTag(ret)) and
        n2.isIn(ret)
      )
    }

    /**
     * Call with spread arguments, e.g. `f(g())` where the inner call `g`
     * returns multiple results that are passed as the arguments of the outer
     * call `f`: evaluate the function expression and argument call, extract
     * each tuple element of the argument's result, then invoke the outer call.
     *
     * The tuple-extraction nodes are additional nodes (see
     * `extractNodeCondition`); without wiring them into the control flow they
     * would be unreachable and pruned, breaking data flow through `f(g())`.
     */
    private predicate callExprStep(PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(Go::CallExpr call |
        // Restrict to ordinary invoked calls; the calls of `defer`/`go`
        // statements do not use this tuple-extraction override.
        not call = any(Go::DeferStmt s).getCall() and
        not call = any(Go::GoStmt s).getCall() and
        extractNodeCondition(call, _)
      |
        epilogueStep(call, n1, n2)
        or
        n1.isAdditional(call, getLastEpilogueTag(call)) and n2.isIn(call)
        or
        n1.isIn(call) and
        n2.isAfter(call) and
        not beginAbruptCompletion(call, n1, _, true)
      )
      or
      // Deferred call registration: evaluate callee/receiver/arguments, extract
      // any spread tuple elements, and save them into synthetic temporaries
      // before registering the `defer` statement.
      exists(Go::DeferStmt d, Go::CallExpr call |
        call = d.getCall() and
        exists(getFirstEpilogueTag(call))
      |
        epilogueStep(call, n1, n2)
        or
        n1.isAdditional(call, getLastEpilogueTag(call)) and n2.isAfter(call)
      )
    }

    /**
     * Index expression: base -> implicit-deref? -> index -> In(indexExpr)
     */
    private predicate indexExprStep(PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(Go::IndexExpr ie |
        implicitDerefCondition(ie.getBase()) and
        (
          n1.isBefore(ie) and n2.isBefore(ie.getBase())
          or
          n1.isAfter(ie.getBase()) and n2.isAdditional(ie.getBase(), "implicit-deref")
          or
          n1.isAdditional(ie.getBase(), "implicit-deref") and n2.isBefore(ie.getIndex())
          or
          n1.isAfter(ie.getIndex()) and n2.isIn(ie)
          or
          n1.isIn(ie) and n2.isAfter(ie)
        )
      )
    }

    /**
     * Gets the bound expression of slice `se` at position `r` (`0` = low,
     * `1` = high, `2` = max), if it is present.
     */
    private Go::Expr sliceBoundExpr(Go::SliceExpr se, int r) {
      r = 0 and result = se.getLow()
      or
      r = 1 and result = se.getHigh()
      or
      r = 2 and result = se.getMax()
    }

    /**
     * Holds if, having finished evaluating the slice component at position `p`
     * (`-1` = base, `0` = low, `1` = high, `2` = max), `n2` is the control-flow
     * node to execute next: the next present bound in `low, high, max` order, or
     * the slice evaluation node `In(se)` if no further bound is present.
     *
     * Implicit (omitted) bounds have no control-flow node of their own, so
     * control simply skips over them.
     */
    bindingset[p]
    private predicate sliceNext(Go::SliceExpr se, int p, PreControlFlowNode n2) {
      exists(int q | q = min(int r | r > p and exists(sliceBoundExpr(se, r)) | r) |
        n2.isBefore(sliceBoundExpr(se, q))
      )
      or
      not exists(int r | r > p and exists(sliceBoundExpr(se, r))) and
      n2.isIn(se)
    }

    /**
     * Slice expression with implicit dereference: base -> implicit-deref ->
     * low? -> high? -> max? -> In(sliceExpr).
     *
     * Missing (implicit) bounds have no control-flow node of their own; the
     * implicit lower bound of `0` is modeled as a constant on the
     * `SliceInstruction` rather than as a separate node.
     */
    private predicate sliceExprStep(PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(Go::SliceExpr se | implicitDerefCondition(se.getBase()) |
        n1.isBefore(se) and n2.isBefore(se.getBase())
        or
        n1.isAfter(se.getBase()) and
        n2.isAdditional(se.getBase(), "implicit-deref")
        or
        n1.isAdditional(se.getBase(), "implicit-deref") and sliceNext(se, -1, n2)
        or
        n1.isAfter(se.getLow()) and sliceNext(se, 0, n2)
        or
        n1.isAfter(se.getHigh()) and sliceNext(se, 1, n2)
        or
        n1.isAfter(se.getMax()) and sliceNext(se, 2, n2)
        or
        n1.isIn(se) and n2.isAfter(se)
      )
    }

    /**
     * Selector expression with value base: base -> implicit-deref? ->
     * implicit-field-selections -> In(selector)
     */
    private predicate selectorExprStep(PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(Go::SelectorExpr sel |
        sel.getBase() instanceof Go::ValueExpr and
        (
          implicitDerefCondition(sel.getBase()) or
          implicitFieldSelection(sel, _, _)
        ) and
        (
          n1.isBefore(sel) and n2.isBefore(sel.getBase())
          or
          n1.isAfter(sel.getBase()) and
          not implicitDerefCondition(sel.getBase()) and
          (
            // Has implicit field reads: go to outermost (highest index)
            exists(int maxIdx |
              maxIdx = max(int i | implicitFieldSelection(sel, i, _)) and
              n2.isAdditional(sel, "implicit-field:" + maxIdx.toString())
            )
            or
            // No implicit field reads: go directly to In(sel)
            not implicitFieldSelection(sel, _, _) and n2.isIn(sel)
          )
          or
          n1.isAfter(sel.getBase()) and
          implicitDerefCondition(sel.getBase()) and
          n2.isAdditional(sel.getBase(), "implicit-deref")
          or
          n1.isAdditional(sel.getBase(), "implicit-deref") and
          (
            // Has implicit field reads: go to outermost (highest index)
            exists(int maxIdx |
              maxIdx = max(int i | implicitFieldSelection(sel, i, _)) and
              n2.isAdditional(sel, "implicit-field:" + maxIdx.toString())
            )
            or
            // No implicit field reads: go directly to In(sel)
            not implicitFieldSelection(sel, _, _) and n2.isIn(sel)
          )
          or
          exists(int i |
            i > 1 and
            implicitFieldSelection(sel, i, _) and
            implicitFieldSelection(sel, i - 1, _) and
            n1.isAdditional(sel, "implicit-field:" + i.toString()) and
            n2.isAdditional(sel, "implicit-field:" + (i - 1).toString())
          )
          or
          implicitFieldSelection(sel, 1, _) and
          n1.isAdditional(sel, "implicit-field:1") and
          n2.isIn(sel)
          or
          n1.isIn(sel) and n2.isAfter(sel)
        )
      )
    }

    /**
     * Composite literal: In(lit) -> element-init chain -> After(lit)
     * CompositeLit evaluates the literal (allocation) first (pre-order),
     * then initializes elements.
     */
    private predicate compositeLitStep(PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(Go::CompositeLit lit |
        n1.isBefore(lit) and n2.isIn(lit)
        or
        n1.isIn(lit) and
        (
          n2.isBefore(lit.getElement(0))
          or
          not exists(lit.getElement(_)) and n2.isAfter(lit)
        )
        or
        // Positional array/slice elements have an implicit index that is
        // modeled on the `lit-init` instruction itself (see
        // `IR::InitLiteralElementInstruction`) rather than as a separate node.
        exists(int i |
          n1.isAfter(lit.getElement(i)) and
          n2.isAdditional(lit.getElement(i), "lit-init")
          or
          n1.isAdditional(lit.getElement(i), "lit-init") and
          (
            n2.isBefore(lit.getElement(i + 1))
            or
            not exists(lit.getElement(i + 1)) and n2.isAfter(lit)
          )
        )
      )
    }

    private predicate rangeStmtStep(PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(Go::RangeElementExpr p |
        // The shared `ForEachStmt` model owns the loop skeleton (testing the
        // domain for emptiness, the `[LoopHeader]` join/branch point, and the
        // loop exit) and routes control flow into `Before(p)` and out of
        // `After(p)`, where `p` is the synthesized "range element" loop
        // variable. Here we get the next key-value pair and destructure it into
        // the key/value variables using the shared extract/assign epilogue
        // machinery.
        n1.isBefore(p) and n2.isAdditional(p, "next")
        or
        n1.isAdditional(p, "next") and
        (
          exists(getFirstEpilogueTag(p)) and
          n2.isAdditional(p, getFirstEpilogueTag(p))
          or
          not exists(getFirstEpilogueTag(p)) and n2.isAfter(p)
        )
        or
        epilogueSequenceStep(p, n1, n2)
        or
        n1.isAdditional(p, getLastEpilogueTag(p)) and n2.isAfter(p)
      )
    }

    private predicate commClauseBodyStart(
      Go::SelectStmt sel, Go::CommClause cc, PreControlFlowNode n
    ) {
      n.isBefore(cc.getStmt(0))
      or
      not exists(cc.getStmt(0)) and n.isAfter(sel)
    }

    private predicate selectCommPrepStart(Go::CommClause cc, PreControlFlowNode n) {
      exists(Go::RecvStmt recv | recv = cc.getComm() | n.isBefore(recv.getExpr().getOperand()))
      or
      exists(Go::SendStmt send | send = cc.getComm() | n.isBefore(send.getChannel()))
    }

    private predicate selectCommPrepEnd(Go::CommClause cc, PreControlFlowNode n) {
      exists(Go::RecvStmt recv | recv = cc.getComm() | n.isAfter(recv.getExpr().getOperand()))
      or
      exists(Go::SendStmt send | send = cc.getComm() | n.isAfter(send.getValue()))
    }

    private predicate selectCommPrepStep(
      Go::CommClause cc, PreControlFlowNode n1, PreControlFlowNode n2
    ) {
      exists(Go::SendStmt send | send = cc.getComm() |
        n1.isAfter(send.getChannel()) and n2.isBefore(send.getValue())
      )
    }

    /**
     * Holds if there is a control-flow step from `n1` to `n2` for the
     * communication operation of a comm clause of `sel` that has been selected.
     *
     * The channel operands (and, for a send, the value) of every clause are
     * evaluated up front in the prep phase (see `selectCommPrepStart` and
     * friends), and the `select` then non-deterministically dispatches to one
     * clause via `In(sel) -> Before(cc) -> Before(comm)`. Explicit steps from
     * the communication statement's `Before` node then skip the operands that
     * were already evaluated during preparation and perform the selected
     * communication.
     */
    private predicate selectedCommStep(
      Go::SelectStmt sel, PreControlFlowNode n1, PreControlFlowNode n2
    ) {
      exists(Go::SendStmt send | send = sel.getACommClause().getComm() |
        n1.isBefore(send) and n2.isIn(send)
        or
        // The send communication happens at `In(send)`; flow then continues to
        // the clause body via `selectStmtStep`.
        n1.isIn(send) and n2.isAfter(send)
      )
    }

    private predicate selectRecvStmtStep(
      Go::SelectStmt sel, Go::CommClause cc, Go::RecvStmt recv, PreControlFlowNode n1,
      PreControlFlowNode n2
    ) {
      cc = sel.getACommClause() and
      recv = cc.getComm() and
      (
        n1.isBefore(recv) and n2.isBefore(recv.getExpr())
        or
        n1.isBefore(recv.getExpr()) and n2.isIn(recv.getExpr())
        or
        n1.isIn(recv.getExpr()) and
        (
          n2.isBefore(recv.getLhs(0))
          or
          not exists(recv.getLhs(0)) and commClauseBodyStart(sel, cc, n2)
        )
        or
        exists(int j | n1.isAfter(recv.getLhs(j)) and n2.isBefore(recv.getLhs(j + 1)))
        or
        exists(int last | exists(recv.getLhs(last)) and not exists(recv.getLhs(last + 1)) |
          n1.isAfter(recv.getLhs(last)) and
          n2.isAdditional(recv, getFirstEpilogueTag(recv))
        )
        or
        exists(int last | exists(recv.getLhs(last)) and not exists(recv.getLhs(last + 1)) |
          not exists(getFirstEpilogueTag(recv)) and
          n1.isAfter(recv.getLhs(last)) and
          commClauseBodyStart(sel, cc, n2)
        )
        or
        epilogueSequenceStep(recv, n1, n2)
        or
        n1.isAdditional(recv, getLastEpilogueTag(recv)) and
        commClauseBodyStart(sel, cc, n2)
      )
    }

    private predicate selectStmtStep(PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(Go::SelectStmt sel |
        selectedCommStep(sel, n1, n2)
        or
        n1.isBefore(sel) and
        (
          selectCommPrepStart(sel.getNonDefaultCommClause(0), n2)
          or
          not exists(sel.getNonDefaultCommClause(0)) and n2.isIn(sel)
        )
        or
        exists(Go::CommClause cc, int i | cc = sel.getNonDefaultCommClause(i) |
          selectCommPrepStep(cc, n1, n2)
          or
          selectCommPrepEnd(cc, n1) and
          (
            selectCommPrepStart(sel.getNonDefaultCommClause(i + 1), n2)
            or
            not exists(sel.getNonDefaultCommClause(i + 1)) and n2.isIn(sel)
          )
        )
        or
        n1.isIn(sel) and
        exists(Go::CommClause cc | sel.getACommClause() = cc | n2.isBefore(cc))
        or
        exists(Go::CommClause cc | sel.getACommClause() = cc |
          n1.isBefore(cc) and
          (
            n2.isBefore(cc.getComm())
            or
            not exists(cc.getComm()) and commClauseBodyStart(sel, cc, n2)
          )
          or
          exists(Go::RecvStmt recv | selectRecvStmtStep(sel, cc, recv, n1, n2))
          or
          n1.isAfter(cc.getComm().(Go::SendStmt)) and commClauseBodyStart(sel, cc, n2)
          or
          exists(int j | n1.isAfter(cc.getStmt(j)) and n2.isBefore(cc.getStmt(j + 1)))
          or
          exists(int last |
            last = max(int j | exists(cc.getStmt(j))) and
            n1.isAfter(cc.getStmt(last)) and
            n2.isAfter(sel)
          )
        )
      )
    }

    private predicate hasFuncDefPrologue(Go::FuncDef fd) { exists(fd.getResultVar(_)) }

    private predicate funcDefBodyStart(Go::FuncDef fd, PreControlFlowNode n) {
      n.isBefore(getRankedChild(fd.getBody(), 1))
      or
      not exists(getRankedChild(fd.getBody(), _)) and
      n.isAdditional(fd.getBody(), "result-read:0")
    }

    /**
     * Function body flow for named result variables: `Before(body)` ->
     * `zero-init:0` -> ... -> first statement -> ... -> `result-read:0` -> ...
     * -> `After(body)`. Parameters precede `Before(body)` through the shared
     * callable flow. Return and defer handling route into the result-read
     * sequence separately; this predicate sequences its nodes and routes
     * defer-free fall-through into it.
     */
    private predicate funcDefStep(PreControlFlowNode n1, PreControlFlowNode n2) {
      exists(Go::FuncDef fd | exists(fd.getBody()) |
        funcHasDefer(fd) and
        not hasFuncDefPrologue(fd) and
        n1.isBefore(fd.getBody()) and
        n2.isBefore(getRankedChild(fd.getBody(), 1))
        or
        (hasFuncDefPrologue(fd) or funcHasDefer(fd)) and
        exists(int i |
          n1.isAfter(getRankedChild(fd.getBody(), i)) and
          n2.isBefore(getRankedChild(fd.getBody(), i + 1))
        )
        or
        n1.isBefore(fd.getBody()) and
        exists(fd.getResultVar(0)) and
        n2.isAdditional(fd.getBody(), "zero-init:0")
        or
        exists(int j | exists(fd.getResultVar(j)) |
          n1.isAdditional(fd.getBody(), "zero-init:" + j.toString()) and
          (
            exists(fd.getResultVar(j + 1)) and
            n2.isAdditional(fd.getBody(), "zero-init:" + (j + 1).toString())
            or
            not exists(fd.getResultVar(j + 1)) and
            funcDefBodyStart(fd, n2)
          )
        )
        or
        exists(int j | hasResultSlot(fd, j) and hasResultSlot(fd, j + 1) |
          n1.isAdditional(fd.getBody(), "result-read:" + j.toString()) and
          n2.isAdditional(fd.getBody(), "result-read:" + (j + 1).toString())
        )
        or
        not funcHasDefer(fd) and
        exists(fd.getResultVar(0)) and
        n1.isAfter(getLastRankedChild(fd.getBody())) and
        n2.isAdditional(fd.getBody(), "result-read:0")
        or
        exists(int j |
          hasResultSlot(fd, j) and
          not hasResultSlot(fd, j + 1) and
          n1.isAdditional(fd.getBody(), "result-read:" + j.toString()) and
          n2.isAfter(fd.getBody())
        )
      )
    }
  }

  /**
   * Builds the CFG used to determine which `defer` statements have been registered.
   * Only functions containing `defer` statements need this auxiliary stage.
   */
  private module EarlyInput2 implements Cfg1::InputSig2 {
    predicate includeCallableEntry(Ast::Callable callable) {
      callable = any(Go::DeferStmt stmt).getEnclosingFunction()
    }

    predicate beginAbruptCompletion(
      Ast::AstNode ast, PreControlFlowNode n, AbruptCompletion c, boolean always
    ) {
      Input1::beginAbruptCompletion(ast, n, c, always)
    }

    predicate endAbruptCompletion(Ast::AstNode ast, PreControlFlowNode n, AbruptCompletion c) {
      Input1::endAbruptCompletion(ast, n, c)
      or
      exists(Go::FuncDef fd |
        ast = fd.getBody() and
        c.getSuccessorType() instanceof ReturnSuccessor and
        Input1::funcHasDefer(fd) and
        (
          exists(fd.getResultVar(0)) or
          exists(fd.getType().getResultType(0))
        ) and
        n.isAdditional(fd.getBody(), "result-read:0")
      )
    }

    predicate step(PreControlFlowNode n1, PreControlFlowNode n2) { Input1::step(n1, n2) }
  }

  /** Builds the final Go CFG, including deferred invocations. */
  private module FinalInput2 implements Cfg1::InputSig2 {
    predicate beginAbruptCompletion(
      Ast::AstNode ast, PreControlFlowNode n, AbruptCompletion c, boolean always
    ) {
      Input1::beginAbruptCompletion(ast, n, c, always)
      or
      // An unrecovered panic entering the defer chain exits exceptionally after
      // the first-registered (last-to-run) defer finishes, even if that defer's
      // callee cannot panic itself (for example `defer clear(s)`).
      exists(Go::DeferStmt firstD, Go::FuncDef fd |
        firstD.getEnclosingFunction() = fd and
        Input1::firstRegisteredDefer(firstD, fd) and
        Input1::deferExitsWithPriorPanic(firstD) and
        not Input1::deferInvocationMayPanic(firstD) and
        ast = firstD.getCall() and
        n.isAdditional(ast, "defer-invoke") and
        c.asSimpleAbruptCompletion() instanceof ExceptionSuccessor and
        if Input1::deferExitsNormally(firstD) then always = false else always = true
      )
    }

    predicate endAbruptCompletion(Ast::AstNode ast, PreControlFlowNode n, AbruptCompletion c) {
      Input1::endAbruptCompletion(ast, n, c)
    }

    predicate step(PreControlFlowNode n1, PreControlFlowNode n2) {
      Input1::step(n1, n2) or Input1::finalDeferStep(n1, n2)
    }
  }
}
