/** Provides functionality for inferring types. */

/*
 * Known limitations:
 * - Pattern matching, including enum destructuring
 * - Type parameter bounds (`foo<T : Protocol>(x : T)`)
 * - Type parameter constraints (`foo<T>(x : T) where T: Protocol`); are currently not extracted
 * - Associated types on type parameters, e.g. `func foo<T : Protocol>(x : T) -> T.AssociatedType`
 * - `Self` inside protocol extensions
 * - Type parameters inherited in extensions (extractor change?)
 * - Primary associated types
 * - Key paths
 * - Type-based overloading
 * - Indexing expressions
 * - Operations
 */

private import codeql.util.Unit
private import codeql.typeinference.internal.TypeInference
private import codeql.unified.internal.ParameterEx
private import codeql.unified.internal.ExprPositions
private import codeql.unified.internal.NameBinding
private import codeql.unified.internal.mad.LegacyMaD as MaD
private import codeql.unified.internal.NameBindingPlugin as NameBindingPlugin
private import utils.test.InlineExpectationsTest
private import Type
private import Type as T
private import TypeAbstraction
private import TypeAbstraction as TA
private import TypeMention
private import TypeInferencePlugin
private import TypeInferencePlugin as Plugin
private import codeql.unified.internal.CallSignatures as Signatures

class Type = T::Type;

private module Input1 implements InputSig1<Location> {
  private import Type as T

  class Type = T::Type;

  class PseudoType = T::PseudoType;

  class TypeParameter = T::TypeParameter;

  class TypeAbstraction = TA::TypeAbstraction;

  int getTypeParameterId(TypeParameter tp) {
    CachedStage::ref() and
    tp =
      rank[result](TypeParameter tp0, int kind, int id1, int id2 |
        kind = 1 and
        id1 = idOfTypeParameterAstNode(tp0.(TypeParameterType).getTypeParameter()) and
        id2 = 0
        or
        kind = 2 and
        exists(ClassLikeDeclaration c, AssociatedTypeDeclaration a |
          tp0 = TAssociatedTypeParameterType(c, a, _) and
          id1 = idOfTypeParameterAstNode(c) and
          id2 = idOfTypeParameterAstNode(a)
        )
        or
        kind = 3 and
        tp0 = TUnknownTypeTypeParameter(id1) and
        id2 = 0
        or
        kind = 4 and
        exists(Member m |
          m = tp0.(ParentTypeParameterType).getDeclaringItem() and
          id1 = idOfTypeParameterAstNode(m) and
          id2 = 0
        )
      |
        tp0 order by kind, id1, id2
      )
  }
}

private import Input1

private module M1 = Make1<Location, Input1>;

import M1

predicate getTypePathLimit = Input1::getTypePathLimit/0;

predicate getTypeParameterId = Input1::getTypeParameterId/1;

class TypePath = M1::TypePath;

module TypePath = M1::TypePath;

private module Input2 implements InputSig2<TypeMention> {
  TypeMention getATypeParameterConstraint(TypeParameter tp) {
    result = tp.(TypeParameterType).getTypeParameter().getBound()
  }

  predicate conditionSatisfiesConstraint(
    TypeAbstraction abs, TypeMention condition, TypeMention constraint, boolean transitive
  ) {
    transitive = true and
    abs =
      any(ClassLikeDeclaration c |
        condition = getClassLikeDeclarationTypeMention(c) and
        constraint = c.getABaseType().getType()
      )
  }

  predicate typeParameterIsFunctionallyDetermined(TypeParameter tp) {
    tp instanceof AssociatedTypeParameterType
  }

  predicate typeAbstractionHasAmbiguousConstraintAt(
    TypeAbstraction abs, Type constraint, TypePath path
  ) {
    none() // todo
  }
}

private import Input2

private module M2 = Make2<TypeMention, Input2>;

import M2

module Input3 implements InputSig3 {
  private import unified as Unified

  predicate cacheRevRef() {
    (exists(resolveFieldAccess(_)) implies any())
    or
    (exists(resolveAccessorAccess(_)) implies any())
    or
    (exists(resolveCallTarget(_)) implies any())
    or
    (exists(resolveSetterCallTarget(_)) implies any())
  }

  predicate inferTypeForDefaults = M3::inferType/2;

  class UnknownType = T::UnknownType;

  class BoolType = Plugin::BoolType;

  class AstNode = Unified::AstNode;

  AstNode getTypeParameterScope(TypeParameter tp) { result = tp.getScope() }

  class Expr extends Unified::Expr {
    Expr() {
      isInAssignmentContext(this, _) or
      hasResultValue(this) or
      this = Construction::getSyntheticConstructionReceiver(_)
    }
  }

  class Cast extends Expr, TypeCastExpr {
    TypeMention getType() { result = TypeCastExpr.super.getType() }
  }

  class Switch extends Expr, SwitchExpr {
    Expr getExpr() { result = super.getValue() }

    Case getCase(int index) { result = super.getCase(index) }
  }

  class Case extends SwitchCase {
    AstNode getAPattern() { result = super.getPattern() }

    AstNode getBody() { result = super.getBody() }
  }

  class ConditionalExpr extends Expr instanceof IfExpr {
    Expr getCondition() { result = super.getCondition() }

    Expr getThen() { result = super.getThen() }

    Expr getElse() { result = super.getElse() }
  }

  class BinaryExpr extends Expr, Unified::BinaryExpr {
    Expr getLeftOperand() { result = super.getLeft() }

    Expr getRightOperand() { result = super.getRight() }
  }

  class LogicalAndExpr extends BinaryExpr, Unified::LogicalAndExpr { }

  class LogicalOrExpr extends BinaryExpr, Unified::LogicalOrExpr { }

  class Assignment extends BinaryExpr, Unified::Assignment { }

