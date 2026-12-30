/**
 * Provides classes and predicates for reasoning about guards and the control
 * flow elements controlled by those guards.
 */
overlay[local?]
module;

private import unified
private import unified as U
private import codeql.controlflow.Guards as SharedGuards
private import codeql.controlflow.SuccessorType
private import codeql.unified.internal.typeinference.TypeInference as T
private import codeql.unified.internal.typeinference.TypeMention as TM
private import codeql.unified.internal.ExprPositions as EP

private module GuardsInput implements SharedGuards::InputSig<Location, ControlFlowNode, BasicBlock> {
  class NormalExitNode = ControlFlow::NormalExitNode;

  class AstNode = U::AstNode;

  class Expr = U::Expr;

  predicate nodeIsAfterValue(ControlFlowNode node, Expr e, ConditionalSuccessor s) {
    node.isAfterValue(e, s)
  }

  private newtype TConstantValue =
    // TODO: More cases. Chars? Enums?
    TStringValue(string value) { any(Expr e).getStringValue() = value }

  class ConstantValue extends TConstantValue {
    string toString() { this = TStringValue(result) }
  }

  abstract class ConstantExpr extends Expr {
    predicate isNull() { none() }

    boolean asBooleanValue() { none() }

    int asIntegerValue() { none() }

    ConstantValue asConstantValue() { none() }
  }

  private class NullConstant extends ConstantExpr instanceof U::BuiltinExpr {
    NullConstant() {
      // TODO: This might be fine as a general purpose condition for
      // identifying null literals, but if so it should moved to a more
      // general location
      this.getValue() = ["null", "nil"]
    }

    override predicate isNull() { any() }
  }

  private class BooleanConstant extends ConstantExpr instanceof U::BooleanLiteral {
    override boolean asBooleanValue() { result.toString() = super.getValue() }
  }

  private class IntegerConstant extends ConstantExpr instanceof U::IntLiteral {
    override int asIntegerValue() { result = super.getIntValue() }
  }

  private class StringConstant extends ConstantExpr {
    StringConstant() { exists(this.getStringValue()) }

    override ConstantValue asConstantValue() { result = TStringValue(this.getStringValue()) }
  }

  class NonNullExpr extends Expr {
    NonNullExpr() {
      // TODO: Placeholder implementation. There are more cases of non-null
      // expressions that should be handled. Also, (parts of) this is likely
      // best handled in language-specific plugins.
      exists(CallExpr call, ConstructorDeclaration constructor, ClassLikeDeclaration cls |
        // Explicit or inherited Swift initializers may be failable, so this just covers the generated case.
        call = this and
        constructor = unique(Callable c | c = T::resolveCallTarget(call)) and
        constructor.hasModifier("generated") and
        cls.getAMember() = constructor and
        cls.hasModifier("class") and
        not exists(cls.getABaseType())
      )
    }
  }

  class Case extends AstNode instanceof U::SwitchCase {
    Expr getSwitchExpr() { exists(U::SwitchExpr s | s.getValue() = result and s.getACase() = this) }

    AstNode getAPattern() { result = super.getPattern() }
  }

  class Pattern extends AstNode {
    Pattern() { none() }

    Pattern getASubPattern() { none() }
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

  class PatternMatchExpr extends Expr {
    PatternMatchExpr() { none() }

    Expr getExpr() { none() }

    AstNode getPattern() { none() }
  }

  predicate nonDeconstructingSubPattern(AstNode pattern, AstNode subPattern) {
    pattern.(U::ConditionalPattern).getPattern() = subPattern or
    pattern.(U::ExprPattern).getExpr() = subPattern or
    pattern.(U::NamedPattern).getSubPattern() = subPattern or
    pattern.(U::OrPattern).getAPattern() = subPattern
  }

  class AndExpr extends BinaryExpr {
    AndExpr() {
      this instanceof BitwiseAndExpr or
      this instanceof LogicalAndExpr or
      this instanceof AssignBitwiseAndExpr or
      this instanceof AssignLogicalAndExpr
    }
  }

