/**
 * Provides a shared implementation of control flow graphs (CFGs).
 *
 * The implementation is built on a common AST signature, which contains many
 * AST constructs that are common across languages. Language-specific AST
 * constructs can be given control flow semantics separately and seamlessly
 * integrated into the shared CFG. Any parts of the AST without explicit
 * control flow semantics will be given a default left-to-right evaluation
 * order with an option to choose between pre-order and post-order. By default,
 * most expressions are evaluated in post-order, while most statements are
 * evaluated in pre-order, but there are several exceptions to this.
 *
 * Control flow nodes are synthesized such that each AST node is represented by
 * a unique control flow node. Each AST node also gets associated "before" and
 * "after" control flow nodes, which represent the points in the control flow
 * before and after the normal execution of the AST node, respectively. For
 * simple leaf nodes, the "before" and "after" nodes are merged into a single
 * node. For AST nodes in conditional contexts, there are two different "after"
 * nodes representing the different possible values of the AST node.
 */
overlay[local?]
module;

private import codeql.util.Boolean
private import codeql.util.FileSystem
private import codeql.util.Location
private import SuccessorType

signature class TypSig;

signature module AstSig<LocationSig Location> {
  /** An AST node. */
  class AstNode {
    /** Gets a textual representation of this AST node. */
    string toString();

    /** Gets the location of this AST node. */
    Location getLocation();
  }

  /** Gets the child of AST node `n` at the specified index. */
  AstNode getChild(AstNode n, int index);

  /** Gets the immediately enclosing callable that contains `node`. */
  Callable getEnclosingCallable(AstNode node);

  /** A callable, for example a function, method, constructor, or top-level script. */
  class Callable extends AstNode;

  /** Gets the body of callable `c`, if any. */
  AstNode callableGetBody(Callable c);

  /** A parameter of a callable. */
  class Parameter extends AstNode {
    /**
     * Gets the pattern associated with this parameter.
     *
     * The pattern is included in the CFG while the parameter itself is not.
     * Although, in simple cases that do not involve destructuring, it is
     * allowed for the pattern to be equal to the parameter.
     */
    AstNode getPattern();

    /** Gets the default value of this parameter, if any. */
    Expr getDefaultValue();
  }

  /** Gets the `index`th parameter of callable `c`. */
  Parameter callableGetParameter(Callable c, int index);

  /** A statement. */
  class Stmt extends AstNode;

  /** A labeled statement. */
  class LabeledStmt extends Stmt {
    /** Gets the statement carrying the label. */
    Stmt getStmt();
  }

  /** An expression. */
  class Expr extends AstNode;

  /**
   * A block statement, which is a sequence of statements that are executed in
   * order.
   */
  class BlockStmt extends Stmt {
    /** Gets the `n`th (zero-based) statement in this block. */
    Stmt getStmt(int n);

    /** Gets the last statement in this block. */
    Stmt getLastStmt();
  }

  /** An expression statement. */
  class ExprStmt extends Stmt {
    /** Gets the expression in this expression statement. */
    Expr getExpr();
  }

  /** An `if` statement. */
  class IfStmt extends Stmt {
    /** Gets the condition of this `if` statement. */
    Expr getCondition();

    /** Gets the `then` (true) branch of this `if` statement. */
    Stmt getThen();

    /** Gets the `else` (false) branch of this `if` statement, if any. */
    Stmt getElse();
  }

  /** Gets the initializer of `if` statement `ifstmt`, if any. */
  default AstNode getIfInit(IfStmt ifstmt) { none() }

  /**
   * A loop statement. Loop statements are further subclassed into specific
   * types of loops.
   */
  class LoopStmt extends Stmt {
    /** Gets the body of this loop statement. */
    Stmt getBody();
  }

  /** A `while` loop statement. */
  class WhileStmt extends LoopStmt {
    /** Gets the boolean condition of this `while` loop. */
    Expr getCondition();
  }

  /** A `do-while` loop statement. */
  class DoStmt extends LoopStmt {
    /** Gets the boolean condition of this `do-while` loop. */
    Expr getCondition();
  }

  /** An `until` loop statement. */
  class UntilStmt extends LoopStmt {
    /** Gets the boolean condition of this `until` loop. */
    Expr getCondition();
  }

  /** A traditional C-style `for` loop. */
  class ForStmt extends LoopStmt {
    /** Gets the initializer of the loop at the specified (zero-based) position, if any. */
    AstNode getInit(int index);

    /** Gets the boolean condition of this `for` loop. */
    Expr getCondition();

    /** Gets the update of this loop at the specified (zero-based) position, if any. */
    AstNode getUpdate(int index);
  }

  /** A for-loop that iterates over the elements of a collection. */
  class ForEachStmt extends LoopStmt {
    /** Gets the variable declaration of this `foreach` loop. */
    Expr getVariable();

    /** Gets the collection expression of this `foreach` loop. */
    Expr getCollection();
  }

  /** Gets the loop guard of the given `loop`, if any. */
  default AstNode getLoopGuard(ForEachStmt loop) { none() }

  /**
   * A `break` statement.
   *
   * Break statements complete abruptly and break out of a loop or switch.
   */
  class BreakStmt extends Stmt;

  /**
   * A `continue` statement.
   *
   * Continue statements complete abruptly and continue to the next iteration
   * of a loop.
   */
  class ContinueStmt extends Stmt;

  /**
   * A `fallthrough` statement.
   *
   * Fallthrough statements complete abruptly and continue at the next switch
   * case's body, without evaluating its pattern or guard.
   */
  class FallthroughStmt extends Stmt;

  /**
   * A `goto` statement.
   *
   * Goto statements complete abruptly and jump to a labeled statement.
   */
  class GotoStmt extends Stmt;

  /**
   * A `return` statement.
   *
   * Return statements complete abruptly and return control to the caller of
   * the enclosing callable.
   */
  class ReturnStmt extends Stmt {
    /** Gets the expression being returned, if any. */
    Expr getExpr();
  }

  /**
   * A `throw` statement or expression.
   *
   * Throw statements/expressions complete abruptly and throw an exception.
   */
  class Throw extends AstNode {
    /** Gets the expression being thrown. */
    Expr getExpr();
  }

  /** A `try` statement with `catch` and/or `finally` clauses. */
  class TryStmt extends Stmt {
    /**
     * Gets the body of this `try` statement at the specified (zero-based)
     * position `index`. In some languages, there is only ever a single body
     * (with `index` 0).
     */
    AstNode getBody(int index);

    /**
     * Gets the `catch` clause at the specified (zero-based) position `index`
     * in this `try` statement.
     */
    CatchClause getCatch(int index);

    /** Gets the `finally` block of this `try` statement, if any. */
    Stmt getFinally();
  }

  /**
   * Gets the `else` block of this `try` statement, if any.
   *
   * Only some languages (e.g. Python) support `try-else` constructs.
   */
  default AstNode getTryElse(TryStmt try) { none() }

  /**
   * Gets the `else` block of loop statement `loop`, if any.
   *
   * Only some languages (e.g. Python) support `for-else` constructs.
   */
  default AstNode getLoopElse(LoopStmt loop) { none() }

  /** A catch clause in a try statement. */
  class CatchClause extends AstNode {
    /**
     * Gets the pattern matched by this catch clause, if any.
     *
     * A catch clause without a pattern is a catch-all that matches any exception.
     */
    AstNode getPattern();

    /**
     * Gets the variable declared by this catch clause, if any.
     *
     * Some languages include the variable binding as part of the pattern.
     */
    AstNode getVariable();

    /** Gets the guard condition of this catch clause, if any. */
    Expr getCondition();

    /** Gets the body of this catch clause, if any. */
    Stmt getBody();
  }

  /**
   * A switch.
   *
   * A switch tests an expression against a number of cases, and executes the
   * body of the first matching case.
   */
  class Switch extends AstNode {
    /**
     * Gets the expression being switched on.
     *
     * In some languages this is optional, in which case this predicate then
     * might not hold.
     */
    Expr getExpr();

    /** Gets the case at the specified (zero-based) `index`. */
    Case getCase(int index);

    /**
     * Gets the statement at the specified (zero-based) `index`, if any.
     *
     * Depending on the language, switches may have their case bodies nested
     * under the case nodes, which may or may not be statements themselves, or
     * the switches may have a flat structure where the cases are just labels
     * and the case bodies are sequences of statements between case statements.
     * This predicate accommodates the latter.
     */
    Stmt getStmt(int index);
  }

  /**
   * Gets the initializer of `switch` statement `switch`, if any.
   *
   * Only some languages (e.g. Go) support an initializer that is evaluated
   * before the switch expression.
   */
  default AstNode getSwitchInit(Switch switch) { none() }

  /**
   * Holds if `switch` statements consume breaks.
   *
   * This is for example the case in Java and C#, but not in Rust.
   */
  default predicate switchConsumeBreaks() { any() }

  /** A case in a switch. */
  class Case extends AstNode {
    /** Gets the pattern being matched by this case at the specified (zero-based) `index`. */
    AstNode getPattern(int index);

    /** Gets the guard expression of this case, if any. */
    Expr getGuard();

    /**
     * Gets the body of this case, if any.
     *
     * A case can either have a body as a single child AST node given by this
     * predicate, or it can have an implicit body given by the sequence of
     * statements between this case and the next case.
     */
    AstNode getBody();
  }

  class DefaultCase extends Case;

  /**
   * Holds if this case can fall through to the next case if it is not
   * otherwise prevented with a `break` or similar.
   */
  default predicate fallsThrough(Case c) { not exists(c.getBody()) }

  /** A ternary conditional expression. */
  class ConditionalExpr extends Expr {
    /** Gets the condition of this expression. */
    Expr getCondition();

    /** Gets the true branch of this expression. */
    Expr getThen();

    /** Gets the false branch of this expression. */
    Expr getElse();
  }

  /** A binary expression. */
  class BinaryExpr extends Expr {
    /** Gets the left operand of this binary expression. */
    Expr getLeftOperand();

    /** Gets the right operand of this binary expression. */
    Expr getRightOperand();
  }

  /** A short-circuiting logical AND expression. */
  class LogicalAndExpr extends BinaryExpr;

  /** A short-circuiting logical OR expression. */
  class LogicalOrExpr extends BinaryExpr;

  /** A short-circuiting null-coalescing expression. */
  class NullCoalescingExpr extends BinaryExpr;

  /** A unary expression. */
  class UnaryExpr extends Expr {
    /** Gets the operand of this unary expression. */
    Expr getOperand();
  }

  /** A logical NOT expression. */
  class LogicalNotExpr extends UnaryExpr;

  /**
   * An assignment expression, either compound or simple.
   *
   * Examples:
   *
   * ```
   * x = y
   * sum += element
   * ```
   */
  class Assignment extends BinaryExpr;

  /** A simple assignment expression, for example `x = y`. */
  class AssignExpr extends Assignment;

  /** A compound assignment expression, for example `x += y` or `x ??= y`. */
  class CompoundAssignment extends Assignment;

  /** A short-circuiting logical AND compound assignment expression. */
  class AssignLogicalAndExpr extends CompoundAssignment;

  /** A short-circuiting logical OR compound assignment expression. */
  class AssignLogicalOrExpr extends CompoundAssignment;

  /** A short-circuiting null-coalescing compound assignment expression. */
  class AssignNullCoalescingExpr extends CompoundAssignment;

  /** A boolean literal expression. */
  class BooleanLiteral extends Expr {
    /** Gets the boolean value of this literal. */
    boolean getValue();
  }

  /**
   * A pattern that can match or fail to match a value.
   *
   * Sub patterns, if any, are treated conjunctively, which means they all must
   * match in order for the whole pattern to match (unless this pattern is an
   * `OrPattern` or a `NotPattern`).
   */
  class Pattern extends AstNode;

  /**
   * A pattern that matches when all of its nested patterns match, but does not
   * by itself perform any test.
   */
  class AndPattern extends Pattern;

  /**
   * A pattern that matches when any of its nested patterns match, but does not
   * by itself perform any test.
   */
  class OrPattern extends Pattern;

  /**
   * A pattern that matches when its nested pattern does not match, but does not
   * by itself perform any test.
   */
  class NotPattern extends Pattern {
    /** Gets the nested pattern that this pattern negates. */
    Pattern getNegatedPattern();
  }

  /**
   * A pattern that binds a value to a variable. Such a pattern does not by itself
   * perform a test, but it may be a sub pattern of a pattern that performs for
   * example a constructor test, `Some(x)`, or a type test, `int x`.
   */
  class BindingPattern extends Pattern;

  /**
   * A pattern matching expression.
   *
   * In Java this is `x instanceof Pattern`, and in C# this is `x is Pattern`.
   */
  class PatternMatchExpr extends Expr {
    /** Gets the expression being matched. */
    Expr getExpr();

    /** Gets the pattern being matched against. */
    AstNode getPattern();
  }
}

