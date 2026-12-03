/**
 * Provides additional AST-like classes outside the generated tree-sitter classes.
 */
overlay[local?]
module;

private import unified
private import codeql.unified.internal.NameBindingPlugin

module Public {
  /** An assignment, possibly a compound assignment. */
  abstract private class AssignmentImpl extends BinaryExpr {
    /** Gets the target of this assignment. */
    abstract Expr getTarget();

    /** Gets the value assigned by this assignment. */
    abstract Expr getValue();
  }

  final class Assignment = AssignmentImpl;

  /** A plain assignment expression. */
  final class AssignExpr extends BinaryExpr, AssignmentImpl {
    AssignExpr() { this.getOperator().getValue() = "=" }

    override Expr getTarget() { result = this.getLeft() }

    override Expr getValue() { result = this.getRight() }
  }

  /** A compound assignment expression. */
  final class CompoundAssignExpr extends BinaryExpr, AssignmentImpl {
    CompoundAssignExpr() {
      this.getOperator().getValue() =
        [
          "+=", "-=", "*=", "/=", "%=", "<<=", ">>=", "&=", "|=", "^=", "&+=", "&-=", "&*=", "&&=",
          "||=", "??="
        ]
    }

    override Expr getTarget() { result = this.getLeft() }

    override Expr getValue() { result = this.getRight() }
  }

  /** A compound assignment with a bitwise AND operator. */
  class AssignBitwiseAndExpr extends CompoundAssignExpr {
    AssignBitwiseAndExpr() { this.getOperator().getValue() = "&=" }
  }

  /** A compound assignment with a bitwise OR operator. */
  class AssignBitwiseOrExpr extends CompoundAssignExpr {
    AssignBitwiseOrExpr() { this.getOperator().getValue() = "|=" }
  }

  /** A compound assignment with a bitwise XOR operator. */
  class AssignBitwiseXorExpr extends CompoundAssignExpr {
    AssignBitwiseXorExpr() { this.getOperator().getValue() = "^=" }
  }

  /** A compound assignment with a short-circuiting logical AND operator. */
  class AssignLogicalAndExpr extends CompoundAssignExpr {
    AssignLogicalAndExpr() { this.getOperator().getValue() = "&&=" }
  }

  /** A compound assignment with a short-circuiting logical OR operator. */
  class AssignLogicalOrExpr extends CompoundAssignExpr {
    AssignLogicalOrExpr() { this.getOperator().getValue() = "||=" }
  }

  /** A compound assignment with a short-circuiting null-coalescing operator. */
  class AssignNullCoalescingExpr extends CompoundAssignExpr {
    AssignNullCoalescingExpr() { this.getOperator().getValue() = "??=" }
  }

  /** A bitwise AND expression. */
  class BitwiseAndExpr extends BinaryExpr {
    BitwiseAndExpr() { this.getOperator().getValue() = "&" }
  }

  /** A bitwise OR expression. */
  class BitwiseOrExpr extends BinaryExpr {
    BitwiseOrExpr() { this.getOperator().getValue() = "|" }
  }

  /** A short-circuiting logical AND expression. */
  class LogicalAndExpr extends BinaryExpr {
    LogicalAndExpr() { this.getOperator().getValue() = "&&" }
  }

  /** A short-circuiting logical OR expression. */
  class LogicalOrExpr extends BinaryExpr {
    LogicalOrExpr() { this.getOperator().getValue() = "||" }
  }

  /** A short-circuiting null-coalescing expression. */
  class NullCoalescingExpr extends BinaryExpr {
    NullCoalescingExpr() { this.getOperator().getValue() = "??" }
  }

  /** A logical NOT expression. */
  class LogicalNotExpr extends UnaryExpr {
    LogicalNotExpr() { this.getOperator().(PrefixOperator).getValue() = "!" }
  }

  private predicate equalityTest(string op, boolean polarity) {
    op = "==" and polarity = true
    or
    op = "!=" and polarity = false
  }

  /** An equality test expression. This includes both equals and not-equals comparisons. */
  class EqualityTest extends BinaryExpr {
    EqualityTest() { equalityTest(this.getOperator().getValue(), _) }

