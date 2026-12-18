/**
 * Provides classes for reasoning about lexically scoped names and references to these.
 */
overlay[local?]
module;

private import unified
private import unified as U
private import codeql.namebinding.LocalNameBinding
private import codeql.unified.internal.AstPlugin
private import codeql.unified.internal.NameBindingPlugin
private import codeql.unified.internal.StaticNameBinding

private module LocalNameBindingInput implements LocalNameBindingInputSig<Location> {
  predicate cacheRevRef() {
    (bindingContext(_, _, _) implies any())
    or
    (implicitDeclInScope(_, _, _) implies any())
  }

  class AstNode = U::AstNode;

  private class LogicalAndRoot extends LogicalAndExpr {
    LogicalAndRoot() { not this = any(LogicalAndExpr e).getAnOperand() }

    private Expr getDescendant(string path) {
      path = "" and result = this
      or
      exists(LogicalAndExpr mid, string midPath | mid = this.getDescendant(midPath) |
        result = mid.getLeft() and path = midPath + "A"
        or
        result = mid.getRight() and path = midPath + "B"
      )
    }

    Expr getNthLeaf(int n) {
      result =
        rank[n](Expr e, string path |
          e = this.getDescendant(path) and not e instanceof LogicalAndExpr
        |
          e order by path
        )
    }

    Expr getLastLeaf() { result = max(int n | | this.getNthLeaf(n) order by n) }
  }

  private class BlockWithGuardStmts extends Block {
    BlockWithGuardStmts() { this.getStmt(_) instanceof GuardIfStmt }

    AstNode getTranslatedChild(int n) {
      result =
        rank[n](AstNode stmt, AstNode child, int i1, int i2 |
          stmt = this.getStmt(i1) and
          (
            child = stmt.(GuardIfStmt).getCondition().(LogicalAndRoot).getNthLeaf(i2)
            or
            child = stmt.(GuardIfStmt).getCondition() and
            not child instanceof LogicalAndExpr and
            i2 = 0
            or
            child = stmt.(GuardIfStmt).getElse() and
            i2 = -1 // place before condition so its variables are not seen
            or
            // Include the statements themselves. Guard statements must also be included, as
            // `getChild` would otherwise add them with their original index, which may
            // clash with the indices assigned here.
            child = stmt and
            i2 = -2
          )
        |
          child order by i1, i2
        )
    }
  }

  private AstNode getChild1(AstNode n, int index) {
    result = n.(BlockWithGuardStmts).getTranslatedChild(index)
    or
    result = n.(LogicalAndRoot).getNthLeaf(index)
    or
    // Move members under the name node of its class, so the member name is not in scope
    // in the base types and type parameter constraints.
    exists(ClassLikeDeclaration cls |
      n = cls.getNameNode() and
      result = cls.getAMember() and
      index = 0
    )
  }

  AstNode getChild(AstNode n, int index) {
    result = getChild1(n, index)
    or
    not result = getChild1(_, _) and
    not n instanceof LogicalAndExpr and // also ignore intermediate nodes within a 'logical and' tree
    not n instanceof GuardIfStmt and
    index = result.getParentIndex() and
    result = n.getAFieldOrChild()
  }

  abstract class Conditional extends AstNode {
    /** Gets the condition of this conditional. */
    abstract AstNode getCondition();

    /** Gets the then-branch of this conditional. */
    abstract AstNode getThen();

    /** Gets the else-branch of this conditional. */
    abstract AstNode getElse();
  }

  private class IfExprConditional extends Conditional instanceof IfExpr {
    override AstNode getCondition() { result = IfExpr.super.getCondition() }

    override AstNode getThen() { result = IfExpr.super.getThen() }

    override AstNode getElse() { result = IfExpr.super.getElse() }
  }

  private class WhileStmtConditional extends Conditional instanceof WhileStmt {
    override AstNode getCondition() { result = WhileStmt.super.getCondition() }

    override AstNode getThen() { result = WhileStmt.super.getBody() }

    override AstNode getElse() { none() }
  }