/**
 * Constructs the initial setup for a control flow graph. The construction is
 * completed by subsequent instatiation of `Make1` and `Make2`.
 *
 * A complete instantiation can look as follows:
 * ```ql
 *   private module Input implements InputSig1, InputSig2 { .. }
 *   private module Cfg0 = Make0<Location, Ast>;
 *   private module Cfg1 = Make1<Input>;
 *   private module Cfg2 = Make2<Input>;
 *   private import Cfg0
 *   private import Cfg1
 *   private import Cfg2
 *   import Public
 * ```
 */
module Make0<LocationSig Location, AstSig<Location> Ast> {
  private import Ast

  signature module InputSig1 {
    /**
     * Reference to the cached stage of the control flow graph. Should be
     * instantiated with `CfgCachedStage::ref()`.
     */
    predicate cfgCachedStageRef();

    /**
     * Reverse references to the cached predicates that reference
     * `CfgCachedStage::ref()`.
     */
    default predicate cfgCachedStageRevRef() { any() }

    /**
     * A label used for matching jump sources and targets, for example in goto
     * statements.
     */
    bindingset[this]
    class Label {
      /** Gets a textual representation of this label. */
      bindingset[this]
      string toString();
    }

    /** Holds if the node `n` directly has the label `l`. */
    default predicate hasLabel(AstNode n, Label l) { none() }

    /**
     * Holds if the value of `child` is propagated to `parent`. For example,
     * the right-hand side of short-circuiting expressions.
     *
     * This predicate is only relevant for AST constructs that are not already
     * handled by this library.
     */
    default predicate propagatesValue(AstNode child, AstNode parent) { none() }

    /**
     * Holds if `n` is in a conditional context of kind `kind`. For example,
     * the left-hand side of a short-circuiting `&&` expression is in a
     * boolean conditional context.
     *
     * This predicate is only relevant for AST constructs that are not already
     * handled by this library.
     */
    default predicate inConditionalContext(AstNode n, ConditionKind kind) { none() }

    /**
     * Holds if `e` is executed in pre-order. This is typical for expressions
     * that are pure control-flow constructions without calculation or side
     * effects, such as `ConditionalExpr` and `Switch` expressions.
     *
     * This predicate is only relevant for AST constructs that are not already
     * handled by this library.
     */
    default predicate preOrderExpr(Expr e) { none() }

    /**
     * Holds if `n` is executed in post-order or in-order. This means that an
     * additional node is created to represent `n` in the control flow graph.
     * Otherwise, `n` is represented by the "before" node.
     *
     * This predicate is only relevant for AST constructs that are not already
     * handled by this library.
     */
    default predicate postOrInOrder(AstNode n) { none() }

    /**
     * Holds if an additional node tagged with `tag` should be created for
     * `n`. Edges targeting such nodes are labeled with `t` and therefore `t`
     * should be unique for a given `(n,tag)` pair.
     *
     * This predicate is only relevant for AST constructs that are not already
     * handled by this library.
     */
    default predicate additionalNode(AstNode n, string tag, NormalSuccessor t) { none() }

    /**
     * Holds if `t1` implies `t2`.
     *
     * For example, in JavaScript, true (truthy) implies not-null, and null implies false (falsy).
     */
    default predicate successorValueImplies(ConditionalSuccessor t1, ConditionalSuccessor t2) {
      none()
    }

    /**
     * An additional context needed to identify the parameters or body parts of a callable.
     *
     * When not used, instantiate with the `Void` type.
     */
    class CallableContext {
      /** Gets a textual representation of this context. */
      string toString();
    }

    /**
     * Gets the `index`th part of the body of `c` in context `ctx`. The indices do not
     * need to be consecutive nor start from a specific index.
     *
     * This overrides the default CFG for a `Callable` with sequential evaluation
     * of the body parts, in case a singleton `callableGetBody(c)` is inadequate
     * to describe the child nodes of `c`.
     */
    default AstNode callableGetBodyPart(Callable c, CallableContext ctx, int index) { none() }

    /**
     * Gets the `index`th parameter of `c` in context `ctx`. The indices do not
     * need to be consecutive nor start from a specific index.
     */
    default Parameter callableGetParameter(Callable c, CallableContext ctx, int index) { none() }

    /** Holds if catch clause `catch` catches all exceptions. */
    default predicate catchAll(CatchClause catch) { not exists(catch.getPattern()) }

    /** Holds if `switch` is exhaustive, so one of its cases must match. */
    default predicate isExhaustive(Switch switch) { none() }

    /**
     * Holds if case `c` matches all possible values, for example, if it is a
     * match-all pattern like `Object o`.
     *
     * A match-all case can still ultimately fail to match if it has a guard.
     *
     * Default cases are handled automatically. The final case in an exhaustive
     * switch should not be handled here but through `isExhaustive`.
     */
    default predicate matchAll(Case c) { none() }

    /**
     * Holds if `pattern` performs a test that may fail. For example, in Rust
     * the pattern `Some(x)` may fail while a tuple pattern cannot by itself
     * fail (but its subpatterns may).
     *
     * `AndPattern`s, `OrPattern`s, and `NotPattern`s never perform a test by themselves.
     */
    default predicate patternPerformsTest(Pattern pattern) { any() }

    /**
     * Holds if `pattern` is exhaustive, meaning it is guaranteed to match.
     *
     * For example, in Rust patterns inside parameters and `for` loops must be
     * exhaustive.
     */
    default predicate patternIsExhaustive(Pattern pattern) { none() }
  }

  /**
   * Partially constructs the control flow graph. The construction is completed
   * by subsequent instatiation of `Make2`.
   */
  module Make1<InputSig1 Input1> {
    private import codeql.util.DenseRank
    private import codeql.util.Option

    final private class PatternFinal = Pattern;

    /**
     * A leaf pattern, that is, a pattern without sub patterns (but possibly
     * with non-pattern children). For example `None` and `Some(42)` in Rust.
     */
    private class LeafPattern extends PatternFinal {
      LeafPattern() { not getChild(this, _) instanceof Pattern }
    }

    /**
     * Holds if `n` is executed in post-order or in-order. This means that an
     * additional node is created to represent `n` in the control flow graph.
     * Otherwise, `n` is represented by the "before" node.
     */
    cached
    private predicate postOrInOrder(AstNode n) {
      Input1::cfgCachedStageRef() and
      Input1::postOrInOrder(n)
      or
      n instanceof ReturnStmt
      or
      n instanceof Throw
      or
      n instanceof BreakStmt
      or
      n instanceof ContinueStmt
      or
      n instanceof FallthroughStmt
      or
      n instanceof GotoStmt
      or
      n instanceof Expr and
      exists(getChild(n, _)) and
      not Input1::preOrderExpr(n) and
      (n instanceof Pattern implies n instanceof LeafPattern) and
      not n instanceof LoopStmt and
      not n instanceof LogicalAndExpr and
      not n instanceof LogicalOrExpr and
      not n instanceof NullCoalescingExpr and
      not n instanceof LogicalNotExpr and
      not n instanceof ConditionalExpr and
      not n instanceof Switch and
      not n instanceof Case and
      not n instanceof BlockStmt and
      not n instanceof TryStmt and
      not n instanceof PatternMatchExpr
    }

    /**
     * Holds if `expr` is a short-circuiting expression and `shortcircuitValue`
     * is the value that causes the short-circuit.
     */
    private predicate shortCircuiting(BinaryExpr expr, ConditionalSuccessor shortcircuitValue) {
      (expr instanceof LogicalAndExpr or expr instanceof AssignLogicalAndExpr) and
      shortcircuitValue.(BooleanSuccessor).getValue() = false
      or
      (expr instanceof LogicalOrExpr or expr instanceof AssignLogicalOrExpr) and
      shortcircuitValue.(BooleanSuccessor).getValue() = true
      or
      (expr instanceof NullCoalescingExpr or expr instanceof AssignNullCoalescingExpr) and
      shortcircuitValue.(NullnessSuccessor).getValue() = false
    }

    /**
     * Gets an integer indicating the control flow order of a case within a
     * switch. This is equal to the AST order, except that default cases are
     * always last in control flow order, even if some languages allow them
     * to appear before other cases in the AST.
     */
    private int getCaseControlFlowOrder(Switch s, Case c) {
      exists(int pos | s.getCase(pos) = c |
        // if a default case is not last in the AST, move it last in the CFG order
        if c instanceof DefaultCase and exists(s.getCase(pos + 1))
        then result = strictcount(s.getCase(_))
        else result = pos
      )
    }

    private module CaseDenseRankInput implements DenseRankInputSig1 {
      class C = Switch;

      class Ranked = Case;

      predicate getRank = getCaseControlFlowOrder/2;
    }

    private predicate getRankedCaseCfgOrder = DenseRank1<CaseDenseRankInput>::denseRank/2;

    private int numberOfStmts(Switch s) { result = strictcount(s.getStmt(_)) }

    private predicate caseIndex(Switch s, Case c, int caseIdx, int caseStmtPos) {
      c = s.getCase(caseIdx) and
      c = s.getStmt(caseStmtPos)
    }

    /**
     * Gets the body element of `case` at the specified (zero-based) `index`.
     *
     * This is either unique when the case has a single right-hand side, or it
     * is the sequence of statements between this case and the next case.
     */
    private AstNode getCaseBodyElement(Case case, int index) {
      result = case.getBody() and index = 0
      or
      not exists(case.getBody()) and
      exists(Switch s, int caseIdx, int caseStmtPos, int nextCaseStmtPos |
        caseIndex(pragma[only_bind_into](s), case, caseIdx, caseStmtPos) and
        (
          caseIndex(pragma[only_bind_into](s), _, caseIdx + 1, nextCaseStmtPos)
          or
          not exists(s.getCase(caseIdx + 1)) and
          nextCaseStmtPos = numberOfStmts(s)
        ) and
        index = [0 .. nextCaseStmtPos - caseStmtPos - 2] and
        result = pragma[only_bind_into](s).getStmt(caseStmtPos + 1 + index)
      )
    }

    private AstNode getFirstCaseBodyElement(Case case) {
      result = getCaseBodyElement(case, 0)
      or
      not exists(getCaseBodyElement(case, 0)) and
      exists(Switch s, int i |
        fallsThrough(case) and
        // fall-through follows AST order, not case control flow order:
        s.getCase(i) = case and
        result = getFirstCaseBodyElement(s.getCase(i + 1))
      )
    }

    private AstNode getNextCaseBodyElement(AstNode bodyElement) {
      exists(Case case, int i | getCaseBodyElement(case, i) = bodyElement |
        result = getCaseBodyElement(case, i + 1)
        or
        not exists(getCaseBodyElement(case, i + 1)) and
        exists(Switch s, int j |
          fallsThrough(case) and
          // fall-through follows AST order, not case control flow order:
          s.getCase(j) = case and
          result = getFirstCaseBodyElement(s.getCase(j + 1))
        )
      )
    }

    /**
     * Holds if the value of `child` is propagated to `parent`. For example,
     * the right-hand side of short-circuiting expressions.
     */
    private predicate propagatesValue(AstNode child, AstNode parent) {
      Input1::propagatesValue(child, parent)
      or
      // Short-circuiting post-order expressions, i.e. short-circuiting
      // compound assignments, e.g. C#'s `??=`, cannot propagate the value of
      // the right-hand side to the parent, as the assignment must take place
      // in-between, so propagating the value would imply splitting.
      shortCircuiting(parent, _) and
      not postOrInOrder(parent) and
      parent.(BinaryExpr).getRightOperand() = child
      or
      parent = any(ConditionalExpr ce | child = [ce.getThen(), ce.getElse()])
      or
      parent.(BlockStmt).getLastStmt() = child
      or
      parent.(ExprStmt).getExpr() = child
      or
      getCaseBodyElement(parent.(Switch).getCase(_), _) = child and
      not exists(getNextCaseBodyElement(child))
    }