  class OrExpr extends BinaryExpr {
    OrExpr() {
      this instanceof BitwiseOrExpr or
      this instanceof LogicalOrExpr or
      this instanceof AssignBitwiseOrExpr or
      this instanceof AssignLogicalOrExpr
    }
  }

  class NotExpr = U::LogicalNotExpr;

  class IdExpr extends Expr {
    IdExpr() {
      this instanceof AssignExpr
      or
      this instanceof TypeCastExpr and
      // TODO: This is Swift-specific and needs to go through a plugin
      not this.(TypeCastExpr).getOperator().getValue() = "as?"
    }

    Expr getEqualChildExpr() {
      result = this.(AssignExpr).getValue()
      or
      result = this.(TypeCastExpr).getExpr()
    }
  }

  predicate equalityTest(Expr eqtest, Expr left, Expr right, boolean polarity) {
    exists(U::EqualityTest eq | eq = eqtest |
      eq.getLeft() = left and eq.getRight() = right and eq.getPolarity() = polarity
    )
  }

  class ConditionalExpr = U::IfExpr;

  class Parameter = U::Parameter;

  import codeql.unified.internal.ParameterPositions

  predicate parameterMatch = dataFlowParameterMatch/2;

  class NonOverridableMethod extends Callable {
    NonOverridableMethod() {
      // TODO: The concept of non-overridability likely belongs in a language plugin
      // TODO: This logic isn't quite right, but just a placeholder for now
      // Swift `dynamic` functions can be replaced at runtime.
      not this.hasModifier("dynamic") and
      (
        this instanceof ConstructorDeclaration or
        this.(FunctionDeclaration).hasModifier("static") or
        this.(FunctionDeclaration).hasModifier("private") or
        this.(FunctionDeclaration).hasModifier("final") or
        this instanceof LocalFunctionDeclaration or
        // Top-level functions are classified as static members, not local functions.
        this.(FunctionDeclaration) instanceof TopLevelStmt
      )
    }

    Parameter getParameter(ParameterPosition ppos) {
      result.getDeclaringCallable() = this and
      ppos = getParameterPosition(result)
    }

    Expr getAReturnExpr() { EP::isReturnedExpr(this, result) }
  }

  class NonOverridableMethodCall extends Expr instanceof CallExpr {
    NonOverridableMethodCall() {
      unique(Callable c | c = T::resolveCallTarget(this)) instanceof NonOverridableMethod
    }

    NonOverridableMethod getMethod() { result = T::resolveCallTarget(this) }

    Expr getArgument(ArgumentPosition apos) {
      exists(Argument arg |
        apos = getResolvedArgumentPosition(this, arg, false) and result = arg.getValue()
      )
    }
  }
}

private module GuardsImpl = SharedGuards::Make<Location, Cfg, GuardsInput>;

private module LogicInput_v1 implements GuardsImpl::LogicInputSig {
  import codeql.unified.internal.dataflow.LocalSsa::SsaPublic

  predicate additionalNullCheck(
    GuardsImpl::PreGuard guard, GuardsImpl::GuardValue val, Expr e, boolean isNull
  ) {
    exists(TypeTestExpr test, T::Type testedType |
      guard = test and
      e = test.getExpr() and
      testedType = test.getType().(TM::TypeMention).getType() and
      // In Swift, `nil is Any` and `nil is T?` can both be true.
      testedType.asClass().hasModifier(["class", "actor", "struct", "enum"]) and
      not testedType.asClass().getName() = "Optional" and
      val.asBooleanValue() = true and
      isNull = false
    )
  }
}

module Guards_v1 = GuardsImpl::Logic<LogicInput_v1>;

import Public

module Public {
  class GuardValue = GuardsImpl::GuardValue;

  class Guard = Guards_v1::Guard;
}