  class AssignExpr extends Assignment, Unified::AssignExpr { }

  private newtype TDeclaration =
    TAstVariableDeclaration(Unified::VariableDeclaration decl) or
    TCallableDeclaration(Unified::Callable c) or
    TParameterExDeclaration(ParameterEx p)

  final class Declaration = DeclarationImpl;

  abstract private class DeclarationImpl extends TDeclaration {
    abstract TypeMention getDeclaringType();

    abstract TypeMention getType();

    abstract Identifier getNameNode();

    abstract string toString();

    abstract Location getLocation();

    pragma[nomagic]
    predicate isMemberOf(NamespaceNode ns, string name) {
      ns.getMember(name).isIdentifier(this.getNameNode())
    }

    Unified::Callable asCallable() { this = TCallableDeclaration(result) }
  }

  class Variable extends LocalNameBindingOutput::Local {
    Expr getAnAccess() {
      result = super.getAnAccess() and
      // for type inference, we want super expressions to have the type of the base class
      not result instanceof SuperExpr
    }
  }

  final class VariableDeclaration = VariableDeclarationImpl;

  abstract private class VariableDeclarationImpl extends DeclarationImpl {
    abstract AstNode getPattern();

    abstract AstNode getInitializer();

    predicate preservesInitializerType() { any() }
  }

  private class AstVariableDeclaration extends VariableDeclarationImpl, TAstVariableDeclaration {
    Unified::VariableDeclaration decl;

    AstVariableDeclaration() { this = TAstVariableDeclaration(decl) }

    Unified::VariableDeclaration getDecl() { result = decl }

    override TypeMention getDeclaringType() { none() }

    override TypeMention getType() { result = decl.getType() }

    override Identifier getNameNode() { result = decl.getPattern() }

    override AstNode getPattern() { result = decl.getPattern() }

    override AstNode getInitializer() { result = decl.getValue() }

    override string toString() { result = decl.toString() }

    override Location getLocation() { result = decl.getLocation() }
  }

  final class Field = FieldImpl;

  abstract private class FieldImpl extends DeclarationImpl {
    abstract AstNode getAstNode();
  }

  private class VariableDeclarationField extends FieldImpl, AstVariableDeclaration {
    ClassLikeDeclaration cls;

    VariableDeclarationField() { decl = cls.getAMember() }

    override AstNode getAstNode() { result = this.getDecl() }

    override TypeMention getDeclaringType() { result = getClassLikeDeclarationTypeMention(cls) }
  }

  private class EnumField_ extends VariableDeclarationField {
    override EnumField decl;

    override TypeMention getType() { result = decl.getEnumClass().getNameNode() }
  }

  private class AccessorField extends FieldImpl, Callable {
    private AccessorDeclaration accessor;

    AccessorField() { accessor = this.getCallable() }

    override TypeMention getType() { result = accessor.getReturnType() }

    override AstNode getAstNode() { result = accessor }
  }

  abstract class FieldAccess extends Expr {
    abstract Expr getReceiver();

    abstract Field getField();
  }

  /**
   * Holds if the member `name` accessed by `mae` should be looked up in `ns`, based on the
   * inferred type of its base.
   *
   * If the base is an instance of a class, `ns` contains the instance members of that class. If
   * the base has a meta type, such as `X.Type`, or is a leading dot, `ns` contains the static
   * members of `X`.
   */
  pragma[nomagic]
  private predicate lookupMemberNamespace(MemberAccessExpr mae, NamespaceNode ns, string name) {
    not exists(getStaticBindingTargetFromRef(mae)) and // if a static member can be resolved, use it
    name = mae.getMemberName() and
    if mae.getBase() instanceof InferredTypeExpr
    then ns.isStaticMemberNamespace(LeadingDot::inferQualifierType(mae, TypePath::nil()).asClass())
    else (
      ns.isInstanceMemberNamespace(inferType(mae.getBase()).asClass())
      or
      ns.isStaticMemberNamespace(inferType(mae.getBase())
            .(MetaType)
            .getInstanceType()
            .getClassLikeDeclaration())
    )
  }

  pragma[nomagic]
  private Declaration lookupMember(MemberAccessExpr mae) {
    exists(NamespaceNode ns, string name |
      lookupMemberNamespace(mae, ns, name) and result.isMemberOf(ns, name)
    )
  }

  private class MemberAccessExprFieldAccess extends FieldAccess, MemberAccessExpr {
    override Expr getReceiver() { result = this.getBase() }

    pragma[nomagic]
    private predicate isTupleProjection(TupleType tuple, string name) {
      tuple = inferType(this.getBase()) and
      name = this.getMemberName()
    }

    override Field getField() {
      // mutual recursion; resolving qualified fields requires resolving types and vice versa
      result = lookupMember(this)
      or
      // also mutual recursion
      exists(TupleType tuple, string name |
        this.isTupleProjection(tuple, name) and
        result.getAstNode() = tuple.getField(name)
      )
      or
      // no mutual recursion; can be resolved directly with static name binding
      result.getNameNode() = getStaticBindingTargetFromRef(this)
    }
  }

  additional Type inferTypeFromVariable(LocalVariable v, TypePath path) {
    result = inferType(v.getABinding(), path)
    or
    result = getStaticReceiverType(v) and
    path.isEmpty()
    or
    exists(Parameter param |
      implicitParameterDecl(param, v) and
      (
        result = param.getType().getTypeAt(path)
        or
        param.getParameterEx().isImplicitFunctionExprParameter(_, _) and
        result = inferType(v.getAnAccess(), path)
      )
    )
  }

  private Type getImplicitReceiverType(UnqualifiedMemberAccess uma, TypePath path) {
    result = inferTypeFromVariable(uma.getImplicitQualifierVariable(), path)
  }