    /**
     * Holds if `n` is in a conditional context of kind `kind`. For example,
     * the left-hand side of a short-circuiting `&&` expression is in a
     * boolean conditional context.
     */
    private predicate inConditionalContext(AstNode n, ConditionKind kind) {
      Input1::inConditionalContext(n, kind)
      or
      exists(AstNode parent |
        propagatesValue(n, parent) and
        inConditionalContext(parent, kind)
      )
      or
      exists(LogicalNotExpr notexpr |
        n = notexpr.getOperand() and
        inConditionalContext(notexpr, kind) and
        kind.isBoolean()
      )
      or
      exists(BinaryExpr binexpr, ConditionalSuccessor shortcircuitValue |
        shortCircuiting(binexpr, shortcircuitValue) and
        n = binexpr.getLeftOperand() and
        kind = shortcircuitValue.getKind()
      )
      or
      kind.isBoolean() and
      (
        any(IfStmt ifstmt).getCondition() = n or
        any(WhileStmt whilestmt).getCondition() = n or
        any(DoStmt dostmt).getCondition() = n or
        any(UntilStmt untilstmt).getCondition() = n or
        any(ForStmt forstmt).getCondition() = n or
        getLoopGuard(_) = n or
        any(ConditionalExpr condexpr).getCondition() = n or
        any(CatchClause catch).getCondition() = n or
        any(Case case).getGuard() = n
      )
      or
      any(ForEachStmt foreachstmt).getCollection() = n and kind.isEmptiness()
      or
      kind.isMatching() and
      (
        n instanceof Pattern
        or
        n instanceof CatchClause
        or
        n = any(CatchClause catch).getPattern()
        or
        n instanceof Case
        or
        n = any(Case case).getPattern(_)
        or
        exists(Parameter p | exists(p.getDefaultValue()) and n = p.getPattern())
        or
        n = any(PatternMatchExpr pme).getPattern()
      )
    }

    /**
     * Holds if `n` is a simple leaf node in the AST that does not appear in a
     * conditional context. For such nodes, there is no need to create separate
     * "before" and "after" control flow nodes, so we merge them.
     */
    cached
    private predicate simpleLeafNode(AstNode n) {
      Input1::cfgCachedStageRef() and
      not exists(getChild(n, _)) and
      not postOrInOrder(n) and
      not additionalNode(n, _, _) and
      not inConditionalContext(n, _)
    }

    private string catchClauseEmptyBodyTag() { result = "[CatchClauseEmptyBody]" }

    private string loopHeaderTag() { result = "[LoopHeader]" }

    private string outerPatternMatchTag() { result = "[OuterPatternMatch]" }

    private predicate patternPerformsTest(Pattern pattern) {
      Input1::patternPerformsTest(pattern) and
      not pattern instanceof AndPattern and
      not pattern instanceof OrPattern and
      not pattern instanceof NotPattern
    }

    /**
     * Holds if an additional node tagged with `tag` should be created for
     * `n`. Edges targeting such nodes are labeled with `t` and therefore `t`
     * should be unique for a given `(n,tag)` pair.
     */
    private predicate additionalNode(AstNode n, string tag, NormalSuccessor t) {
      Input1::additionalNode(n, tag, t)
      or
      exists(CatchClause catch |
        n = catch and
        not exists(catch.getBody()) and
        tag = catchClauseEmptyBodyTag() and
        t instanceof DirectSuccessor
      )
      or
      n instanceof LoopStmt and
      tag = loopHeaderTag() and
      t instanceof DirectSuccessor
      or
      patternPerformsTest(n) and
      not n instanceof LeafPattern and
      tag = outerPatternMatchTag() and
      t.(MatchingSuccessor).getValue() = true
    }

    /**
     * Holds if `n` cannot terminate normally. For these cases there is no
     * need to create an "after" node as that would be unreachable.
     * Furthermore, skipping these nodes improves precision slightly for
     * finally blocks, as the corresponding try blocks are otherwise generally
     * assumed to be able to terminate normally, and hence allows for
     * a normal successor from the finally block.
     */
    private predicate cannotTerminateNormally(AstNode n) {
      n instanceof BreakStmt
      or
      n instanceof ContinueStmt
      or
      n instanceof FallthroughStmt
      or
      n instanceof GotoStmt
      or
      n instanceof ReturnStmt
      or
      n instanceof Throw
      or
      cannotTerminateNormally(n.(BlockStmt).getLastStmt())
      or
      cannotTerminateNormally(n.(ExprStmt).getExpr())
      or
      exists(IfStmt ifstmt |
        ifstmt = n and
        cannotTerminateNormally(ifstmt.getThen()) and
        cannotTerminateNormally(ifstmt.getElse())
      )
      or
      exists(TryStmt trystmt |
        trystmt = n and
        cannotTerminateNormally(trystmt.getBody(_)) and
        forall(CatchClause catch | trystmt.getCatch(_) = catch |
          cannotTerminateNormally(catch.getBody())
        )
      )
    }

    /*
     * - Every AST node has "before" and "after" control flow nodes (except simple leaf nodes).
     * - CFG snippets always start at the "before" node.
     * - In case of normal termination, the final node is an "after" node.
     * - Boolean and other conditional completions are encoded in the "after" nodes.
     * - The number of "after" nodes for a given AST node depends on whether the AST
     *   node is in a conditional context.
     * - Successors are specified as simple steps between control flow nodes for
     *   NormalSuccessors, and as pairs of half-edges for AbruptSuccessors. This
     *   allows all specifications to be local.
     * - Every AST node has a unique control flow node representing it. For
     *   preorder this is the "before" node, and for inorder/postorder this is an
     *   additional node that typically sits just before "after" (but may or may
     *   not step to it, since "after" represents normal termination).
     */

    private predicate callableHasBodyPart(Callable c, AstNode n) {
      n = callableGetBody(c) or n = Input1::callableGetBodyPart(c, _, _)
    }

    private module BodyPartDenseRankInput implements DenseRankInputSig2 {
      class C1 = Callable;

      class C2 = Input1::CallableContext;

      class Ranked = AstNode;

      int getRank(C1 c, C2 ctx, Ranked child) {
        child = Input1::callableGetBodyPart(c, ctx, result)
      }
    }

    private predicate getRankedBodyPart = DenseRank2<BodyPartDenseRankInput>::denseRank/3;

    private class CallableContextOption = Option<Input1::CallableContext>::Option;

    private AstNode getBodyEntry(Callable c, CallableContextOption ctx) {
      result = callableGetBody(c) and
      not exists(getRankedBodyPart(c, _, _)) and
      ctx.isNone()
      or
      result = getRankedBodyPart(c, ctx.asSome(), 1)
    }

    private AstNode getBodyExit(Callable c) {
      result = callableGetBody(c) and
      not exists(getRankedBodyPart(c, _, _))
      or
      exists(Input1::CallableContext ctx, int last |
        result = getRankedBodyPart(c, ctx, last) and
        not exists(getRankedBodyPart(c, ctx, last + 1))
      )
    }

    private module ParameterDenseRankInput implements DenseRankInputSig1 {
      class C = Callable;

      class Ranked = Parameter;

      int getRank(C c, Ranked child) {
        child = callableGetParameter(c, result) and
        not exists(Input1::callableGetParameter(c, _, _))
      }
    }

    private module ParameterCtxDenseRankInput implements DenseRankInputSig2 {
      class C1 = Callable;

      class C2 = Input1::CallableContext;

      class Ranked = AstNode;

      int getRank(C1 c, C2 ctx, Ranked child) {
        child = Input1::callableGetParameter(c, ctx, result)
      }
    }

    private Parameter getRankedParameter(Callable c, CallableContextOption ctx, int rnk) {
      result = DenseRank1<ParameterDenseRankInput>::denseRank(c, rnk) and
      ctx.isNone()
      or
      result = DenseRank2<ParameterCtxDenseRankInput>::denseRank(c, ctx.asSome(), rnk)
    }

    private predicate matchAll(Case c) {
      c instanceof DefaultCase
      or
      Input1::matchAll(c)
      or
      exists(Switch switch, int last |
        Input1::isExhaustive(switch) and
        // Default cases are always considered last in control flow order, so
        // exhaustiveness does not apply to the last case if a default case
        // exists.
        not switch.getCase(_) instanceof DefaultCase and
        switch.getCase(last) = c and
        not exists(switch.getCase(last + 1))
      )
    }

    private predicate patternIsExhaustive(Pattern pattern) {
      Input1::patternIsExhaustive(pattern)
      or
      pattern instanceof BindingPattern
      or
      pattern instanceof LeafPattern and
      not patternPerformsTest(pattern)
    }

    private predicate constantPattern(AstNode pattern, boolean value) {
      patternIsExhaustive(pattern) and
      value = true
      or
      exists(Pattern parent, int i |
        pattern = getChild(parent, i) and
        constantPattern(parent, true) and
        not parent instanceof NotPattern and
        if parent instanceof OrPattern
        then not getChild(parent, any(int j | j > i)) instanceof Pattern
        else any()
      ) and
      value = true
      or
      exists(Case c, int i |
        matchAll(c) and
        c.getPattern(i) = pattern and
        not exists(c.getPattern(i + 1))
      ) and
      value = true
      or
      exists(CatchClause catch |
        Input1::catchAll(catch) and
        catch.getPattern() = pattern
      ) and
      value = true
      or
      constantPattern(pattern.(NotPattern).getNegatedPattern(), value.booleanNot())
    }

    private predicate constantCondition(AstNode n, ConditionalSuccessor t) {
      constantPattern(n, t.(MatchingSuccessor).getValue())
      or
      n.(BooleanLiteral).getValue() = t.(BooleanSuccessor).getValue()
    }

    private predicate hasCfg(AstNode n) {
      exists(getEnclosingCallable(n)) and
      (n instanceof Parameter implies n = n.(Parameter).getPattern())
    }

    cached
    private newtype TNode =
      TBeforeNode(AstNode n) { Input1::cfgCachedStageRef() and hasCfg(n) } or
      TAstNode(AstNode n) { postOrInOrder(n) and hasCfg(n) } or
      TAfterValueNode(AstNode n, ConditionalSuccessor t) {
        inConditionalContext(n, t.getKind()) and
        hasCfg(n) and
        not constantCondition(n, t.getDual())
      } or
      TAfterNode(AstNode n) {
        hasCfg(n) and
        not inConditionalContext(n, _) and
        not cannotTerminateNormally(n) and
        not simpleLeafNode(n)
      } or
      TAdditionalNode(AstNode n, string tag) { additionalNode(n, tag, _) and hasCfg(n) } or
      TEntryNode(Callable c) { callableHasBodyPart(c, _) } or
      TAnnotatedExitNode(Callable c, Boolean normal) { callableHasBodyPart(c, _) } or
      TExitNode(Callable c) { callableHasBodyPart(c, _) }

    private class NodeImpl extends TNode {
      /**
       * Holds if this is the node representing the point in the control flow
       * before the execution of `n`.
       */
      predicate isBefore(AstNode n) { this = TBeforeNode(n) }

      /**
       * Holds if this is a node representing the point in the control flow
       * after the normal termination of `n`. For simple leaf nodes, this is
       * merged with the "before" node and is hence equal to it. For nodes in
       * conditional contexts, this may be one of two possible "after" nodes
       * representing the different possible values of `n`.
       */
      predicate isAfter(AstNode n) {
        this = TAfterNode(n)
        or
        this = TAfterValueNode(n, _)
        or
        this = TBeforeNode(n) and simpleLeafNode(n)
      }