  predicate isUnscopedConditional(Conditional cond) { cond.(IfExpr).isConditionalCompilation() }

  abstract class SiblingShadowingDecl extends AstNode {
    abstract AstNode getPattern();

    /**
     * Gets the right-hand side of this declaration.
     *
     * Any local declared in the left-hand side of this declaration is _not_ in scope
     * in the right-hand side.
     */
    abstract AstNode getRhs();

    /**
     * Gets the else-branch of this declaration, if any.
     *
     * Any local declared in the left-hand side of this declaration is _not_ in scope
     * in the else-branch.
     */
    abstract AstNode getElse();
  }

  private class LocalVariableDeclarationSiblingShadowingDecl extends SiblingShadowingDecl instanceof LocalVariableDeclaration
  {
    override Expr getPattern() { result = LocalVariableDeclaration.super.getPattern() }

    override AstNode getRhs() { result = LocalVariableDeclaration.super.getValue() }

    override AstNode getElse() { none() }
  }

  private class PatternGuardExprSiblingShadowingDecl extends SiblingShadowingDecl instanceof PatternGuardExpr
  {
    override Expr getPattern() { result = PatternGuardExpr.super.getPattern() }

    override AstNode getRhs() { result = PatternGuardExpr.super.getValue() }

    override AstNode getElse() { none() }
  }

  /** Holds if `e` cannot be a pattern even if it appears in pattern context. */
  bindingset[e]
  private predicate isNonPattern(Expr e) {
    e = any(TypeTestExpr n).getType()
    or
    e = any(TypeCastExpr n).getType()
    or
    e instanceof MemberAccessExpr
    or
    any(NameBindingPlugin p).isNonPattern(e)
  }

  cached
  additional predicate bindingContext(AstNode pattern, AstNode scope, AstNode declaration) {
    LocalNameBindingOutput::CachedStage::ref() and
    not isNonPattern(pattern) and
    (
      exists(SiblingShadowingDecl decl |
        scope = decl and
        pattern = decl.getPattern() and
        declaration = decl
      )
      or
      exists(VariableDeclaration decl |
        not decl instanceof SiblingShadowingDecl and
        getChild(scope, _) = decl and
        pattern = decl.getPattern() and
        declaration = decl
      )
      or
      exists(FunctionDeclaration func |
        getChild(scope, _) = func and
        pattern = func.getNameNode() and
        declaration = func
      )
      or
      exists(Parameter param, Callable callable |
        callable = param.getDeclaringCallable() and
        (
          // Scope to the body so parameter defaults cannot see the parameter list
          // TODO: Use a plugin for languages where parameter defaults can reference earlier parameters
          scope = callable.getBody()
          or
          // For bodyless functions, choose an arbitrary scope
          not exists(callable.getBody()) and
          scope = param
        ) and
        pattern = param.getPattern() and
        declaration = param
      )
      or
      exists(CatchClause catch |
        scope = catch and // ensure both body and pattern are in scope
        pattern = catch.getPattern() and
        declaration = catch
      )
      or
      exists(SwitchCase case |
        scope = case and // ensure both body and pattern are in scope
        pattern = case.getPattern() and
        declaration = case
      )
      or
      exists(ForEachStmt stmt |
        scope = stmt and // ensure both 'body' and 'guard' are in scope
        pattern = stmt.getPattern() and
        declaration = stmt
      )
      or
      exists(ClassLikeDeclaration cls |
        getChild(scope, _) = cls and
        pattern = cls.getNameNode() and
        not cls.hasModifier("extension") and // TODO: Fix in the AST mapping: type extensions should reference their type, not declare it
        declaration = cls
      )
      or
      exists(TypeAliasDeclaration decl |
        getChild(scope, _) = decl and
        pattern = decl.getNameNode() and
        declaration = decl
      )
      or
      exists(TypeParameter param |
        scope = param.getParent() and
        pattern = param.getNameNode() and
        declaration = param
      )
      or
      exists(AssociatedTypeDeclaration decl |
        getChild(scope, _) = decl and
        pattern = decl.getNameNode() and
        declaration = decl
      )
      or
      exists(AccessorDeclaration decl |
        getChild(scope, _) = decl and
        pattern = decl.getNameNode() and
        declaration = decl
      )
      or
      exists(ConstructorDeclaration decl |
        getChild(scope, _) = decl and
        pattern = decl.getNameNode() and
        declaration = decl
      )
      or
      exists(ImportDeclaration imprt |
        getChild(scope, _) = imprt and
        pattern = imprt.getPattern() and
        declaration = imprt
      )
      or
      exists(NamedPattern p |
        bindingContext(p, scope, declaration) and
        pattern = p.getNameNode()
      )
      or
      bindingContext(pattern.(Expr).getEnclosingExpr(), scope, declaration)
    )
  }