  private class UnqualifiedMemberAccessFieldAccess extends FieldAccess, UnqualifiedMemberAccess {
    override Expr getReceiver() { none() }

    override Field getField() { result.getNameNode() = this.getTarget() }
  }

  private class LocalAccessorFieldAccess extends FieldAccess, LocalNameAccess {
    AccessorDeclaration target;

    LocalAccessorFieldAccess() {
      target = getStaticBindingTargetFromIdentifier(this).getDeclaration()
    }

    override Expr getReceiver() { none() }

    override Field getField() { result.getAstNode() = target }
  }

  Type inferFieldAccessReceiverType(FieldAccess fa, TypePath path) {
    // instance field with explicit receiver
    result = inferType(fa.getReceiver(), path)
    or
    // static field with type qualifier
    result = fa.(MemberAccessExpr).getBase().(TypeMention).getTypeAt(path)
    or
    // field with implicit receiver
    result = getImplicitReceiverType(fa, path)
  }

  Type inferFieldAccessReceiverTypeContextual(Expr receiver, TypePath path) {
    result = M3::inferFieldAccessReceiverTypeContextualDefault(_, receiver, path)
  }

  class Return extends ReturnExpr {
    Expr getExpr() { result = this.getValue() }
  }

  class Parameter extends VariableDeclarationImpl, TParameterExDeclaration {
    ParameterEx p;

    Parameter() { this = TParameterExDeclaration(p) }

    ParameterEx getParameterEx() { result = p }

    override AstNode getPattern() { result = p.asParameter().getPattern() }

    override AstNode getInitializer() { none() }

    override TypeMention getDeclaringType() { none() }

    override TypeMention getType() {
      result = p.getType()
      or
      exists(Callable c, ParameterPosition pos |
        this = c.getParameter(pos) and
        result = c.getDeclaringType()
      |
        pos.isReceiver() and not isStaticCallable(c.getCallable(), _)
        or
        pos.isCallee()
      )
    }

    override Identifier getNameNode() { none() }

    override string toString() { result = p.toString() }

    override Location getLocation() { result = p.getLocation() }
  }

  /**
   * Holds if `c` is a static member of `cls`, such as a `static` or `class` function in Swift,
   * whose implicit receiver is the type itself rather than an instance.
   */
  private predicate isStaticCallable(Unified::Callable c, ClassLikeDeclaration cls) {
    c = cls.getAMember() and
    not NameBindingPlugin::isInstanceMember(c)
  }

  /**
   * Gets the meta type of the implicit receiver `v` of a static member, as `self` refers to the
   * enclosing type itself in a static context.
   */
  private MetaType getStaticReceiverType(LocalVariable v) {
    exists(Unified::Callable c, ClassLikeDeclaration cls |
      v.isImplicitReceiverParameter(c) and
      isStaticCallable(c, cls) and
      result.getClassLikeElement() = cls.getClassLikeElement()
    )
  }

  predicate implicitParameterDecl(Parameter p, Variable v) {
    exists(Unified::Callable c |
      p.getParameterEx().isImplicitReceiverParameter(c) and
      v.(LocalVariable).isImplicitReceiverParameter(c)
    )
    or
    exists(FunctionExpr fe, int i |
      p.getParameterEx().isImplicitFunctionExprParameter(fe, i) and
      v.(LocalVariable).isImplicitFunctionExprParameter(fe, i)
    )
  }

  class Callable extends DeclarationImpl, TCallableDeclaration {
    Unified::Callable c;

    Callable() { this = TCallableDeclaration(c) }

    Unified::Callable getCallable() { result = c }

    override TypeMention getDeclaringType() {
      exists(ClassLikeDeclaration cls |
        c = cls.getAMember() and
        result = getClassLikeDeclarationTypeMention(cls)
      )
    }

    override TypeMention getType() { result = c.getReturnType() }

    override Identifier getNameNode() {
      result = c.(AccessorDeclaration).getNameNode()
      or
      result = c.(FunctionDeclaration).getNameNode()
      or
      result = c.(EnumCaseConstructor).getEnumCaseClass().getNameNode()
      or
      not c instanceof EnumCaseConstructor and
      result = c.(ConstructorDeclaration).getNameNode()
    }

    string getName() {
      result = this.getNameNode().getValue()
      or
      c instanceof DestructorDeclaration and
      result = "<destructor>"
      or
      c instanceof InitializerDeclaration and
      result = "<initializer>"
    }

    TypeParameter getTypeParameter(int i) {
      result = TTypeParameterType(c.(FunctionDeclaration).getTypeParameter(i))
    }

    TypeMention getAdditionalTypeParameterConstraint(TypeParameter tp) {
      // todo: type equalities?
      exists(BoundTypeConstraint constraint |
        constraint = c.(FunctionDeclaration).getATypeConstraint() and
        tp = constraint.getType().(TypeMention).getType() and
        result = constraint.getBound()
      )
    }

    Parameter getParameter(ParameterPosition pos) {
      exists(ParameterEx param |
        result.getParameterEx() = param and
        param.getCallable() = c and
        pos = getParameterPosition(param) and
        // Closure calls pass all type information through the callee argument.
        if c = getFunctionInvoke(_) then pos.isCallee() else not pos.isCallee()
      )
    }

    AstNode getBody() { result = c.getBody() }

    override string toString() { result = c.toString() }

    override Location getLocation() { result = c.getLocation() }
  }

  Callable getEnclosingCallable(AstNode node) { result.asCallable() = node.getEnclosingCallable() }

  /*
   * Type inference resolves call targets itself, so arguments cannot be positioned by
   * their resolved parameters as in data flow. Instead, an argument is identified by its
   * index in the call signature, and matched against a parameter's capture group in the
   * declaration signature.
   */