      /**
       * Holds if this is the node representing the normal termination of `n`
       * with the value `t`.
       *
       * Note that `n`, and most importantly `t`, must be bound, and if this
       * predicate is used to identify the starting point of a step, then
       * `inConditionalContext(n, t.getKind())` must hold. On the other hand, if
       * this is used to identify the end point of a step, then there is no
       * such requirement - in that case `t` will be translated to the
       * appropriate `SuccessorType` for `n`.
       */
      bindingset[n, t]
      pragma[inline_late]
      predicate isAfterValue(AstNode n, ConditionalSuccessor t) {
        this = TAfterNode(n) and exists(t)
        or
        this = TBeforeNode(n) and simpleLeafNode(n) and exists(t)
        or
        this = TAfterValueNode(n, t)
        or
        exists(ConditionalSuccessor t0 | this = TAfterValueNode(n, t0) |
          // When this predicate is used to identify the end point of a step,
          // the kinds of `t` and `t0` may not match. For example, in
          // `(x || y) ?? z`, the `||` may short-circuit with a known boolean
          // value `t`, but it occurs in a nullness conditional context, which
          // means that the `t0` has nullness kind. In these cases we check
          // whether there is an implication that allows translation from `t`
          // to `t0`, and if not `t0` is simply unrestricted. If the kinds did
          // match, then no translation is needed and we're covered by the
          // `this = TAfterValueNode(n, t)` case above.
          Input1::successorValueImplies(t, t0)
          or
          not Input1::successorValueImplies(t, _) and
          t.getKind() != t0.getKind()
        )
      }

      /**
       * Holds if this is the node representing the evaluation of `n` to the
       * value `true`.
       *
       * Note that if this predicate is used to identify the starting point of
       * a step, then `inConditionalContext(n, any(ConditionKind k | k.isBoolean()))`
       * must hold.
       * On the other hand, if this is used to identify the end point of a
       * step, then there is no such requirement.
       */
      bindingset[n]
      pragma[inline_late]
      predicate isAfterTrue(AstNode n) {
        this.isAfterValue(n, any(BooleanSuccessor b | b.getValue() = true))
      }

      /**
       * Holds if this is the node representing the evaluation of `n` to the
       * value `false`.
       *
       * Note that if this predicate is used to identify the starting point of
       * a step, then `inConditionalContext(n, any(ConditionKind k | k.isBoolean()))`
       * must hold.
       * On the other hand, if this is used to identify the end point of a
       * step, then there is no such requirement.
       */
      bindingset[n]
      pragma[inline_late]
      predicate isAfterFalse(AstNode n) {
        this.isAfterValue(n, any(BooleanSuccessor b | b.getValue() = false))
      }

      /**
       * Holds if this is the node representing the matching of the pattern
       * `n`.
       *
       * Note that if this predicate is used to identify the starting point of
       * a step, then `inConditionalContext(n, any(ConditionKind k | k.isMatching()))`
       * must hold.
       * On the other hand, if this is used to identify the end point of a
       * step, then there is no such requirement.
       */
      bindingset[n]
      pragma[inline_late]
      predicate isAfterMatch(AstNode n) {
        this.isAfterValue(n, any(MatchingSuccessor m | m.getValue() = true))
      }

      /**
       * Holds if this is the node representing the non-matching of the pattern
       * `n`.
       *
       * Note that if this predicate is used to identify the starting point of
       * a step, then `inConditionalContext(n, any(ConditionKind k | k.isMatching()))`
       * must hold.
       * On the other hand, if this is used to identify the end point of a
       * step, then there is no such requirement.
       */
      bindingset[n]
      pragma[inline_late]
      predicate isAfterNonMatch(AstNode n) {
        this.isAfterValue(n, any(MatchingSuccessor m | m.getValue() = false))
      }

      /**
       * Holds if this is the node representing the given AST node when `n`
       * has an in-order or post-order execution.
       */
      predicate isIn(AstNode n) { this = TAstNode(n) }

      /**
       * Holds if this is an additional control flow node with the given tag
       * for the given AST node.
       */
      predicate isAdditional(AstNode n, string tag) { this = TAdditionalNode(n, tag) }

      /**
       * Holds if this node indicates that the outer pattern of `n` matches,
       * but a nested pattern may still fail.
       */
      predicate isAdditionalOuterPatternMatch(AstNode n) {
        this.isAdditional(n, outerPatternMatchTag())
      }

      /**
       * Holds if this is the unique control flow node that represents the
       * given AST node.
       */
      predicate injects(AstNode n) {
        if postOrInOrder(n) then this = TAstNode(n) else this = TBeforeNode(n)
      }

      /** Gets the statement this control flow node uniquely represents, if any. */
      Stmt asStmt() { this.injects(result) }

      /** Gets the expression this control flow node uniquely represents, if any. */
      Expr asExpr() { this.injects(result) }

      /** Gets the enclosing callable of this control flow node. */
      Callable getEnclosingCallable() { result = getEnclosingCallable(this.getAstNode()) }

      /**
       * Gets the AST node with which this control flow node is associated.
       * Note that several control flow nodes are usually associated with the
       * same AST node, but each control flow node is associated with a unique
       * AST node.
       */
      abstract AstNode getAstNode();

      /**
       * INTERNAL: Do not use.
       *
       * Gets a tag such that the pair `(getAstNode(), getIdTag())` uniquely
       * identifies this node.
       */
      abstract string getIdTag();

      /** Gets a textual representation of this node. */
      abstract string toString();

      /** Gets the source location for this node. */
      Location getLocation() { result = this.getAstNode().getLocation() }
    }

    /**
     * A control flow node without the successor relation. This is used to
     * reference control flow nodes during the construction of the control flow
     * graph.
     */
    final class PreControlFlowNode = NodeImpl;

    private class BeforeNode extends NodeImpl, TBeforeNode {
      private AstNode n;

      BeforeNode() { this = TBeforeNode(n) }

      override AstNode getAstNode() { result = n }

      override string getIdTag() { result = "before" }

      override string toString() {
        if postOrInOrder(n) then result = "Before " + n else result = n.toString()
      }
    }

    private class MidNode extends NodeImpl, TAstNode {
      private AstNode n;

      MidNode() { this = TAstNode(n) }

      override AstNode getAstNode() { result = n }

      override string getIdTag() { result = "ast" }

      override string toString() { result = n.toString() }
    }

    private class AfterValueNode extends NodeImpl, TAfterValueNode {
      private AstNode n;
      private ConditionalSuccessor t;

      AfterValueNode() { this = TAfterValueNode(n, t) }

      override AstNode getAstNode() { result = n }

      override string getIdTag() {
        t.getValue() = true and result = "after-true"
        or
        t.getValue() = false and result = "after-false"
      }

      override string toString() { result = "After " + n + " [" + t + "]" }
    }

    private class AfterNode extends NodeImpl, TAfterNode {
      private AstNode n;

      AfterNode() { this = TAfterNode(n) }

      override AstNode getAstNode() { result = n }

      override string getIdTag() { result = "after" }

      override string toString() { result = "After " + n }
    }

    private class AdditionalNode extends NodeImpl, TAdditionalNode {
      private AstNode n;
      private string tag;

      AdditionalNode() { this = TAdditionalNode(n, tag) }

      override AstNode getAstNode() { result = n }

      NormalSuccessor getSuccessorType() { additionalNode(n, tag, result) }

      override string getIdTag() { result = "add. " + tag }

      override string toString() { result = tag + " " + n }
    }

    /** The `PreControlFlowNode` at the entry point of a callable. */
    final class EntryNodeImpl extends NodeImpl, TEntryNode {
      private Callable c;

      EntryNodeImpl() { this = TEntryNode(c) }

      override Callable getEnclosingCallable() { result = c }

      override AstNode getAstNode() { result = c }

      override string getIdTag() { result = "entry" }

      override string toString() { result = "Entry" }
    }

    /** A control flow node indicating the normal or exceptional termination of a callable. */
    final private class AnnotatedExitNodeImpl extends NodeImpl, TAnnotatedExitNode {
      Callable c;
      boolean normal;

      AnnotatedExitNodeImpl() { this = TAnnotatedExitNode(c, normal) }

      override Callable getEnclosingCallable() { result = c }

      override AstNode getAstNode() { result = c }

      override string getIdTag() {
        normal = true and result = "exit-normal"
        or
        normal = false and result = "exit-exc"
      }

      override string toString() {
        normal = true and result = "Normal Exit"
        or
        normal = false and result = "Exceptional Exit"
      }
    }

    /** A control flow node indicating normal termination of a callable. */
    final class NormalExitNodeImpl extends AnnotatedExitNodeImpl {
      NormalExitNodeImpl() { this = TAnnotatedExitNode(_, true) }
    }

    /** A control flow node indicating exceptional termination of a callable. */
    final class ExceptionalExitNodeImpl extends AnnotatedExitNodeImpl {
      ExceptionalExitNodeImpl() { this = TAnnotatedExitNode(_, false) }
    }

    /** A control flow node indicating the termination of a callable. */
    final private class ExitNodeImpl extends NodeImpl, TExitNode {
      Callable c;

      ExitNodeImpl() { this = TExitNode(c) }

      override Callable getEnclosingCallable() { result = c }

      override AstNode getAstNode() { result = c }

      override string getIdTag() { result = "exit" }

      override string toString() { result = "Exit" }
    }

    private newtype TAbruptCompletion =
      TSimpleAbruptCompletion(AbruptSuccessor t) or
      TLabeledAbruptCompletion(JumpSuccessor t, Input1::Label l) { Input1::hasLabel(_, l) }

    /**
     * A value indicating an abrupt completion of an AST node in the control
     * flow graph. This is mostly equivalent to an AbruptSuccessor, but may
     * also carry a label to, for example, link a goto statement with its target.
     */
    class AbruptCompletion extends TAbruptCompletion {
      /** Gets a textual representation of this abrupt completion. */
      string toString() {
        exists(AbruptSuccessor t | this = TSimpleAbruptCompletion(t) and result = t.toString())
        or
        exists(AbruptSuccessor t, Input1::Label l |
          this = TLabeledAbruptCompletion(t, l) and
          result = t + " " + l
        )
      }

      /** Gets the successor type of this abrupt completion. */
      AbruptSuccessor getSuccessorType() {
        this = TSimpleAbruptCompletion(result) or this = TLabeledAbruptCompletion(result, _)
      }

      /**
       * Gets the successor type of this abrupt completion, if this is an
       * abrupt completion without a label.
       */
      AbruptSuccessor asSimpleAbruptCompletion() { this = TSimpleAbruptCompletion(result) }

      /** Holds if this abrupt completion has label `l`. */
      predicate hasLabel(Input1::Label l) { this = TLabeledAbruptCompletion(_, l) }
    }

    signature module InputSig2 {
      /**
       * Holds if control flow is constructed and reachability starts at the
       * entry of `callable` in this stage.
       * By default, all callable entries are included. Restricting this is useful
       * for auxiliary CFG stages that are only needed for selected callables.
       */
      default predicate includeCallableEntry(Callable callable) { any() }

      /**
       * Holds if `ast` may result in an abrupt completion `c` originating at
       * `n`. The boolean `always` indicates whether the abrupt completion
       * always occurs or whether `n` may also terminate normally.
       *
       * This predicate is only relevant for AST constructs that are not already
       * handled by this library.
       */
      predicate beginAbruptCompletion(
        AstNode ast, PreControlFlowNode n, AbruptCompletion c, boolean always
      );

      /**
       * Holds if an abrupt completion `c` from within `ast` is caught with
       * flow continuing at `n`.
       *
       * This predicate is only relevant for AST constructs that are not already
       * handled by this library.
       */
      predicate endAbruptCompletion(AstNode ast, PreControlFlowNode n, AbruptCompletion c);

      /**
       * Holds if there is a local non-abrupt step from `n1` to `n2`.
       *
       * This predicate is only relevant for AST constructs that are not already
       * handled by this library.
       */
      predicate step(PreControlFlowNode n1, PreControlFlowNode n2);
    }