  /**
   * Gets the nearest enclosing `OrPattern` to which variable bindings in `p` should be lifted.
   *
   * To ensure that `case .foo(let x), .bar(let x)` result in a single definition for
   * the variable `x`, the `OrPattern` becomes the `definingNode` for `x`.
   *
   * At the moment no further checks are needed since the Swift compiler enforces that
   * variable names bound in any branch are bound in all branches.
   */
  private OrPattern getEnclosingOrPattern(Expr p) {
    p = result.getPattern(_)
    or
    not p instanceof OrPattern and
    result = getEnclosingOrPattern(p.getEnclosingExpr())
  }

  private OrPattern getEnclosingOrPatternFromIdentifier(Identifier identifier) {
    result = getEnclosingOrPattern(identifier)
  }

  /** Holds if `pattern` introduces a name visible to local lookup in `scope`. */
  additional predicate localBindingContext(AstNode pattern, AstNode scope) {
    exists(AstNode declaration |
      bindingContext(pattern, scope, declaration) and
      // Generic parameters take precedence over same-named type aliases in the class body.
      // Aliases in extensions are resolved through the extended type after local name binding.
      // Keep aliases in bindingContext so qualified lookup can still find them.
      not exists(ClassLikeDeclaration cls, TypeAliasDeclaration alias |
        declaration = alias and
        alias = cls.getAMember()
      |
        exists(cls.getExtensionTarget()) or
        alias.getName() = cls.getATypeParameter().getName()
      )
    )
  }

  predicate declInScope(AstNode definingNode, string name, AstNode scope) {
    exists(AstNode pattern |
      localBindingContext(pattern, scope) and
      pattern.(Identifier).getValue() = name and
      (
        definingNode = getEnclosingOrPatternFromIdentifier(pattern)
        or
        not exists(getEnclosingOrPatternFromIdentifier(pattern)) and
        definingNode = pattern
      )
    )
  }

  cached
  additional predicate implicitDeclInScope(string name, AstNode scope, boolean isLocalVariable) {
    LocalNameBindingOutput::CachedStage::ref() and
    exists(Callable callable |
      isLocalVariable = true and
      name = any(NameBindingPlugin p).getImplicitReceiverParameterName(callable) and
      scope = callable
    )
    or
    isLocalVariable = true and
    name = getImplicitFunctionExprParamName(scope, _)
    or
    exists(ClassLikeDeclaration cls |
      isLocalVariable = false and
      name = any(NameBindingPlugin p).getStaticSelfName(cls) and
      scope = cls
    )
    or
    // A reference to an alias's own name in its RHS cannot refer to the alias itself.
    isLocalVariable = false and name = getImplicitAliasName(scope)
  }

  predicate implicitDeclInScope(string name, AstNode scope) { implicitDeclInScope(name, scope, _) }

  predicate lookupStartsAt(AstNode n, AstNode scope) {
    // A bare identifier can itself be the RHS scope.
    n = scope and n.(PotentialLocalNameAccess).getName() = getImplicitAliasName(scope)
  }

  predicate accessCand(AstNode n, string name) {
    n.(PotentialLocalNameAccess).getName() = name and not n instanceof NameBinding
  }