  private newtype TParameterPosition =
    TReceiverParameterPosition() or
    TCalleeParameterPosition() or
    TSourceParameterPosition(string signature, int group) {
      Signatures::sourceParameter(_, signature, group)
    }

  /** A position of a parameter, as seen by type inference. */
  class ParameterPosition extends TParameterPosition {
    predicate isReceiver() { this = TReceiverParameterPosition() }

    predicate isCallee() { this = TCalleeParameterPosition() }

    /** Holds if this is capture group `group` in declaration signature `signature`. */
    predicate isSourcePosition(string signature, int group) {
      this = TSourceParameterPosition(signature, group)
    }

    string toString() {
      this.isReceiver() and result = "receiver"
      or
      this.isCallee() and result = "callee"
      or
      exists(string signature, int group | this.isSourcePosition(signature, group) |
        result = "group " + group + " of " + signature.replaceAll("\n", "")
      )
    }
  }

  /** Gets the type inference position of `p`. */
  private ParameterPosition getParameterPosition(ParameterEx p) {
    p.isImplicitReceiverParameter(_) and result.isReceiver()
    or
    p.isImplicitCalleeParameter(_) and result.isCallee()
    or
    exists(string signature, int group |
      Signatures::sourceParameter(p, signature, group) and
      result = TSourceParameterPosition(signature, group)
    )
  }

  private newtype TArgumentPosition =
    TReceiverArgumentPosition() or
    TCalleeArgumentPosition() or
    TSourceArgumentPosition(string signature, int index) {
      exists(CallExpr call |
        exists(call.getArgument(index)) and signature = Signatures::callSignature(call)
      )
    }

  /** A position of an argument, as seen by type inference. */
  class ArgumentPosition extends TArgumentPosition {
    predicate isReceiver() { this = TReceiverArgumentPosition() }

    predicate isCallee() { this = TCalleeArgumentPosition() }

    /** Holds if this is raw argument `index` in call signature `signature`. */
    predicate isSourcePosition(string signature, int index) {
      this = TSourceArgumentPosition(signature, index)
    }

    string toString() {
      this.isReceiver() and result = "receiver"
      or
      this.isCallee() and result = "callee"
      or
      exists(string signature, int index | this.isSourcePosition(signature, index) |
        result = "argument " + index + " of " + signature
      )
    }
  }

  bindingset[ppos, apos]
  pragma[inline_late]
  predicate parameterMatch(ParameterPosition ppos, ArgumentPosition apos) {
    ppos.isReceiver() and apos.isReceiver()
    or
    ppos.isCallee() and apos.isCallee()
    or
    exists(string parameters, string arguments, int group, int index |
      ppos.isSourcePosition(parameters, group) and
      apos.isSourcePosition(arguments, index) and
      Signatures::matchesPosition(arguments, index, parameters, group)
    )
  }

  private ArgumentPosition getArgumentPosition(CallExpr call, Unified::Argument arg) {
    exists(int index | arg = call.getArgument(index) |
      result = TSourceArgumentPosition(Signatures::callSignature(call), index)
    )
  }

  class InvocationResolutionContext = Unit;

  private TypeMention getQualifierTypeMention(CallExpr ce) {
    result = ce.getCallee()
    or
    not ce.getCallee() instanceof TypeMention and
    result = ce.getCallee().(MemberAccessExpr).getBase()
  }

  abstract class Argument extends AstNode {
    abstract Expr getValue();
  }

  private class SyntacticArgument extends Argument instanceof Unified::Argument {
    override Expr getValue() { result = Unified::Argument.super.getValue() }
  }

  private class CalleeArgument extends Argument {
    CalleeArgument() { this = any(CallExpr ce).getCallee() }

    override Expr getValue() { result = this }
  }

  private class ReceiverArgument extends Argument {
    ReceiverArgument() { this = any(CalleeArgument ce).(MemberAccessExpr).getBase() }

    override Expr getValue() { result = this }
  }

  private class SyntheticConstructorArgument extends Argument {
    SyntheticConstructorArgument() { this = Construction::getSyntheticConstructionReceiver(_) }

    override Expr getValue() { result = this }
  }

  class Invocation extends Expr, CallExpr {
    Type getTypeQualifier(TypePath path) { result = getQualifierTypeMention(this).getTypeAt(path) }

    Type getTypeArgument(int i, TypePath path) { none() }

    pragma[nomagic]
    Argument getArgument(ArgumentPosition pos) {
      pos.isCallee() and
      result = CallExpr.super.getCallee()
      or
      pos.isReceiver() and
      (
        result = Construction::getSyntheticConstructionReceiver(this)
        or
        not exists(Construction::getSyntheticConstructionReceiver(this)) and
        result = CallExpr.super.getCallee().(MemberAccessExpr).getBase()
      )
      or
      pos = getArgumentPosition(this, result)
    }

    /** Gets the special `invoke` target when the callee evaluates to a function expression. */
    pragma[nomagic]
    private Unified::Callable getInvokeTarget(Type t) {
      t = inferType(this.getCallee()) and
      result = getFunctionInvoke(t)
    }

    Callable getTargetViaStaticNameBinding() {
      // object creation (including enum constructors): `String(42)`, `Optional.Some(42)`
      exists(ClassLikeDeclaration cls, NamespaceNode ns |
        cls = this.getCallee().(TypeMention).getType().(ClassLikeType).getClassLikeDeclaration() and
        ns.isInstanceMemberNamespace(cls) and
        result.isMemberOf(ns, _) and
        result.asCallable() instanceof ConstructorDeclaration
      )
      or
      // call without explicit receiver: `foo(42)`
      exists(NameBinding b |
        b = getStaticBindingTargetFromRef(this.getCallee()) and
        result.getNameNode() = b
      )
    }