    /** Completes the construction of the control flow graph. */
    module Make2<InputSig2 Input2> {
      /**
       * Holds if `ast` may result in an abrupt completion `c` originating at
       * `n`. The boolean `always` indicates whether the abrupt completion
       * always occurs or whether `n` may also terminate normally.
       */
      private predicate beginAbruptCompletion(
        AstNode ast, PreControlFlowNode n, AbruptCompletion c, boolean always
      ) {
        Input2::beginAbruptCompletion(ast, n, c, always)
        or
        n.isIn(ast) and
        always = true and
        exists(SuccessorType st |
          ast instanceof ReturnStmt and
          st instanceof ReturnSuccessor
          or
          ast instanceof Throw and
          st instanceof ExceptionSuccessor
          or
          ast instanceof BreakStmt and
          st instanceof BreakSuccessor
          or
          ast instanceof ContinueStmt and
          st instanceof ContinueSuccessor
          or
          ast instanceof FallthroughStmt and
          st instanceof FallthroughSuccessor
          or
          ast instanceof GotoStmt and
          st instanceof GotoSuccessor
        |
          not Input1::hasLabel(ast, _) and
          c = TSimpleAbruptCompletion(st)
          or
          exists(Input1::Label l |
            Input1::hasLabel(ast, l) and
            c = TLabeledAbruptCompletion(st, l)
          )
        )
        or
        exists(TryStmt trystmt, int i, CatchClause catchclause |
          trystmt.getCatch(i) = catchclause and
          not exists(trystmt.getCatch(i + 1)) and
          ast = catchclause and
          n.isAfterNonMatch(catchclause) and
          c.getSuccessorType() instanceof ExceptionSuccessor and
          always = true
        )
      }

      /** Holds if `n` is marked with a `LabeledStmt` with label `l`. */
      private predicate hasEnclosingLabel(AstNode n, Input1::Label l) {
        exists(LabeledStmt labeled | labeled.getStmt+() = n and Input1::hasLabel(labeled, l))
      }

      private predicate callableHasParamDefault(Callable c, Expr defaultValue) {
        exists(Parameter p | p.getDefaultValue() = defaultValue and c = getEnclosingCallable(p))
      }

      /**
       * Holds if an abrupt completion `c` from within `ast` is caught with
       * flow continuing at `n`.
       */
      private predicate endAbruptCompletion(AstNode ast, PreControlFlowNode n, AbruptCompletion c) {
        Input2::endAbruptCompletion(ast, n, c)
        or
        exists(Callable callable |
          not Input2::endAbruptCompletion(ast, _, c) and
          (callableHasBodyPart(callable, ast) or callableHasParamDefault(callable, ast))
        |
          c.getSuccessorType() instanceof ReturnSuccessor and
          n.(NormalExitNodeImpl).getEnclosingCallable() = callable
          or
          c.getSuccessorType() instanceof ExceptionSuccessor and
          n.(ExceptionalExitNodeImpl).getEnclosingCallable() = callable
          or
          c.getSuccessorType() instanceof ExitSuccessor and
          n.(ExceptionalExitNodeImpl).getEnclosingCallable() = callable
        )
        or
        exists(LoopStmt loop, SuccessorType st | ast = pragma[only_bind_into](loop).getBody() |
          (
            st instanceof BreakSuccessor and
            n.isAfter(loop)
            or
            st instanceof ContinueSuccessor and
            n.isAdditional(loop, loopHeaderTag())
          ) and
          (
            c = TSimpleAbruptCompletion(st)
            or
            exists(Input1::Label l | c = TLabeledAbruptCompletion(st, l) |
              Input1::hasLabel(loop, l) or hasEnclosingLabel(loop, l)
            )
          )
        )
        or
        exists(TryStmt trystmt | ast = trystmt.getBody(_) |
          c.getSuccessorType() instanceof ExceptionSuccessor and
          (
            n.isBefore(trystmt.getCatch(0))
            or
            not exists(trystmt.getCatch(_)) and
            n.isBefore(trystmt.getFinally())
          )
          or
          (
            // Exit completions skip the finally block
            c.getSuccessorType() instanceof ReturnSuccessor or
            c.getSuccessorType() instanceof JumpSuccessor
          ) and
          n.isBefore(trystmt.getFinally())
        )
        or
        exists(TryStmt trystmt |
          ast = trystmt.getCatch(_)
          or
          ast = getTryElse(trystmt)
        |
          n.isBefore(trystmt.getFinally()) and
          not c.getSuccessorType() instanceof ExitSuccessor
        )
        or
        exists(Switch switch |
          switchConsumeBreaks() and
          ast = getCaseBodyElement(switch.getCase(_), _) and
          n.isAfter(switch) and
          c.getSuccessorType() instanceof BreakSuccessor
        |
          not c.hasLabel(_)
          or
          exists(Input1::Label l |
            c.hasLabel(l) and
            (Input1::hasLabel(switch, l) or hasEnclosingLabel(switch, l))
          )
        )
        or
        exists(Switch switch, int index, Case nextCase |
          ast = getCaseBodyElement(switch.getCase(index), _) and
          nextCase = switch.getCase(index + 1) and
          c.asSimpleAbruptCompletion() instanceof FallthroughSuccessor
        |
          n.isBefore(getFirstCaseBodyElement(nextCase))
          or
          not exists(getFirstCaseBodyElement(nextCase)) and
          n.isAfter(switch)
        )
        or
        exists(LabeledStmt target, Input1::Label l |
          ast = target.getStmt() and
          Input1::hasLabel(target, l) and
          n.isAfter(target) and
          c.getSuccessorType() instanceof BreakSuccessor and
          c.hasLabel(l)
        )
        or
        exists(AstNode parent, LabeledStmt root, LabeledStmt target, Input1::Label l |
          ast = getChild(parent, _) and
          root = getChild(parent, _) and
          root.getStmt*() = target and
          Input1::hasLabel(pragma[only_bind_into](target), l) and
          n.isBefore(target) and
          c.getSuccessorType() instanceof GotoSuccessor and
          c.hasLabel(l)
        )
      }

      pragma[nomagic]
      private AstNode getParameterPatternOrBodyEntry(Callable c, CallableContextOption ctx, int i) {
        result = getRankedParameter(c, ctx, i).getPattern()
        or
        (
          not exists(getRankedParameter(c, _, _)) and
          i = 1
          or
          exists(getRankedParameter(c, ctx, i - 1)) and
          not exists(getRankedParameter(c, ctx, i))
        ) and
        result = getBodyEntry(c, ctx)
      }

      private PreControlFlowNode getBeforeCatchBody(CatchClause catch) {
        if exists(catch.getBody())
        then result.isBefore(catch.getBody())
        else result.isAdditional(catch, catchClauseEmptyBodyTag())
      }

      private PreControlFlowNode getAfterCatchBody(CatchClause catch) {
        if exists(catch.getBody())
        then result.isAfter(catch.getBody())
        else result.isAdditional(catch, catchClauseEmptyBodyTag())
      }