  predicate uncertainScope(AstNode scope) {
    // Classes can have uncertain members due to unqualified access to inherited members.
    scope instanceof ClassLikeDeclaration
    or
    scope = any(TopLevel t).getBody() // Imported names are in scope here
    or
    // Scopes with a bulk-import have uncertain members
    bindingContext(any(BulkImportingPattern b), scope, _)
  }
}

private string getImplicitAliasName(AstNode rhs) {
  exists(TypeAliasDeclaration alias |
    rhs = alias.getType() and
    result = alias.getName() and
    not alias.getATypeParameter().getName() = result
  )
}

predicate bindingContext = LocalNameBindingInput::bindingContext/3;

module LocalNameBindingOutput = LocalNameBinding<Location, LocalNameBindingInput>;

/** Gets the alias whose RHS implicitly binds `local`. */
TypeAliasDeclaration getRhsAlias(LocalNameBindingOutput::ImplicitLocal local) {
  local.hasNameAndScope(_, result.getType())
}

private LocalNameBindingOutput::Local resolveId(AstNode n) {
  // For local names in binding position, resolve to the scope where they are declared.
  exists(AstNode scope |
    LocalNameBindingInput::localBindingContext(n, scope) and
    result.hasNameAndScope(n.(Identifier).getValue(), scope)
  )
  or
  not bindingContext(n, _, _) and
  result = n.(LocalNameBindingOutput::LocalAccess).getLocal()
}

module Public {
  /**
   * A representative for a lexically scoped entity, such as a local variable, type name, or module name.
   */
  class LocalName instanceof LocalNameBindingOutput::Local {
    /** Gets a textual representation of this local entity. */
    string toString() { result = super.toString() }

    /** Gets the location of this local name's first declaration */
    Location getLocation() { result = super.getLocation() }

    /** Gets the name of this local, as a string. */
    string getName() { result = super.getName() }

    /** Gets an access to this entity, through its lexically scoped name. */
    LocalNameAccess getAnAccess() { result.getLocalName() = this }

    /** Gets a name binding that declares this local name. */
    NameBinding getABinding() { result.getLocalName() = this }
  }

  /** An identifier appearing in a name-binding position, such as the `x` in `let x = 123`. */
  class NameBinding extends Identifier {
    NameBinding() { bindingContext(this, _, _) }

    /** Gets the statement-like node declaring this name, such as a `VariableDeclaration` or `CatchClause`. */
    AstNode getDeclaration() { bindingContext(this, _, result) }

    /** Gets the name being declared. */
    string getName() { result = this.getValue() }

    /** Gets the representative for the local name introduced by this declaration, if any. */
    LocalName getLocalName() { result = resolveId(this) }
  }

  final class LocalVariable = LocalVariableImpl;

  /** A representative for a lexically scoped local variable. */
  abstract private class LocalVariableImpl extends LocalName {
    /** Gets the callable containing the declaration of this local variable. */
    abstract Callable getDeclaringCallable();

    /** Holds if this local variable is captured, that is, it is accessed from another callable than the one declaring it. */
    predicate isCaptured() {
      this.getAnAccess().getEnclosingCallable() != this.getDeclaringCallable()
    }

    /**
     * Holds if this local variable represents an implicit receiver parameter of the given callable.
     */
    abstract predicate isImplicitReceiverParameter(Callable c);

    /** Holds if this local variable represents implicit parameter `n` of `fe`. */
    abstract predicate isImplicitFunctionExprParameter(FunctionExpr fe, int n);
  }

  private class ExplicitLocalVariable extends LocalVariableImpl {
    ExplicitLocalVariable() {
      exists(AstNode decl |
        decl = this.getABinding().getDeclaration() and
        not isInstanceMember(decl) and
        not isStaticMember(decl)
      |
        decl instanceof VariableDeclaration or
        decl instanceof FunctionDeclaration or // treat functions as values
        decl instanceof AccessorDeclaration or
        decl instanceof Parameter or
        decl instanceof ForEachStmt or
        decl instanceof PatternGuardExpr or
        decl instanceof CatchClause or
        decl instanceof SwitchCase
      )
    }

    override Callable getDeclaringCallable() { result = this.getABinding().getEnclosingCallable() }