    /** Gets a directly named candidate before filtering by signature. */
    Callable getADirectTargetCandidate() {
      result = [lookupMember(this.getCallee()), this.getTargetViaStaticNameBinding()] and
      // handled as a field access
      not result.asCallable() instanceof AccessorDeclaration and
      // only invoked from a setter position; see `resolveSetterCallTarget`
      not result.asCallable() instanceof SetterMethodDeclaration
    }

    Callable getTarget() {
      result = this.getADirectTargetCandidate() and
      Signatures::matchesCall(this, result.asCallable())
      or
      // A function value uses the synthetic invoke target's tuple signature.
      result.asCallable() = this.getInvokeTarget(_)
    }

    Callable getTarget(InvocationResolutionContext c) {
      result = this.getTarget() and
      exists(c)
    }

    /**
     * Gets the setter method invoked when this call appears as an assignment target, or is
     * otherwise updated in place.
     */
    Callable getSetterTarget() {
      result = [lookupMember(this.getCallee()), this.getTargetViaStaticNameBinding()] and
      result.asCallable() instanceof SetterMethodDeclaration and
      Signatures::matchesCall(this, result.asCallable())
    }

    Callable getATargetForTypeQualifierMatching() {
      result = this.getTargetViaStaticNameBinding() and
      Signatures::matchesCall(this, result.asCallable())
    }
  }

  /**
   * Holds if the type of argument `arg` of `ce` should be prefixed with `prefix` when
   * seen as part of the callee argument.
   */
  pragma[nomagic]
  private predicate inferCalleeArgument(CallExpr ce, TypePath prefix, Unified::Argument arg) {
    exists(int i |
      prefix =
        getFunctionExprParameterTypePath(inferType(ce.getCallee()), ce.getNumberOfArguments(), i) and
      arg = ce.getArgument(i)
    )
  }

  Type inferInvocationArgumentType(
    Invocation invocation, InvocationResolutionContext ctx, ArgumentPosition pos, TypePath path
  ) {
    exists(ctx) and
    (
      pos.isReceiver() and
      result = getImplicitReceiverType(invocation.getCallee(), path)
      or
      result = inferType(invocation.getArgument(pos), path)
      or
      // A call to a function expression
      pos.isCallee() and
      exists(TypePath prefix, TypePath suffix, Unified::Argument arg |
        inferCalleeArgument(invocation, prefix, arg) and
        result = inferType(arg, suffix) and
        path = prefix.append(suffix)
      )
    )
  }

  Type inferInvocationArgumentTypeContextual(Argument arg, TypePath path) {
    exists(Invocation invocation, ArgumentPosition pos, TypePath path0 |
      result = M3::inferInvocationArgumentTypeContextualDefault(invocation, _, pos, path0)
    |
      arg = invocation.getArgument(pos) and
      path = path0
      or
      // A call to a function expression
      pos.isCallee() and
      exists(TypePath prefix |
        inferCalleeArgument(invocation, prefix, arg) and
        path0 = prefix.appendInverse(path)
      )
    )
  }

  Type inferInvocationType(Invocation invocation, TypePath path) {
    result = M3::inferInvocationTypeDefault(invocation, _, path)
  }

  class Closure extends Callable {
    private FunctionExpr fe;

    Closure() { fe = this.getCallable() }

    Expr getDefiningExpr() { result = fe }
  }

  class ClosureParameterPseudoType extends T::ClosureParameterPseudoType {
    Parameter getParameter() { result.getParameterEx() = this.getParam() }
  }

  pragma[nomagic]
  Type getClosureType(Closure c) { result = getFunctionExprType(c.getDefiningExpr()) }

  pragma[nomagic]
  TypePath getClosureParameterTypePath(Parameter p) {
    exists(FunctionExpr fe, Type t, int i |
      p.getParameterEx().isFunctionExprParameter(fe, i) and
      t = getFunctionExprType(fe) and
      result = getFunctionExprParameterTypePath(t, fe.getNumberOfParameters(), i)
    )
  }

  pragma[nomagic]
  TypePath getClosureReturnTypePath(Closure c) {
    result = getFunctionExprReturnTypePath(getClosureType(c))
  }

  predicate stepLanguageSpecific(AstNode n1, TypePath prefix1, AstNode n2, TypePath prefix2) {
    Plugin::stepLanguageSpecific(n1, prefix1, n2, prefix2)
    or
    n1 = n2.(Block).getLastStmt() and
    prefix1.isEmpty() and
    prefix2.isEmpty()
    or
    hasResultValue(n2) and
    n1 = n2.(ArrayLiteral).getAnElement() and
    prefix1.isEmpty() and
    prefix2 = TypePath::singleton(getArrayElementTypeParameter())
    or
    hasResultValue(n2) and
    n2 =
      any(TupleExpr te |
        exists(int i, int arity, TupleType tt |
          n1 = te.getElement(i) and
          arity = te.getNumberOfElements() and
          tt.getArity() = arity and
          prefix1.isEmpty() and
          prefix2 = TypePath::singleton(tt.getPositionalTypeParameter(i))
        )
      )
  }

  predicate stepLanguageSpecificExtra(AstNode n1, TypePath prefix1, AstNode n2, TypePath prefix2) {
    Construction::step(n1, prefix1, n2, prefix2)
  }