      /** Holds if there is a local non-abrupt step from `n1` to `n2`. */
      private predicate explicitStep(PreControlFlowNode n1, PreControlFlowNode n2) {
        Input2::step(n1, n2)
        or
        exists(Callable c |
          n1.(EntryNodeImpl).getEnclosingCallable() = c and
          n2.isBefore(getParameterPatternOrBodyEntry(c, _, 1))
          or
          exists(CallableContextOption ctx, Parameter p, int i | p = getRankedParameter(c, ctx, i) |
            exists(MatchingSuccessor t |
              n1.isAfterValue(p.getPattern(), t) and
              if t.isMatch()
              then n2.isBefore(getParameterPatternOrBodyEntry(c, ctx, i + 1))
              else n2.isBefore(p.getDefaultValue())
            )
            or
            n1.isAfter(p.getDefaultValue()) and
            n2.isBefore(getParameterPatternOrBodyEntry(c, ctx, i + 1))
          )
          or
          exists(Input1::CallableContext ctx, int i |
            n1.isAfter(getRankedBodyPart(c, ctx, i)) and
            n2.isBefore(getRankedBodyPart(c, ctx, i + 1))
          )
          or
          n1.isAfter(getBodyExit(c)) and
          n2.(NormalExitNodeImpl).getEnclosingCallable() = c
          or
          n1.(AnnotatedExitNodeImpl).getEnclosingCallable() = c and
          n2.(ExitNodeImpl).getEnclosingCallable() = c
        )
        or
        exists(AstNode child, AstNode parent | propagatesValue(child, parent) |
          exists(ConditionalSuccessor t |
            inConditionalContext(parent, t.getKind()) and
            n1.isAfterValue(child, t) and
            n2.isAfterValue(parent, t)
          )
          or
          not inConditionalContext(parent, _) and
          n1.isAfter(child) and
          n2.isAfter(parent)
        )
        or
        exists(BinaryExpr binexpr, ConditionalSuccessor shortcircuitValue |
          shortCircuiting(binexpr, shortcircuitValue)
        |
          n1.isBefore(binexpr) and
          n2.isBefore(binexpr.getLeftOperand())
          or
          n1.isAfterValue(binexpr.getLeftOperand(), shortcircuitValue.getDual()) and
          n2.isBefore(binexpr.getRightOperand())
          or
          n1.isAfterValue(binexpr.getLeftOperand(), shortcircuitValue) and
          n2.isAfterValue(binexpr, shortcircuitValue)
          or
          // short-circuiting operations with side-effects (e.g. `x &&= y`) are in post-order:
          n1.isAfter(binexpr.getRightOperand()) and
          n2.isIn(binexpr)
          or
          n1.isIn(binexpr) and
          n2.isAfter(binexpr)
        )
        or
        exists(LogicalNotExpr notexpr |
          n1.isBefore(notexpr) and
          n2.isBefore(notexpr.getOperand())
          or
          exists(BooleanSuccessor t |
            n1.isAfterValue(notexpr.getOperand(), t) and
            n2.isAfterValue(notexpr, t.getDual())
          )
        )
        or
        exists(ConditionalExpr condexpr |
          n1.isBefore(condexpr) and
          n2.isBefore(condexpr.getCondition())
          or
          n1.isAfterTrue(condexpr.getCondition()) and
          n2.isBefore(condexpr.getThen())
          or
          n1.isAfterTrue(condexpr.getCondition()) and
          not exists(condexpr.getThen()) and
          n2.isAfter(condexpr)
          or
          n1.isAfterFalse(condexpr.getCondition()) and
          n2.isBefore(condexpr.getElse())
          or
          n1.isAfterFalse(condexpr.getCondition()) and
          not exists(condexpr.getElse()) and
          n2.isAfter(condexpr)
        )
        or
        exists(PatternMatchExpr pme |
          n1.isBefore(pme) and
          n2.isBefore(pme.getExpr())
          or
          n1.isAfter(pme.getExpr()) and
          n2.isBefore(pme.getPattern())
          or
          n1.isAfterNonMatch(pme.getPattern()) and
          n2.isAfterFalse(pme)
          or
          n1.isAfterMatch(pme.getPattern()) and
          n2.isAfterTrue(pme)
        )
        or
        exists(IfStmt ifstmt |
          n1.isBefore(ifstmt) and
          (
            n2.isBefore(getIfInit(ifstmt))
            or
            not exists(getIfInit(ifstmt)) and n2.isBefore(ifstmt.getCondition())
          )
          or
          n1.isAfter(getIfInit(ifstmt)) and
          n2.isBefore(ifstmt.getCondition())
          or
          n1.isAfterTrue(ifstmt.getCondition()) and
          (
            n2.isBefore(ifstmt.getThen())
            or
            not exists(ifstmt.getThen()) and
            n2.isAfter(ifstmt)
          )
          or
          n1.isAfterFalse(ifstmt.getCondition()) and
          (
            n2.isBefore(ifstmt.getElse())
            or
            not exists(ifstmt.getElse()) and
            n2.isAfter(ifstmt)
          )
          or
          n1.isAfter(ifstmt.getThen()) and
          n2.isAfter(ifstmt)
          or
          n1.isAfter(ifstmt.getElse()) and
          n2.isAfter(ifstmt)
        )
        or
        exists(LoopStmt loopstmt | loopstmt instanceof WhileStmt or loopstmt instanceof UntilStmt |
          n1.isBefore(loopstmt) and
          n2.isAdditional(loopstmt, loopHeaderTag())
        )
        or
        exists(DoStmt dostmt |
          n1.isBefore(dostmt) and
          n2.isBefore(dostmt.getBody())
        )
        or
        exists(LoopStmt loopstmt, AstNode cond, boolean while |
          loopstmt.(WhileStmt).getCondition() = cond and while = true
          or
          loopstmt.(DoStmt).getCondition() = cond and while = true
          or
          loopstmt.(UntilStmt).getCondition() = cond and while = false
        |
          n1.isAdditional(loopstmt, loopHeaderTag()) and
          n2.isBefore(cond)
          or
          n1.isAfterValue(cond, any(BooleanSuccessor b | b.getValue() = while)) and
          n2.isBefore(loopstmt.getBody())
          or
          n1.isAfterValue(cond, any(BooleanSuccessor b | b.getValue() = while.booleanNot())) and
          (
            n2.isBefore(getLoopElse(loopstmt))
            or
            not exists(getLoopElse(loopstmt)) and n2.isAfter(loopstmt)
          )
        )
        or
        exists(LoopStmt loopstmt |
          n1.isAfter(loopstmt.getBody()) and
          n2.isAdditional(loopstmt, loopHeaderTag())
          or
          n1.isAfter(getLoopElse(loopstmt)) and
          n2.isAfter(loopstmt)
          or
          // a do-loop without a condition behaves like an infinite loop
          loopstmt = any(DoStmt do | not exists(do.getCondition())) and
          n1.isAdditional(loopstmt, loopHeaderTag()) and
          n2.isBefore(loopstmt.getBody())
        )
        or
        exists(ForEachStmt foreachstmt |
          n1.isBefore(foreachstmt) and
          n2.isBefore(foreachstmt.getCollection())
          or
          n1.isAfterValue(foreachstmt.getCollection(),
            any(EmptinessSuccessor t | t.getValue() = true)) and
          (
            n2.isBefore(getLoopElse(foreachstmt))
            or
            not exists(getLoopElse(foreachstmt)) and n2.isAfter(foreachstmt)
          )
          or
          n1.isAfterValue(foreachstmt.getCollection(),
            any(EmptinessSuccessor t | t.getValue() = false)) and
          n2.isBefore(foreachstmt.getVariable())
          or
          n1.isAfter(foreachstmt.getVariable()) and
          (
            n2.isBefore(getLoopGuard(foreachstmt))
            or
            not exists(getLoopGuard(foreachstmt)) and
            n2.isBefore(foreachstmt.getBody())
          )
          or
          n1.isAfterTrue(getLoopGuard(foreachstmt)) and
          n2.isBefore(foreachstmt.getBody())
          or
          n1.isAfterFalse(getLoopGuard(foreachstmt)) and
          n2.isAdditional(foreachstmt, loopHeaderTag())
          or
          n1.isAfter(foreachstmt.getBody()) and
          n2.isAdditional(foreachstmt, loopHeaderTag())
          or
          n1.isAdditional(foreachstmt, loopHeaderTag()) and
          (
            n2.isBefore(getLoopElse(foreachstmt))
            or
            not exists(getLoopElse(foreachstmt)) and n2.isAfter(foreachstmt)
          )
          or
          n1.isAdditional(foreachstmt, loopHeaderTag()) and
          n2.isBefore(foreachstmt.getVariable())
        )
        or
        exists(ForStmt forstmt, PreControlFlowNode condentry |
          // Any part of the control flow that aims for the condition needs to hit either the condition...
          condentry.isBefore(forstmt.getCondition())
          or
          // ...or the body if the for doesn't include a condition.
          not exists(forstmt.getCondition()) and condentry.isBefore(forstmt.getBody())
        |
          n1.isBefore(forstmt) and
          (
            n2.isBefore(forstmt.getInit(0))
            or
            not exists(forstmt.getInit(_)) and n2 = condentry
          )
          or
          exists(int i | n1.isAfter(forstmt.getInit(i)) |
            n2.isBefore(forstmt.getInit(i + 1))
            or
            not exists(forstmt.getInit(i + 1)) and n2 = condentry
          )
          or
          n1.isAfterTrue(forstmt.getCondition()) and
          n2.isBefore(forstmt.getBody())
          or
          n1.isAfterFalse(forstmt.getCondition()) and
          n2.isAfter(forstmt)
          or
          n1.isAfter(forstmt.getBody()) and
          n2.isAdditional(forstmt, loopHeaderTag())
          or
          n1.isAdditional(forstmt, loopHeaderTag()) and
          (
            n2.isBefore(forstmt.getUpdate(0))
            or
            not exists(forstmt.getUpdate(_)) and n2 = condentry
          )
          or
          exists(int i | n1.isAfter(forstmt.getUpdate(i)) |
            n2.isBefore(forstmt.getUpdate(i + 1))
            or
            not exists(forstmt.getUpdate(i + 1)) and n2 = condentry
          )
        )
        or
        exists(TryStmt trystmt |
          n1.isBefore(trystmt) and
          n2.isBefore(trystmt.getBody(0))
          or
          exists(int i |
            n1.isAfter(trystmt.getBody(i)) and
            n2.isBefore(trystmt.getBody(i + 1))
          )
          or
          exists(PreControlFlowNode beforeElse, PreControlFlowNode beforeFinally |
            (
              beforeElse.isBefore(getTryElse(trystmt))
              or
              not exists(getTryElse(trystmt)) and beforeElse = beforeFinally
            ) and
            (
              beforeFinally.isBefore(trystmt.getFinally())
              or
              not exists(trystmt.getFinally()) and beforeFinally.isAfter(trystmt)
            )
          |
            not exists(trystmt.getBody(_)) and
            n1.isBefore(trystmt) and
            n2 = beforeElse
            or
            exists(int i |
              n1.isAfter(trystmt.getBody(i)) and
              not exists(trystmt.getBody(i + 1)) and
              n2 = beforeElse
            )
            or
            n1.isAfter(getTryElse(trystmt)) and
            n2 = beforeFinally
            or
            n1 = getAfterCatchBody(trystmt.getCatch(_)) and
            n2 = beforeFinally
          )
          or
          n1.isAfter(trystmt.getFinally()) and
          n2.isAfter(trystmt)
          or
          exists(int i |
            n1.isAfterNonMatch(trystmt.getCatch(i)) and
            n2.isBefore(trystmt.getCatch(i + 1))
          )
        )
        or
        exists(CatchClause catchclause |
          exists(
            PreControlFlowNode beforePattern, PreControlFlowNode beforeVar,
            PreControlFlowNode beforeCond
          |
            (
              beforePattern.isBefore(catchclause.getPattern())
              or
              not exists(catchclause.getPattern()) and beforePattern = beforeVar
            ) and
            (
              beforeVar.isBefore(catchclause.getVariable())
              or
              not exists(catchclause.getVariable()) and beforeVar = beforeCond
            ) and
            (
              beforeCond.isBefore(catchclause.getCondition())
              or
              not exists(catchclause.getCondition()) and
              beforeCond = getBeforeCatchBody(catchclause)
            )
          |
            n1.isBefore(catchclause) and
            n2 = beforePattern
            or
            exists(MatchingSuccessor t |
              n1.isAfterValue(catchclause.getPattern(), t) and
              if t.isMatch() then n2 = beforeVar else n2.isAfterValue(catchclause, t)
            )
            or
            n1.isAfterMatch(catchclause) and
            n2 = beforeVar
            or
            n1.isAfter(catchclause.getVariable()) and
            n2 = beforeCond
          )
          or
          n1.isAfterTrue(catchclause.getCondition()) and
          n2 = getBeforeCatchBody(catchclause)
          or
          n1.isAfterFalse(catchclause.getCondition()) and
          n2.isAfterNonMatch(catchclause)
        )
        or
        exists(Switch switch, PreControlFlowNode firstCase |
          firstCase.isBefore(getRankedCaseCfgOrder(switch, 1))
          or
          not exists(getRankedCaseCfgOrder(switch, _)) and
          not simpleLeafNode(switch) and
          firstCase.isAfter(switch)
        |
          n1.isBefore(switch) and
          (
            n2.isBefore(getSwitchInit(switch))
            or
            not exists(getSwitchInit(switch)) and
            (
              n2.isBefore(switch.getExpr())
              or
              not exists(switch.getExpr()) and
              n2 = firstCase
            )
          )
          or
          n1.isAfter(getSwitchInit(switch)) and
          (
            n2.isBefore(switch.getExpr())
            or
            not exists(switch.getExpr()) and
            n2 = firstCase
          )
          or
          n1.isAfter(switch.getExpr()) and
          n2 = firstCase
          or
          exists(int i |
            n1.isAfterNonMatch(getRankedCaseCfgOrder(switch, i))
            or
            n1.isAfterFalse(getRankedCaseCfgOrder(switch, i).getGuard())
          |
            n2.isBefore(getRankedCaseCfgOrder(switch, i + 1))
            or
            not exists(getRankedCaseCfgOrder(switch, i + 1)) and
            n2.isAfter(switch)
          )
        )
        or
        exists(Case case |
          n1.isBefore(case) and
          (
            if exists(case.getPattern(_))
            then n2.isBefore(case.getPattern(0))
            else n2.isAfterMatch(case)
          )
          or
          exists(int i, MatchingSuccessor ms | n1.isAfterValue(case.getPattern(i), ms) |
            ms.getValue() = false and
            n2.isBefore(case.getPattern(i + 1))
            or
            (ms.getValue() = true or not exists(case.getPattern(i + 1))) and
            n2.isAfterValue(case, ms)
          )
          or
          exists(PreControlFlowNode beforeGuard, PreControlFlowNode beforeBody |
            (
              beforeGuard.isBefore(case.getGuard())
              or
              not exists(case.getGuard()) and beforeGuard = beforeBody
            ) and
            (
              beforeBody.isBefore(getFirstCaseBodyElement(case))
              or
              not exists(getFirstCaseBodyElement(case)) and
              beforeBody.isAfter(any(Switch s | s.getCase(_) = case))
            )
          |
            n1.isAfterMatch(case) and
            n2 = beforeGuard
            or
            n1.isAfterTrue(case.getGuard()) and
            n2 = beforeBody
          )
        )
        or
        exists(AstNode caseBodyElement |
          n1.isAfter(caseBodyElement) and
          n2.isBefore(getNextCaseBodyElement(caseBodyElement))
        )
        or
        exists(NotPattern pattern |
          n1.isBefore(pattern) and
          n2.isBefore(pattern.getNegatedPattern())
          or
          n1.isAfterMatch(pattern.getNegatedPattern()) and
          n2.isAfterNonMatch(pattern)
          or
          n1.isAfterNonMatch(pattern.getNegatedPattern()) and
          n2.isAfterMatch(pattern)
        )
      }

      /**
       * Holds if `ast` does not have explicitly defined control flow steps
       * and therefore should use default left-to-right evaluation.
       */
      private predicate defaultCfg(AstNode ast) {
        hasCfg(ast) and
        Input2::includeCallableEntry(getEnclosingCallable(ast)) and
        not explicitStep(any(PreControlFlowNode n | n.isBefore(ast)), _)
      }

      private module ChildDenseRankInput implements DenseRankInputSig1 {
        class C = AstNode;

        class Ranked = AstNode;

        int getRank(C parent, Ranked child) {
          defaultCfg(parent) and
          child = getChild(parent, result)
        }
      }

      private predicate getRankedChild = DenseRank1<ChildDenseRankInput>::denseRank/2;

      private PreControlFlowNode getFirstPatternChild(Pattern pattern) {
        result.isBefore(getRankedChild(pattern, 1))
        or
        not exists(getRankedChild(pattern, _)) and
        result.isAfterMatch(pattern)
      }

      private predicate conjunctivePatternStep(PreControlFlowNode n1, PreControlFlowNode n2) {
        exists(Pattern pattern |
          defaultCfg(pattern) and
          not pattern instanceof OrPattern and
          not pattern instanceof LeafPattern
        |
          n1.isBefore(pattern) and
          (
            // outer pattern matches
            n2.isAdditionalOuterPatternMatch(pattern)
            or
            // outer pattern fails
            patternPerformsTest(pattern) and
            n2.isAfterNonMatch(pattern)
            or
            // outer pattern does not perform a test, proceed directly to first child
            not patternPerformsTest(pattern) and
            n2 = getFirstPatternChild(pattern)
          )
          or
          // outer pattern matched, proceed to first child
          n1.isAdditionalOuterPatternMatch(pattern) and
          n2 = getFirstPatternChild(pattern)
          or
          exists(int i, AstNode child | child = getRankedChild(pattern, i) |
            n1.isAfterMatch(child) and
            (
              n2.isBefore(getRankedChild(pattern, i + 1))
              or
              not exists(getRankedChild(pattern, i + 1)) and
              n2.isAfterMatch(pattern)
            )
            or
            // child pattern fails, which means whole pattern fails
            inConditionalContext(child, any(ConditionKind k | k.isMatching())) and
            n1.isAfterNonMatch(child) and
            n2.isAfterNonMatch(pattern)
          )
        )
      }