    override predicate isImplicitReceiverParameter(Callable c) { none() }

    override predicate isImplicitFunctionExprParameter(FunctionExpr fe, int n) { none() }
  }

  private class ImplicitLocalVariable extends LocalVariableImpl instanceof LocalNameBindingOutput::ImplicitLocal
  {
    AstNode scope;
    string name;

    ImplicitLocalVariable() {
      // For implicitly-declared locals we can't expect to find a binding. Check 'implicitDeclInScope' directly.
      super.hasNameAndScope(name, scope) and
      LocalNameBindingInput::implicitDeclInScope(name, scope, true)
    }

    override Callable getDeclaringCallable() {
      result = scope
      or
      not scope instanceof Callable and
      result = scope.getEnclosingCallable()
    }

    override predicate isImplicitReceiverParameter(Callable c) {
      name = any(NameBindingPlugin p).getImplicitReceiverParameterName(scope) and
      scope = c
    }

    override predicate isImplicitFunctionExprParameter(FunctionExpr fe, int n) {
      scope = fe and
      name = getImplicitFunctionExprParamName(fe, n)
    }
  }

  private AccessorDeclaration getAnAccessor(LocalVariable v) {
    v.getABinding() = result.getNameNode() and
    (result instanceof GetterDeclaration or result instanceof SetterDeclaration)
  }

  /** A local variable defined by a getter/setter pair, which does not store a value on its own. */
  final class ComputedLocalVariable extends LocalVariable {
    ComputedLocalVariable() { exists(getAnAccessor(this)) }

    /** Gets the getter or setter for this computed variable. */
    AccessorDeclaration getAnAccessor() { result = getAnAccessor(this) }

    /** Gets the getter for this computed variable. */
    GetterDeclaration getGetterDeclaration() { result = getAnAccessor(this) }

    /** Gets the setter for this computed variable. */
    SetterDeclaration getSetterDeclaration() { result = getAnAccessor(this) }
  }

  /** An access to a locally-declared name. */
  class LocalNameAccess extends PotentialLocalNameAccess {
    LocalNameAccess() { not this instanceof UnqualifiedMemberAccess }
  }

  /** An access to a local variable. */
  class LocalVariableAccess extends LocalNameAccess {
    LocalVariableAccess() { this.getLocalName() instanceof LocalVariable }

    /** Gets the local variable being accessed. Alias for `getLocalName()`. */
    LocalVariable getLocalVariable() { result = this.getLocalName() }
  }
}

final class PotentialLocalNameAccess = PotentialLocalNameAccessImpl;

/**
 * A name node that is possibly a reference to a local name, but could also refer to a member
 * visible through imports or inheritance.
 *
 * For example, the type annotation `C` below is a potential access to `class C`, but could
 * also refer to `B.C` if such a class exists:
 * ```swift
 * class C {}
 * class A : B {
 *   let x : C
 * }
 * ```
 */
abstract private class PotentialLocalNameAccessImpl extends AstNode {
  /** Gets the representative for the local name being accessed. */
  LocalName getLocalName() { result = resolveId(this) }

  /** Gets the name being accessed. */
  abstract string getName();

  /** Holds if this is one of the binding sites for a name, such as the `x` in `let x = 123`. */
  predicate isBindingSite() { this instanceof NameBinding }
}

private class IdentifierPotentialLocalNameAccess extends PotentialLocalNameAccessImpl,
  IdentifierExpr
{
  override string getName() { result = this.getValue() }
}

private class SuperPotentialLocalNameAccess extends PotentialLocalNameAccessImpl, SuperExpr {
  override string getName() { result = any(NameBindingPlugin p).getSuperLocalName(this) }
}

/** Gets the implicitly-declared variable through which the given callable refers to its receiver. */
LocalVariable getImplicitReceiverVariable(Callable callable) {
  exists(string name |
    name = any(NameBindingPlugin p).getImplicitReceiverParameterName(callable) and
    result.(LocalNameBindingOutput::ImplicitLocal).hasNameAndScope(name, callable)
  )
}