  /**
   * Provides logic for resolving types of constructor invocations.
   *
   * Constructors are treated as instance methods without return types, in order
   * to be able to handle inherited constructors similar to ordinary instance
   * methods:
   *
   * ```swift
   * class A<Ta> {
   *   init(x : Ta) { ... }
   * }
   *
   * class B<Tb> : A<Tb?> { }
   *
   * A.init(0);        // (1) has type `A<Int>`
   * B.init(.some(0)); // (2) has type `B<Int>`
   * B<Int>(.none);    // (3) has type `B<Int>`
   * ```
   *
   * Because the constructor calls are treated as normal instance method calls,
   * we use the type qualifier to represent the receiver, and then allow for
   * contextual type information to flow into the receiver:
   *
   * (1) The receiver has type `A`, `Ta` is inferred to be instantiated to `Int`,
   *     which is propagated directly back into the receiver.
   * (2) The receiver has type `B`, `Ta` is inferred to be instantiated to `Int?`
   *     which in turn means `Tb` is inferred to be instantiated to `Int`, which
   *     is then propagated back into the receiver.
   * (3) The receiver has type `B<Int>`, and no further type inference is needed.
   */
  private module Construction {
    /**
     * Gets the AST node that is used to represent the receiver in a constructor
     * invocation without an actual receiver.
     */
    TypeMention getSyntheticConstructionReceiver(Invocation invocation) {
      invocation.getTargetViaStaticNameBinding().asCallable() instanceof ConstructorDeclaration and
      result = getQualifierTypeMention(invocation)
    }

    private predicate constructionReceiver(
      Invocation i, Callable constructor, Argument receiver, TypePath enumPrefixPath
    ) {
      exists(ConstructorDeclaration cd |
        constructor = i.getTarget() and
        cd = constructor.asCallable() and
        receiver = i.getArgument(any(ArgumentPosition pos | pos.isReceiver()))
      |
        // For enum case constructors, we want the type of the enum, which means the
        // parent type of the enum case class. For example, for `Optional.some(42)`,
        // we want the type `Optional<Int>` instead of `Optional<42>.some`.
        enumPrefixPath =
          TypePath::singleton(TParentTypeParameterType(cd.(EnumCaseConstructor).getEnumCaseClass()))
        or
        not cd instanceof EnumCaseConstructor and
        enumPrefixPath.isEmpty()
      )
    }

    Type inferLeadingDotReceiverType(InferredTypeExpr receiver, TypePath path) {
      exists(Invocation i, Callable constructor, TypePath enumPrefixPath |
        constructionReceiver(i, constructor, receiver, enumPrefixPath)
      |
        // The receiver is the case class; the contextual enum type belongs at its parent path.
        not enumPrefixPath.isEmpty() and
        path.isEmpty() and
        result = constructor.getDeclaringType().getType()
        or
        exists(TypePath qualifierPath |
          result = LeadingDot::inferQualifierType(i.getCallee(), qualifierPath) and
          path = enumPrefixPath.append(qualifierPath)
        )
      )
    }

    /**
     * Since we handle constructors as instance methods without return types,
     * we need to explicitly handle constructors where (parts of) the type of
     * the constructed object must be inferred from the context.
     *
     * Example:
     *
     * ```swift
     * class C<T1, T2> {
     *   init(x : T1) { ... } // `T2` must be inferred from the context
     * }
     * ```
     */
    private module ContextualConstructorReturnTypeInput implements
      M3::ContextualTyping::ContextualReturnTypeInputSig
    {
      predicate callableHasTypeParameterAtReturnType(Callable c, TypePath path, TypeParameter tp) {
        c.asCallable() instanceof ConstructorDeclaration and
        tp = c.getDeclaringType().getTypeAt(path)
      }

      Parameter getACallableParameter(Callable c) {
        result = c.getParameter(_) and
        not result.getParameterEx().isImplicitReceiverParameter(_)
      }
    }

    private module ContextualConstructorReturnType =
      M3::ContextualTyping::ContextualReturnType<ContextualConstructorReturnTypeInput>;

    private predicate needsContextualTyping(Invocation i, TypePath path) {
      exists(
        Callable constructor, Argument receiver, TypePath enumPrefixPath,
        ClassLikeType receiverType, TypePath path0
      |
        constructionReceiver(i, constructor, receiver, enumPrefixPath) and
        receiverType = inferType(receiver) and
        path = path0.stripPrefix(enumPrefixPath)
      |
        ContextualConstructorReturnType::needsContextualTyping(i, path0) and
        receiverType = constructor.getDeclaringType().getType()
        or
        // inherited constructor
        exists(
          ClassLikeType declType, TypeAbstraction abs, TypeMention constraint, TypeParameter tp
        |
          declType = constructor.getDeclaringType().getType() and
          BaseTypes::rootTypesSatisfaction(receiverType, declType, abs, _, constraint) and
          tp =
            getClassLikeDeclarationTypeMention(receiverType.getClassLikeDeclaration())
                .getTypeAt(path0)
        |
          // `A<T> : B<T>`
          exists(TypePath path1 |
            BaseTypes::conditionSatisfiesConstraintTypeAt(abs, _, constraint, path1, tp) and
            ContextualConstructorReturnType::needsContextualTyping(i, path1)
          )
          or
          // `A<T> : B`
          not BaseTypes::conditionSatisfiesConstraintTypeAt(abs, _, constraint, _, tp) and
          not exists(Type t | t = i.getTypeQualifier(path0) and not t instanceof PseudoType)
        )
      )
    }

    /**
     * Propagate type information from the receiver of a construction to the construction
     * itself.
     *
     * Note that this works both for calls with synthetic receivers, `A.init(0)` or `A(0)`,
     * as well as calls receivers, `self.init(0)` or `super.init(0)`.
     */
    predicate step(AstNode n1, TypePath prefix1, AstNode n2, TypePath prefix2) {
      constructionReceiver(n2, _, n1, prefix1) and
      prefix2.isEmpty()
    }

    Type inferType(AstNode n, TypePath path) {
      n =
        any(TypeMention tm |
          tm = getSyntheticConstructionReceiver(_) and
          result = tm.getTypeAt(path)
        )
      or
      needsContextualTyping(n, path) and
      result instanceof UnknownType
      or
      path.isEmpty() and
      n = MaD::getTypeSelector(result.(ClassLikeType).getClassLikeElement()).getAConstructorCall()
    }