      private predicate disjunctivePatternStep(PreControlFlowNode n1, PreControlFlowNode n2) {
        exists(OrPattern pattern | defaultCfg(pattern) |
          n1.isBefore(pattern) and
          n2.isBefore(getRankedChild(pattern, 1))
          or
          exists(int i, AstNode child | child = getRankedChild(pattern, i) |
            // child pattern succeeds, which means whole pattern succeeds
            inConditionalContext(child, any(ConditionKind k | k.isMatching())) and
            n1.isAfterMatch(child) and
            n2.isAfterMatch(pattern)
            or
            n1.isAfterNonMatch(child) and
            (
              n2.isBefore(getRankedChild(pattern, i + 1))
              or
              not exists(getRankedChild(pattern, i + 1)) and
              n2.isAfterNonMatch(pattern)
            )
          )
        )
      }

      /**
       * Holds if `n1` to `n2` is a default left-to-right evaluation step for
       * an `AstNode` that does not otherwise have explicitly defined control
       * flow.
       */
      private predicate defaultStep(PreControlFlowNode n1, PreControlFlowNode n2) {
        exists(AstNode ast |
          defaultCfg(ast) and
          (ast instanceof Pattern implies ast instanceof LeafPattern)
        |
          n1.isBefore(ast) and
          n2.isBefore(getRankedChild(ast, 1))
          or
          exists(int i |
            n1.isAfter(getRankedChild(ast, i)) and
            n2.isBefore(getRankedChild(ast, i + 1))
          )
          or
          (
            n1.isBefore(ast) and not exists(getRankedChild(ast, _)) and not simpleLeafNode(ast)
            or
            exists(int i, AstNode last |
              last = getRankedChild(ast, i) and
              not exists(getRankedChild(ast, i + 1)) and
              n1.isAfter(last) and
              not propagatesValue(last, ast)
            )
          ) and
          (if postOrInOrder(ast) then n2.isIn(ast) else n2.isAfter(ast))
          or
          n1.isIn(ast) and
          n2.isAfter(ast) and
          not beginAbruptCompletion(ast, n1, _, true)
        )
        or
        conjunctivePatternStep(n1, n2)
        or
        disjunctivePatternStep(n1, n2)
      }

      /** Holds if there is a local non-abrupt step from `n1` to `n2`. */
      private predicate step(PreControlFlowNode n1, PreControlFlowNode n2) {
        Input2::includeCallableEntry(n1.getEnclosingCallable()) and
        (explicitStep(n1, n2) or defaultStep(n1, n2))
      }

      /**
       * Holds if the execution of `ast` may result in an abrupt completion
       * `c` originating at `last`.
       */
      private predicate last(AstNode ast, PreControlFlowNode last, AbruptCompletion c) {
        // Require a predecessor as a coarse approximation of reachability.
        // In particular, this prevents a catch-all catch clause preceding a
        // finally block from adding exception edges out of the finally.
        step(_, last) and beginAbruptCompletion(ast, last, c, _)
        or
        exists(AstNode child |
          getChild(ast, _) = child and
          last(child, last, c) and
          not endAbruptCompletion(child, _, c)
        )
        or
        exists(
          AstNode inner, TryStmt try, Stmt finally, PreControlFlowNode finallyEntry,
          PreControlFlowNode finallyExit
        |
          try.getFinally() = finally and
          ast = finally and
          finallyEntry.isBefore(finally) and
          finallyExit.isAfter(finally) and
          endAbruptCompletion(inner, finallyEntry, c) and
          last(inner, _, c) and
          last = finallyExit
        )
      }

      private predicate preSucc(PreControlFlowNode n1, PreControlFlowNode n2, SuccessorType t) {
        Input2::includeCallableEntry(n1.getEnclosingCallable()) and
        (
          step(n1, n2) and n2 = TAfterValueNode(_, t)
          or
          step(n1, n2) and n2.(AdditionalNode).getSuccessorType() = t
          or
          step(n1, n2) and
          not n2 instanceof AfterValueNode and
          not n2 instanceof AdditionalNode and
          t instanceof DirectSuccessor
          or
          exists(AstNode ast, AbruptCompletion c |
            last(ast, n1, c) and endAbruptCompletion(ast, n2, c) and t = c.getSuccessorType()
          )
        )
      }

      /** Holds if `n` is reachable from an entry node. */
      cached
      private predicate reachable(PreControlFlowNode n) {
        Input1::cfgCachedStageRef() and
        Input2::includeCallableEntry(n.(EntryNodeImpl).getEnclosingCallable())
        or
        exists(PreControlFlowNode mid | reachable(mid) and preSucc(mid, n, _))
      }

      cached
      private predicate succ(ControlFlowNode n1, ControlFlowNode n2, SuccessorType t) {
        Input1::cfgCachedStageRef() and
        preSucc(n1, n2, t)
      }

      /** The cached stage of the control flow graph. */
      cached
      module CfgCachedStage {
        /** Reference to the cached stage of the control flow graph. */
        cached
        predicate ref() { any() }

        /** Reverse references to the predicates that reference `ref()`. */
        cached
        predicate revRef() {
          Input1::cfgCachedStageRevRef() and
          (postOrInOrder(_) implies any()) and
          (simpleLeafNode(_) implies any()) and
          (exists(TBeforeNode(_)) implies any()) and
          (reachable(_) implies any()) and
          (succ(_, _, _) implies any())
        }
      }

      /**
       * INTERNAL: Do not use.
       *
       * Provides a view of the control-flow graph before unreachable nodes are pruned.
       */
      module Unpruned {
        /** A node in the control-flow graph before unreachable nodes are pruned. */
        final class ControlFlowNode extends PreControlFlowNode {
          ControlFlowNode() {
            preSucc(this, _, _)
            or
            preSucc(_, this, _)
          }

          /** Gets an immediate successor of a given type, if any. */
          ControlFlowNode getASuccessor(SuccessorType t) { preSucc(this, result, t) }

          /** Gets an immediate successor, if any. */
          ControlFlowNode getASuccessor() { result = this.getASuccessor(_) }
        }
      }

      import Public

      /** The public API of the control flow graph library. */
      module Public {
        /**
         * A node in the control flow graph. This is restricted to nodes that
         * are reachable from an entry node.
         */
        final class ControlFlowNode extends PreControlFlowNode {
          ControlFlowNode() { reachable(this) }

          /** Gets the basic block containing this control flow node. */
          BasicBlock getBasicBlock() { result.getANode() = this }

          /** Gets an immediate successor of a given type, if any. */
          ControlFlowNode getASuccessor(SuccessorType t) { succ(this, result, t) }

          /** Gets an immediate successor of this node, if this is not an `ExitNode`. */
          ControlFlowNode getASuccessor() { result = this.getASuccessor(_) }

          /** Gets an immediate predecessor of this node, if this is not an `EntryNode`. */
          ControlFlowNode getAPredecessor() { result.getASuccessor() = this }

          /**
           * Gets a normal successor of this node, if any. This includes direct
           * successors and conditional successors.
           */
          ControlFlowNode getANormalSuccessor() {
            result = this.getASuccessor(any(NormalSuccessor t))
          }

          /** Gets an exception successor of this node, if any. */
          ControlFlowNode getAnExceptionSuccessor() {
            result = this.getASuccessor(any(ExceptionSuccessor t))
          }

          /*
           * Note that the following 3 predicates, `isAfterValue`,
           * `isAfterTrue`, and `isAfterFalse`, shadow their counterparts in
           * `PreControlFlowNode`, and that their semantics are slightly
           * different.
           *
           * This is because, in `PreControlFlowNode`, during CFG construction,
           * we need to identify the control flow node that results from the
           * evaluation of an AST node to a certain value, but that control
           * flow node may or may not encode that fact. In contrast, in
           * `ControlFlowNode`, we instead want to know what the node actually
           * encodes.
           */

          /** Holds if this node indicates that `n` evaluates to the value `t`. */
          predicate isAfterValue(AstNode n, ConditionalSuccessor t) { this = TAfterValueNode(n, t) }

          /** Holds if this node indicates that `n` evaluates to the value `true`. */
          predicate isAfterTrue(AstNode n) {
            this = TAfterValueNode(n, any(BooleanSuccessor b | b.getValue() = true))
          }

          /** Holds if this node indicates that `n` evaluates to the value `false`. */
          predicate isAfterFalse(AstNode n) {
            this = TAfterValueNode(n, any(BooleanSuccessor b | b.getValue() = false))
          }

          /**
           * Holds if this node dominates `that` node.
           *
           * That is, all paths reaching `that` node from the callable entry
           * node (`EntryNode`) must go through this node.
           */
          bindingset[this, that]
          pragma[inline_late]
          predicate dominates(ControlFlowNode that) {
            this.strictlyDominates(that)
            or
            this = that
          }

          /**
           * Holds if this node strictly dominates `that` node.
           *
           * That is, all paths reaching `that` node from the callable entry
           * node (`EntryNode`) must go through this node (which must be
           * different from `that` node).
           */
          bindingset[this, that]
          pragma[inline_late]
          predicate strictlyDominates(ControlFlowNode that) {
            this.getBasicBlock().strictlyDominates(that.getBasicBlock())
            or
            exists(BasicBlock bb, int i, int j |
              bb.getNode(i) = this and
              bb.getNode(j) = that and
              i < j
            )
          }

          /**
           * Holds if this node post-dominates `that` node.
           *
           * That is, all paths reaching the normal callable exit node
           * (`NormalExitNode`) from `that` node must go through this node.
           */
          bindingset[this, that]
          pragma[inline_late]
          predicate postDominates(ControlFlowNode that) {
            this.strictlyPostDominates(that)
            or
            this = that
          }

          /**
           * Holds if this node strictly post-dominates `that` node.
           *
           * That is, all paths reaching the normal callable exit node
           * (`NormalExitNode`) from `that` node must go through this node
           * (which must be different from `that` node).
           */
          bindingset[this, that]
          pragma[inline_late]
          predicate strictlyPostDominates(ControlFlowNode that) {
            this.getBasicBlock().strictlyPostDominates(that.getBasicBlock())
            or
            exists(BasicBlock bb, int i, int j |
              bb.getNode(i) = this and
              bb.getNode(j) = that and
              i > j
            )
          }
        }

        /** Provides additional classes for interacting with the control flow graph. */
        module ControlFlow {
          /** The control flow node at the entry point of a callable. */
          final class EntryNode extends ControlFlowNode, EntryNodeImpl { }

          /** A control flow node indicating the normal or exceptional termination of a callable. */
          final class AnnotatedExitNode extends ControlFlowNode, AnnotatedExitNodeImpl { }

          /** A control flow node indicating normal termination of a callable. */
          final class NormalExitNode extends AnnotatedExitNode, NormalExitNodeImpl { }

          /** A control flow node indicating exceptional termination of a callable. */
          final class ExceptionalExitNode extends AnnotatedExitNode, ExceptionalExitNodeImpl { }

          /** A control flow node indicating the termination of a callable. */
          final class ExitNode extends ControlFlowNode, ExitNodeImpl { }

          class EntryBasicBlock = Cfg_::EntryBasicBlock;

          predicate dominatingEdge = Cfg_::dominatingEdge/2;

          import SuccessorType
          import Additional
        }

        private import codeql.controlflow.BasicBlock as BB

        private module BbInput implements BB::InputSig<Location> {
          predicate successorTypeIsCondition(SuccessorType t) { none() }

          class CfgScope = Ast::Callable;

          class Node = ControlFlowNode;

          CfgScope nodeGetCfgScope(Node node) { node.getEnclosingCallable() = result }

          Node nodeGetASuccessor(Node node, SuccessorType t) { result = node.getASuccessor(t) }

          predicate nodeIsDominanceEntry(Node node) { node instanceof ControlFlow::EntryNode }

          predicate nodeIsPostDominanceExit(Node node) {
            node instanceof ControlFlow::NormalExitNode
          }
        }

        private module Cfg_ = BB::Make<Location, BbInput>;