    /** Gets a boolean indicating whether this is an equals test (true) or a not-equals test (false). */
    boolean getPolarity() { equalityTest(this.getOperator().getValue(), result) }
  }

  /**
   * Declaration of a local or top-level variable.
   */
  class LocalVariableDeclaration extends VariableDeclaration {
    LocalVariableDeclaration() { not isStaticMember(this) and not isInstanceMember(this) }
  }

  /**
   * Declaration of a local or top-level function.
   */
  class LocalFunctionDeclaration extends FunctionDeclaration {
    LocalFunctionDeclaration() { not isStaticMember(this) and not isInstanceMember(this) }
  }

  /**
   * A comment appearing in the source code.
   */
  class Comment extends TriviaToken {
    // At the moment, comments are the only type trivia token we extract
    /**
     * Gets the text inside this comment, not counting the delimiters.
     */
    string getCommentText() {
      result = this.getValue().regexpCapture("//(.*)", 1)
      or
      result = this.getValue().regexpCapture("(?s)/\\*(.*)\\*/", 1)
    }
  }

  /** A `Stmt` at the top-level. */
  final class TopLevelStmt extends Stmt {
    TopLevelStmt() { this = any(TopLevel t).getBody().getAStmt() }
  }

  /** An identifier appearing in the context of a break/continue label, argument/parameter name, or name of a member lookup. */
  final class IdentifierLabel extends Identifier {
    IdentifierLabel() {
      this = any(MemberAccessExpr e).getMemberNameNode() or
      this = any(Argument a).getNameNode() or
      this = any(Parameter p).getExternalNameNode() or
      this = any(LabeledStmt stmt).getLabelNameNode() or
      this = any(BreakExpr expr).getLabelNameNode() or
      this = any(ContinueExpr expr).getLabelNameNode()
    }
  }

  /** An identifier appearing in the context of an expression, pattern, or type annotation. */
  final class IdentifierExpr extends Identifier {
    IdentifierExpr() { not this instanceof IdentifierLabel }
  }

  /**
   * A class representing one of the branches of an algebraic data type.
   *
   * In Swift, a class with a single constructor is generated for each `case` with data parameters in an `enum` declaration. Example:
   *
   * ```swift
   * enum E {
   *   case foo(Int)
   * }
   * ```
   *
   * is modeled as
   *
   * ```swift
   * class E {
   *   class foo {
   *     init(_ x : Int)
   *   }
   * }
   * ```
   */
  final class EnumCaseClass extends ClassLikeDeclaration {
    EnumCaseClass() { this.hasModifier("enum_case") }

    /** Gets the enum declaration that this case class belongs to. */
    ClassLikeDeclaration getEnumClass() { this = result.getAMember() }

    /** Gets the constructor of this algebraic data type. */
    EnumCaseConstructor getConstructor() { result = this.getAMember() }
  }

  /**
   * The constructor of a class representing one of the branches of an algebraic data type.
   *
   * In Swift, a class with a single constructor is generated for each `case` with data parameters in an `enum` declaration. Example:
   *
   * ```swift
   * enum E {
   *   case foo(Int)
   * }
   * ```
   *
   * is modeled as
   *
   * ```swift
   * class E {
   *   class foo {
   *     init(_ x : Int)
   *   }
   * }
   * ```
   */
  final class EnumCaseConstructor extends ConstructorDeclaration {
    EnumCaseConstructor() { this = any(EnumCaseClass cls).getAMember() }

    /** Gets the class containing this constructor. */
    EnumCaseClass getEnumCaseClass() { result.getAMember() = this }

    /** Gets the enum declaration that this constructor belongs to. */
    ClassLikeDeclaration getEnumClass() { result = this.getEnumCaseClass().getEnumClass() }
  }

  /**
   * A field of an enum case in an algebraic data type. For example `a` and
   * `b` in
   *
   * ```swift
   * enum E {
   *   case a
   *   case b
   * }
   * ```
   */
  final class EnumField extends VariableDeclaration {
    private ClassLikeDeclaration enum;

    EnumField() {
      this = enum.getAMember() and
      this.hasModifier("enum_case")
    }

    /** Gets the enum declaration that this enum field belongs to. */
    ClassLikeDeclaration getEnumClass() { result = enum }
  }
}