    predicate allowContextualInference(TypeMention tm, TypePath path) {
      // For a construction such as `Optional.some(0)`, we need contextual inference
      // to infer the type of the wrapped object
      tm = getSyntheticConstructionReceiver(_) and
      exists(TypePath prefix, Type t, TypeParameter tp |
        t = tm.getTypeAt(prefix) and
        not t instanceof UnknownType and
        tp = t.getATypeParameter() and
        path = TypePath::snoc(prefix, tp) and
        not exists(tm.getTypeAt(path))
      )
    }
  }

  /**
   * Provides type inference for leading-dot accesses, such as `.foo()` in `let x: T = .foo()`,
   * which is short-hand for `T.foo()`.
   *
   * When an access chain starts with `InferredTypeExpr`, the innermost access is seen as a static
   * access on the type `T`, where `T` is the contextual type of the whole chain. The outermost access
   * is then subsequently checked against its expected type `T`, but we don't currently do this final
   * check.
   */
  private module LeadingDot {
    /** Gets an access chain whose innermost base is an inferred type, as in `.foo().bar`. */
    private AccessChain getALeadingDotChain() {
      result.getInnermostBase() instanceof InferredTypeExpr
    }

    Type inferQualifierType(MemberAccessExpr access, TypePath path) {
      exists(AccessChain chain |
        chain = getALeadingDotChain() and
        access = chain.getInnermostAccess() and
        result = inferType(chain.getOutermostAccess(), path) and
        not result instanceof UnknownType
      )
    }

    Type inferLeadingDotType(AstNode n, TypePath path) {
      // The type of the chain must be inferred from the context. We use `UnknownType` rather
      // than `allowContextualInference`, as the contextual type may have to flow in through
      // enclosing nodes, such as arguments and returns.
      n = getALeadingDotChain().getOutermostAccess() and
      path.isEmpty() and
      result instanceof UnknownType
      or
      result = Construction::inferLeadingDotReceiverType(n, path)
    }
  }

  /**
   * Gets the type qualifying the leading-dot access `access`, such as `T` in `let x: T = .foo`.
   */
  additional Type inferLeadingDotQualifierType(MemberAccessExpr access) {
    result = LeadingDot::inferQualifierType(access, TypePath::nil())
  }

  Type inferTypeLanguageSpecific(AstNode n, TypePath path) {
    result = Plugin::inferType(n, path)
    or
    result = LeadingDot::inferLeadingDotType(n, path)
    or
    // `self` in a static context refers to the type itself
    result = getStaticReceiverType(n.(LocalVariableAccess).getLocalVariable()) and
    path.isEmpty()
    or
    n instanceof BooleanLiteral and
    result instanceof BoolType and
    path.isEmpty()
    or
    n instanceof IntLiteral and
    result instanceof IntType and
    path.isEmpty()
    or
    n instanceof FloatLiteral and
    result instanceof FloatType and
    path.isEmpty()
    or
    n instanceof StringLiteral and
    result instanceof StringType and
    path.isEmpty()
    or
    exists(ClassLikeDeclaration c |
      c = n.(SuperExpr).getEnclosingClass().getClassLikeElement().asClassLikeDeclaration() and
      result = c.getBaseType(0).getType().(TypeMention).getTypeAt(path)
    )
    or
    // `Optional.none` has an unknown `Wrapper` type
    exists(EnumField_ f, TypeParameter tp |
      n.(FieldAccess).getField() = f and
      tp = f.getType().getType().getParentType*().getATypeParameter() and
      not tp instanceof ParentTypeParameterType and
      tp = f.getType().getTypeAt(path) and
      // `Optional<String>.none` does not have an unknown `Wrapper` type
      not exists(n.(MemberAccessExpr).getBase().(TypeMention).getTypeAt(path))
    ) and
    result instanceof UnknownType
    or
    hasResultValue(n) and
    n.(ArrayLiteral).getNumberOfElements() = 0 and
    path = TypePath::singleton(getArrayElementTypeParameter()) and
    result instanceof UnknownType
    or
    result = Construction::inferType(n, path)
  }

  pragma[nomagic]
  Type inferTypeCertainLanguageSpecific(AstNode n, TypePath path) { none() }

  predicate allowContextualInference(AstNode n, TypePath path) {
    Construction::allowContextualInference(n, path)
  }
}

private module M3 = Make3<Input3>;

predicate inferType = M3::inferType/1;

predicate inferType = M3::inferType/2;

predicate inferTypeUnique = M3::inferTypeUnique/1;

predicate inferTypeUnique = M3::inferTypeUnique/2;

predicate inferTypeCertain = M3::inferTypeCertain/2;

Type inferVariableType(LocalVariable variable) {
  result = Input3::inferTypeFromVariable(variable, _)
}

/**
 * Gets the type of the given base of `access`.
 *
 * If the base is a reference to a class-like type, as in `Foo.bar`, is a leading dot, as in
 * `.bar`, or is an implicit reference to the enclosing type in a static context, the result is
 * a `MetaType`.
 */
Type inferBaseType(MemberAccess access) {
  exists(Expr base | base = access.(MemberAccessExpr).getBase() |
    // A reference to a type, as in `Foo.bar`. Note that the receiver of a construction, as in
    // `Foo.init()`, has the instance type as its inferred type, but its base type is still the
    // meta type.
    result.(MetaType).getInstanceType() = base.(TypeMention).getType()
    or
    // A leading dot, as in `.bar`, refers to the contextual type
    base instanceof InferredTypeExpr and
    result.(MetaType).getInstanceType() = Input3::inferLeadingDotQualifierType(access)
    or
    not base instanceof TypeMention and
    not base instanceof InferredTypeExpr and
    result = inferType(base)
  )
  or
  access =
    any(UnqualifiedMemberAccess uma |
      uma.isInstanceAccess() and
      result = inferVariableType(uma.getImplicitQualifierVariable())
    )
  or
  access =
    any(UnqualifiedMemberAccess uma |
      not uma.isInstanceAccess() and
      result.(MetaType).getClassLikeElement() = uma.getAccessingClass().getClassLikeElement()
    )
}