        /** Provides the control flow graph interfaces used by basic-block and inline CFG tests. */
        module Cfg implements BB::CfgSig<Location>, TestCfg::CfgSig<Location> {
          import Cfg_

          class AstNode = Ast::AstNode;

          class Callable = Ast::Callable;
        }

        class BasicBlock = Cfg_::BasicBlock;
      }

      private import test.TestCfg as TestCfg

      private module Additional {
        /*
         * CFG printing
         */

        private import PrintGraph as Pp

        private class ControlFlowNodeAlias = ControlFlowNode;

        private module PrintGraphInput implements Pp::InputSig<Location> {
          class Callable = Ast::Callable;

          class ControlFlowNode = ControlFlowNodeAlias;

          ControlFlowNode getASuccessor(ControlFlowNode n, SuccessorType t) {
            result = n.getASuccessor(t)
          }
        }

        import Pp::PrintGraph<Location, PrintGraphInput>

        /*
         * CFG testing
         */

        private module TestInput implements TestCfg::InputSig<AstNode, Callable> {
          AstNode getParent(AstNode node) { node = getChild(result, _) }

          predicate getEnclosingCallable = Ast::getEnclosingCallable/1;
        }

        module TestCfgInline = TestCfg::Make<Location, Cfg, TestInput>;

        /** Provides a set of consistency queries. */
        module Consistency {
          /** Holds if the consistency query `query` has `results` results. */
          query predicate consistencyOverview(string query, int results) {
            query = "siblingsWithSameIndexInDefaultCfg" and
            results =
              strictcount(AstNode parent, AstNode child1, AstNode child2, int i |
                siblingsWithSameIndexInDefaultCfg(parent, child1, child2, i)
              )
            or
            query = "deadEnd" and results = strictcount(ControlFlowNode node | deadEnd(node))
            or
            query = "nonUniqueEnclosingCallable" and
            results =
              strictcount(AstNode n, int callables | nonUniqueEnclosingCallable(n, callables))
            or
            query = "nonUniqueInConditionalContext" and
            results = strictcount(AstNode n | nonUniqueInConditionalContext(n))
            or
            query = "nonLocalStep" and
            results =
              strictcount(ControlFlowNode n1, SuccessorType t, ControlFlowNode n2 |
                nonLocalStep(n1, t, n2)
              )
            or
            query = "ambiguousAdditionalNode" and
            results = strictcount(AstNode n, string tag | ambiguousAdditionalNode(n, tag))
            or
            query = "invalidAbruptCompletionOrigin" and
            results =
              strictcount(AstNode ast, PreControlFlowNode node |
                invalidAbruptCompletionOrigin(ast, node)
              )
            or
            query = "missingInNodeForPostOrInOrder" and
            results = strictcount(AstNode ast | missingInNodeForPostOrInOrder(ast))
            or
            query = "multipleSuccessors" and
            results =
              strictcount(ControlFlowNode node, SuccessorType t, ControlFlowNode successor |
                multipleSuccessors(node, t, successor)
              )
            or
            query = "multipleConditionalSuccessorKinds" and
            results =
              strictcount(ControlFlowNode node, ConditionalSuccessor t1, ConditionalSuccessor t2,
                ControlFlowNode succ1, ControlFlowNode succ2 |
                multipleConditionalSuccessorKinds(node, t1, t2, succ1, succ2)
              )
            or
            query = "directAndConditionalSuccessors" and
            results =
              strictcount(ControlFlowNode node, ConditionalSuccessor t1, DirectSuccessor t2,
                ControlFlowNode succ1, ControlFlowNode succ2 |
                directAndConditionalSuccessors(node, t1, t2, succ1, succ2)
              )
            or
            query = "selfLoop" and
            results = strictcount(ControlFlowNode node, SuccessorType t | selfLoop(node, t))
            or
            query = "bodyPartNonOverlap" and
            results = strictcount(Callable c | bodyPartNonOverlap(c))
            or
            query = "parameterNonOverlap" and
            results = strictcount(Callable c, Parameter p | parameterNonOverlap(c, p))
            or
            query = "parameterEnclosingCallable" and
            results = strictcount(Parameter p, Callable c | parameterEnclosingCallable(p, c))
            or
            query = "multipleDefaultCases" and
            results =
              strictcount(Switch s, int defaultCases | multipleDefaultCases(s, defaultCases))
            or
            query = "nonLeafBindingPattern" and
            results = strictcount(BindingPattern bp | nonLeafBindingPattern(bp))
          }

          /**
           * Holds if `parent` uses default left-to-right control flow and has
           * two different children `child1` and `child2` at the same index
           * `i`.
           */
          query predicate siblingsWithSameIndexInDefaultCfg(
            AstNode parent, AstNode child1, AstNode child2, int i
          ) {
            defaultCfg(parent) and
            getChild(parent, i) = child1 and
            getChild(parent, i) = child2 and
            child1 != child2
          }

          /**
           * Holds if `node` is lacking a successor.
           *
           * There should be no dead ends except at `ExitNode`s.
           */
          query predicate deadEnd(ControlFlowNode node) {
            not node instanceof ControlFlow::ExitNode and
            not exists(node.getASuccessor(_))
          }

          /** Holds if `n` does not have a unique enclosing callable. */
          query predicate nonUniqueEnclosingCallable(AstNode n, int callables) {
            callables = strictcount(getEnclosingCallable(n)) and callables > 1
          }

          /**
           * Holds if `n` is in a conditional context with multiple condition kinds.
           *
           * For `inConditionalContext(n, kind)`, the `kind` must be unique for a given `n`.
           */
          query predicate nonUniqueInConditionalContext(AstNode n) {
            1 < strictcount(ConditionKind kind | inConditionalContext(n, kind))
          }

          /**
           * Holds if `n1` steps to `n2` with successor type `t` but they belong
           * to different callables.
           *
           * Flow must preserve `getEnclosingCallable`.
           */
          query predicate nonLocalStep(ControlFlowNode n1, SuccessorType t, ControlFlowNode n2) {
            n1.getASuccessor(t) = n2 and
            n1.getEnclosingCallable() != n2.getEnclosingCallable()
          }

          /**
           * Holds if the additional node for a given AST node and tag has
           * multiple successor types.
           *
           * For `additionalNode(AstNode n, string tag, NormalSuccessor t)`,
           * the `t` must be unique for a given `(n, tag)`.
           */
          query predicate ambiguousAdditionalNode(AstNode n, string tag) {
            1 < strictcount(NormalSuccessor t | additionalNode(n, tag, t))
          }

          /**
           * Holds if the language-specific CFG input supplies an abrupt completion for `ast` whose
           * origin `node` does not belong to `ast`.
           */
          query predicate invalidAbruptCompletionOrigin(AstNode ast, PreControlFlowNode node) {
            Input2::beginAbruptCompletion(ast, node, _, _) and
            not node.isIn(ast) and
            not node.isAfter(ast) and
            not node.isAdditional(ast, _)
          }

          /**
           * Holds if the "in" node is unreachable for a post-or-in-order AST node.
           *
           * If the "before" node of a post-or-in-order AST node is reachable,
           * then the "in" node should generally be reachable as well. If not,
           * it may indicate missing control flow edges.
           */
          query predicate missingInNodeForPostOrInOrder(AstNode ast) {
            postOrInOrder(ast) and
            exists(ControlFlowNode before | before.isBefore(ast)) and
            not exists(ControlFlowNode mid | mid.isIn(ast)) and
            // A non-terminating child could prevent reaching the "in" node, and that's fine:
            not exists(AstNode child |
              getChild(ast, _) = child and
              exists(ControlFlowNode beforeChild | beforeChild.isBefore(child)) and
              not exists(ControlFlowNode afterChild | afterChild.isAfter(child))
            )
          }

          private predicate labelledAbruptSuccessor(
            ControlFlowNode n1, ControlFlowNode n2, SuccessorType t, Input1::Label l
          ) {
            exists(AstNode ast, AbruptCompletion c |
              last(ast, n1, c) and
              endAbruptCompletion(ast, n2, c) and
              t = c.getSuccessorType() and
              c.hasLabel(l)
            )
          }

          /**
           * Holds if `node` has multiple successors of the same type `t`.
           *
           * In most cases, multiple successors are distinguished by their
           * successor types, for example the true and false successors of a
           * condition.
           */
          query predicate multipleSuccessors(
            ControlFlowNode node, SuccessorType t, ControlFlowNode successor
          ) {
            exists(int n |
              n = strictcount(node.getASuccessor(t)) and
              n > 1 and
              // allow multiple abrupt successors with different labels (e.g. a finally block with multiple GotoSuccessors)
              n - count(Input1::Label l | labelledAbruptSuccessor(node, _, t, l)) > 1
            ) and
            successor = node.getASuccessor(t) and
            // allow for loop headers in foreach loops (they're checking emptiness on the iterator, not the collection)
            not (
              t instanceof DirectSuccessor and
              node.isAdditional(any(ForEachStmt foreach), loopHeaderTag())
            ) and
            // allow for functions with multiple bodies
            not exists(Callable c |
              successor.getAstNode() = getBodyEntry(c, _) and
              strictcount(getBodyEntry(c, _)) > 1
            ) and
            // allow for abrupt successors that reach a conditional context. Example:
            //
            // ```
            // if (loop {
            //     break a > 10; // reaches both `After loop [false]` and `After loop [true]`
            // })
            // ```
            not exists(AstNode n |
              t instanceof AbruptSuccessor and
              forex(ControlFlowNode succ | succ = node.getASuccessor(t) | succ.isAfterValue(n, _))
            )
          }

          /**
           * Holds if `node` has conditional successors of different kinds.
           *
           * The kind of a conditional successor is determined by the context
           * of the node. For example, a condition in an `if` statement has
           * boolean successors.
           */
          query predicate multipleConditionalSuccessorKinds(
            ControlFlowNode node, ConditionalSuccessor t1, ConditionalSuccessor t2,
            ControlFlowNode succ1, ControlFlowNode succ2
          ) {
            t1.getKind() != t2.getKind() and
            succ1 = node.getASuccessor(t1) and
            succ2 = node.getASuccessor(t2)
          }

          /**
           * Holds if `node` has both a direct and a conditional successor type.
           *
           * If a node is in a conditional context, it should only have
           * conditional successors of the appropriate kind, and not other
           * normal successors.
           */
          query predicate directAndConditionalSuccessors(
            ControlFlowNode node, ConditionalSuccessor t1, DirectSuccessor t2,
            ControlFlowNode succ1, ControlFlowNode succ2
          ) {
            succ1 = node.getASuccessor(t1) and
            succ2 = node.getASuccessor(t2)
          }

          /**
           * Holds if `node` has a self-loop with successor type `t`.
           *
           * Self-loops are not expected in control flow graphs.
           */
          query predicate selfLoop(ControlFlowNode node, SuccessorType t) {
            node.getASuccessor(t) = node
          }

          /**
           * Holds if `c` does not include `callableGetBody` in a non-empty `callableGetBodyPart`.
           */
          query predicate bodyPartNonOverlap(Callable c) {
            exists(callableGetBody(c)) and
            exists(Input1::callableGetBodyPart(c, _, _)) and
            not Input1::callableGetBodyPart(c, _, _) = callableGetBody(c)
          }

          /**
           * Holds if `c` does not include `p` in `callableGetParameter` but does in
           * `Input1::callableGetParameter`.
           */
          query predicate parameterNonOverlap(Callable c, Parameter p) {
            p = Input1::callableGetParameter(c, _, _) and
            not p = callableGetParameter(c, _)
          }

          /**
           * Holds if a parameter `p` of a callable `c` does not have `c` as its
           * enclosing callable.
           */
          query predicate parameterEnclosingCallable(Parameter p, Callable c) {
            p = callableGetParameter(c, _) and
            not c = getEnclosingCallable(p)
          }

          /**
           * Holds if a switch `s` has multiple default cases.
           *
           * A well-formed switch statement should have at most one default case.
           */
          query predicate multipleDefaultCases(Switch s, int defaultCases) {
            defaultCases = strictcount(DefaultCase c | s.getCase(_) = c) and
            defaultCases > 1
          }

          /**
           * Holds if binding pattern is not a leaf node.
           */
          query predicate nonLeafBindingPattern(BindingPattern bp) { exists(getChild(bp, _)) }
        }
      }
    }
  }
}