module Consistency = M3::Consistency;

module CachedStage = M3::CachedStage;

/**
 * Gets the field that is accessed by the given expression.
 *
 * `access` is either a `MemberAccessExpr` or an `Identifier` (when
 * the field is accessed with an implicit receiver).
 */
cached
VariableDeclaration resolveFieldAccess(Expr access) {
  CachedStage::ref() and
  result = access.(Input3::FieldAccess).getField().getAstNode()
}

/**
 * Gets the accessor that is accessed by the given expression.
 *
 * Note that we do not attempt to distinguish between different kinds of
 * accessors; all accessors belonging to the same declaration will be
 * returned (for example both the getter and setter of a property).
 *
 * `access` is either a `MemberAccessExpr` or an `Identifier` (when
 * the field is accessed with an implicit receiver).
 */
cached
AccessorDeclaration resolveAccessorAccess(Expr access) {
  CachedStage::ref() and
  result = access.(Input3::FieldAccess).getField().getAstNode()
}

/**
 * Gets the static call target of the given call expression.
 *
 * Filters by argument labels and arity, but not inferred argument types.
 */
cached
Callable resolveCallTarget(CallExpr ce) {
  CachedStage::ref() and
  result = ce.(Input3::Invocation).getTarget().asCallable()
}

/** Holds if data flow may resolve `ce` to a function value rather than a directly named target. */
cached
predicate mayInvokeFunctionValue(CallExpr ce) {
  CachedStage::ref() and
  ce instanceof Input3::Invocation and
  not exists(ce.(Input3::Invocation).getADirectTargetCandidate())
}

pragma[nomagic]
private predicate resolveArgumentParameter0(CallExpr ce, Callable target, Argument arg, int slot) {
  target = [resolveCallTarget(ce), resolveSetterCallTarget(ce)] and
  exists(int index |
    arg = ce.getArgument(index) and
    Signatures::argumentParameter(ce, target, index, slot)
  )
}

/** Holds if `arg` may be passed to `parameter` of a resolved `target`. */
cached
predicate resolveArgumentParameter(CallExpr ce, Callable target, Argument arg, ParameterEx parameter) {
  CachedStage::ref() and
  // target = [resolveCallTarget(ce), resolveSetterCallTarget(ce)] and
  exists(int slot |
    resolveArgumentParameter0(ce, target, arg, slot) and
    // arg = ce.getArgument(index) and
    // Signatures::argumentParameter(ce, target, index, slot) and
    Signatures::parameterSlot(target, slot, parameter)
  )
}

/**
 * Gets the setter invoked when the given call expression appears as an assignment target,
 * or is otherwise updated in place.
 *
 * For a call `x.foo(...)` this is the setter method named `foo` of the receiver type,
 * such as the setter of a subscript for a Swift subscript call `x[i]`.
 */
cached
SetterMethodDeclaration resolveSetterCallTarget(CallExpr ce) {
  CachedStage::ref() and
  result = ce.(Input3::Invocation).getSetterTarget().asCallable()
}

private predicate typeTestAstNodeRepr(AstNode n, string repr) {
  repr = [n.toString(), n.(Identifier).getValue(), "." + n.(MemberAccessExpr).getMemberName()]
  or
  exists(string s |
    typeTestAstNodeRepr(n.(CallExpr).getCallee(), s) and
    repr = s + "(...)"
    or
    typeTestAstNodeRepr(n.(GenericTypeExpr).getBase(), s) and
    repr = s + "<...>"
  )
}

module TypeTest implements TestSig {
  private module M = M3::TypeTest<typeTestAstNodeRepr/2>;

  import M

  predicate hasOptionalResult = M::hasOptionalResult/4;
}

/** Provides predicates for debugging the type inference implementation. */
private module Debug {
  AstNode getRelevantNode() {
    exists(string filepath, int startline, int startcolumn, int endline, int endcolumn |
      result.getLocation().hasLocationInfo(filepath, startline, startcolumn, endline, endcolumn) and
      filepath.endsWith("/test.swift") and
      startline = 1
    )
  }

  Type debugInferType(AstNode n, TypePath path) {
    n = getRelevantNode() and
    result = inferType(n, path)
  }

  Callable debugResolveCallTarget(CallExpr ce) {
    ce = getRelevantNode() and
    result = resolveCallTarget(ce)
  }

  predicate debugTypeMention(TypeMention tm, TypePath path, Type type) {
    tm = getRelevantNode() and
    tm.getTypeAt(path) = type
  }

  predicate atLimit = M3::Debug::atLimit/1;

  predicate inferTypeForNodeAtLimit = M3::Debug::inferTypeForNodeAtLimit/2;

  predicate countTypesForNodeAtLimit = M3::Debug::countTypesForNodeAtLimit/2;

  predicate maxTypes = M3::Debug::maxTypes/4;

  predicate maxTypePath = M3::Debug::maxTypePath/4;

  predicate maxTypePaths = M3::Debug::maxTypePaths/4;

  Type debugInferTypeCertain(AstNode n, TypePath path) {
    n = getRelevantNode() and
    result = inferTypeCertain(n, path)
  }

  Type debugInferCertainNonUniqueType(AstNode n, TypePath path) {
    n = getRelevantNode() and
    Consistency::nonUniqueCertainType(n, path) and
    result = inferTypeCertain(n, path)
  }
}
