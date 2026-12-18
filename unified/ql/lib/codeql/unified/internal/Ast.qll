/**
 * CodeQL library for Unified
 * Automatically generated from the tree-sitter grammar; do not edit
 */

import codeql.Locations as L

/** Holds if the database is an overlay. */
overlay[local]
private predicate isOverlay() { databaseMetadata("isOverlay", "true") }

/** Holds if `loc` is in the `file` and is part of the overlay base database. */
overlay[local]
private predicate discardableLocation(@file file, @location_default loc) {
  not isOverlay() and locations_default(loc, file, _, _, _, _)
}

/** Holds if `loc` should be discarded, because it is part of the overlay base and is in a file that was also extracted as part of the overlay database. */
overlay[discard_entity]
private predicate discardLocation(@location_default loc) {
  exists(@file file, string path | files(file, path) |
    discardableLocation(file, loc) and overlayChangedFiles(path)
  )
}

overlay[local]
module Unified {
  private import FacadeAst::Unified as F

  /** The base class for all AST nodes */
  class AstNode extends @unified_ast_node {
    /** Gets a string representation of this element. */
    string toString() { result = this.getAPrimaryQlClass() }

    /** Gets the location of this element. */
    final L::Location getLocation() { unified_ast_node_location(this, result) }

    /** Gets the parent of this element. */
    final F::AstNode getParent() { unified_ast_node_parent(this, result, _) }

    /** Gets the index of this node among the children of its parent. */
    final int getParentIndex() { unified_ast_node_parent(this, _, result) }

    /** Gets a field or child node of this node. */
    F::AstNode getAFieldOrChild() { none() }

    /** Gets the name of the primary QL class for this element. */
    string getAPrimaryQlClass() { result = "???" }

    /** Gets a comma-separated list of the names of the primary CodeQL classes to which this element belongs. */
    string getPrimaryQlClasses() { result = concat(this.getAPrimaryQlClass(), ",") }
  }

  /** A token. */
  class Token extends @unified_token, F::AstNode {
    /** Gets the value of this token. */
    final string getValue() { unified_tokeninfo(this, _, result) }

    /** Gets a string representation of this element. */
    final override string toString() { result = this.getValue() }

    /** Gets the name of the primary QL class for this element. */
    override string getAPrimaryQlClass() { result = "Token" }
  }

  /** A trivia token, such as a comment, preserved from the original parse tree. */
  class TriviaToken extends @unified_trivia_token, F::AstNode {
    /** Gets the source text of this trivia token. */
    final string getValue() { unified_trivia_tokeninfo(this, _, result) }

    /** Gets a string representation of this element. */
    final override string toString() { result = this.getValue() }

    /** Gets the name of the primary QL class for this element. */
    override string getAPrimaryQlClass() { result = "TriviaToken" }
  }

  /** Gets the file containing the given `node`. */
  private @file getNodeFile(@unified_ast_node node) {
    exists(@location_default loc | unified_ast_node_location(node, loc) |
      locations_default(loc, result, _, _, _, _)
    )
  }

  /** Holds if `node` is in the `file` and is part of the overlay base database. */
  private predicate discardableAstNode(@file file, @unified_ast_node node) {
    not isOverlay() and file = getNodeFile(node)
  }

  /** Holds if `node` should be discarded, because it is part of the overlay base and is in a file that was also extracted as part of the overlay database. */
  overlay[discard_entity]
  private predicate discardAstNode(@unified_ast_node node) {
    exists(@file file, string path | files(file, path) |
      discardableAstNode(file, node) and overlayChangedFiles(path)
    )
  }

  /**
   * Declaration of a single accessor for a property (such as a getter, setter,
   * or observer like Swift's `willSet`/`didSet`).
   * Multiple accessors for the same property are emitted as a sequence of
   * accessor_declaration nodes; every accessor after the first is tagged with
   * a synthetic `chained_declaration` modifier so the grouping can be recovered
   * downstream. Stored properties with observers are emitted as a
   * variable_declaration followed by one accessor_declaration per observer
   * (each observer also tagged with `chained_declaration`).
   */
  class AccessorDeclaration extends @unified_accessor_declaration, F::Callable, F::Member, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "AccessorDeclaration" }

    /** Gets the node corresponding to the field `accessor_kind`. */
    final F::AccessorKind getAccessorKind() { unified_accessor_declaration_def(this, result, _) }

    /** Gets the node corresponding to the field `body`. */
    final override F::Block getBody() { unified_accessor_declaration_body(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_accessor_declaration_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `name_node`. */
    final override F::Identifier getNameNode() { unified_accessor_declaration_def(this, _, result) }

    /** Gets the node corresponding to the field `parameter`. */
    final override F::Parameter getParameter(int i) {
      unified_accessor_declaration_parameter(this, i, result)
    }

    /** Gets the node corresponding to the field `parameter`. */
    final override F::Parameter getAParameter() { result = this.getParameter(_) }

    /** Gets the node corresponding to the field `return_type`. */
    final override F::Expr getReturnType() {
      unified_accessor_declaration_return_type(this, result)
    }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_accessor_declaration_def(this, result, _) or
      unified_accessor_declaration_body(this, result) or
      unified_accessor_declaration_modifier(this, _, result) or
      unified_accessor_declaration_def(this, _, result) or
      unified_accessor_declaration_parameter(this, _, result) or
      unified_accessor_declaration_return_type(this, result)
    }
  }

  /** "get", "set", or a language-specific kind like "didSet" */
  class AccessorKind extends @unified_token_accessor_kind, F::AstNode, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "AccessorKind" }
  }

  /** A class representing `argument` nodes. */
  class Argument extends @unified_argument, F::AstNode {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "Argument" }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_argument_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `name_node`. */
    final F::Identifier getNameNode() { unified_argument_name_node(this, result) }

    /** Gets the node corresponding to the field `value`. */
    final F::Expr getValue() { unified_argument_def(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_argument_modifier(this, _, result) or
      unified_argument_name_node(this, result) or
      unified_argument_def(this, result)
    }
  }

  /** A class representing `array_literal` nodes. */
  class ArrayLiteral extends @unified_array_literal, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "ArrayLiteral" }

    /** Gets the node corresponding to the field `element`. */
    final F::Expr getElement(int i) { unified_array_literal_element(this, i, result) }

    /** Gets the node corresponding to the field `element`. */
    final F::Expr getAnElement() { result = this.getElement(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() { unified_array_literal_element(this, _, result) }
  }

  /** A class representing `associated_type_declaration` nodes. */
  class AssociatedTypeDeclaration extends @unified_associated_type_declaration, F::Member {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "AssociatedTypeDeclaration" }

    /** Gets the node corresponding to the field `bound`. */
    final F::Expr getBound() { unified_associated_type_declaration_bound(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) {
      unified_associated_type_declaration_modifier(this, i, result)
    }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `name_node`. */
    final override F::Identifier getNameNode() {
      unified_associated_type_declaration_def(this, result)
    }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_associated_type_declaration_bound(this, result) or
      unified_associated_type_declaration_modifier(this, _, result) or
      unified_associated_type_declaration_def(this, result)
    }
  }

  /**
   * One of the base types of a class declaration.
   * If the language has multiple kinds of base classes (e.g. extends/implements) the
   * kind should be included as a modifier on this node.
   */
  class BaseType extends @unified_base_type, F::AstNode {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "BaseType" }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_base_type_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `type`. */
    final F::Expr getType() { unified_base_type_def(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_base_type_modifier(this, _, result) or unified_base_type_def(this, result)
    }
  }

  /** Application of a binary operator, such as `a + b` */
  class BinaryExpr extends @unified_binary_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "BinaryExpr" }

    /** Gets the node corresponding to the field `left`. */
    final F::Expr getLeft() { unified_binary_expr_def(this, result, _, _) }

    /** Gets the node corresponding to the field `operator`. */
    final F::InfixOperator getOperator() { unified_binary_expr_def(this, _, result, _) }

    /** Gets the node corresponding to the field `right`. */
    final F::Expr getRight() { unified_binary_expr_def(this, _, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_binary_expr_def(this, result, _, _) or
      unified_binary_expr_def(this, _, result, _) or
      unified_binary_expr_def(this, _, _, result)
    }
  }

  /**
   * A brace-delimited sequence of statements (`{ ... }`). Blocks are the
   * only nodes that can directly contain statements; every other body-like
   * field holds a single `block`.
   */
  class Block extends @unified_block, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "Block" }

    /** Gets the node corresponding to the field `stmt`. */
    final F::Stmt getStmt(int i) { unified_block_stmt(this, i, result) }

    /** Gets the node corresponding to the field `stmt`. */
    final F::Stmt getAStmt() { result = this.getStmt(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() { unified_block_stmt(this, _, result) }
  }

  /** A boolean literal */
  class BooleanLiteral extends @unified_token_boolean_literal, F::Expr, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "BooleanLiteral" }
  }

  /**
   * A generic constraint of the form `T: Bound`, requiring a type parameter
   * to conform to (or inherit from) some other type. Appears in `where`
   * clauses on generic declarations (e.g. Swift `where T: Equatable`).
   */
  class BoundTypeConstraint extends @unified_bound_type_constraint, F::TypeConstraint {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "BoundTypeConstraint" }

    /** Gets the node corresponding to the field `bound`. */
    final F::Expr getBound() { unified_bound_type_constraint_def(this, result, _) }

    /** Gets the node corresponding to the field `type`. */
    final F::Expr getType() { unified_bound_type_constraint_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_bound_type_constraint_def(this, result, _) or
      unified_bound_type_constraint_def(this, _, result)
    }
  }

  /** `break` (with optional label) */
  class BreakExpr extends @unified_break_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "BreakExpr" }

    /** Gets the node corresponding to the field `label_name_node`. */
    final F::Identifier getLabelNameNode() { unified_break_expr_label_name_node(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_break_expr_label_name_node(this, result)
    }
  }

  /**
   * A literal backed by a keyword such as `nil`, `null`, or `nullptr`.
   * Although nil/null are keyword literals in many languages there should be
   * no attempt to normalize "null-like" named entities, like Python's `None`.
   */
  class BuiltinExpr extends @unified_token_builtin_expr, F::Expr, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "BuiltinExpr" }
  }

  /**
   * A '*' pattern that imports all members of the incoming value into the local scope
   * Currently this can only appear in import declarations.
   */
  class BulkImportingPattern extends @unified_bulk_importing_pattern, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "BulkImportingPattern" }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) {
      unified_bulk_importing_pattern_modifier(this, i, result)
    }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_bulk_importing_pattern_modifier(this, _, result)
    }
  }

  /**
   * A function or method call, such as `f(x)` or `obj.m(x)`.
   * Method calls are represented as a call whose `function` is a `member_access_expr`.
   * Constructor calls are marked by a language-specific modifier.
   */
  class CallExpr extends @unified_call_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "CallExpr" }

    /** Gets the node corresponding to the field `argument`. */
    final F::Argument getArgument(int i) { unified_call_expr_argument(this, i, result) }

    /** Gets the node corresponding to the field `argument`. */
    final F::Argument getAnArgument() { result = this.getArgument(_) }

    /** Gets the node corresponding to the field `callee`. */
    final F::Expr getCallee() { unified_call_expr_def(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_call_expr_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_call_expr_argument(this, _, result) or
      unified_call_expr_def(this, result) or
      unified_call_expr_modifier(this, _, result)
    }
  }

  class Callable extends @unified_callable, F::AstNode {
    /** Gets the node corresponding to the field `body`. */
    F::Block getBody() { none() }

    /** Gets the node corresponding to the field `parameter`. */
    F::Parameter getParameter(int i) { none() }

    /** Gets the node corresponding to the field `parameter`. */
    F::Parameter getAParameter() { none() }

    /** Gets the node corresponding to the field `return_type`. */
    F::Expr getReturnType() { none() }
  }

  /** A class representing `catch_clause` nodes. */
  class CatchClause extends @unified_catch_clause, F::AstNode {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "CatchClause" }

    /** Gets the node corresponding to the field `body`. */
    final F::Block getBody() { unified_catch_clause_def(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_catch_clause_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `pattern`. */
    final F::Expr getPattern() { unified_catch_clause_pattern(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_catch_clause_def(this, result) or
      unified_catch_clause_modifier(this, _, result) or
      unified_catch_clause_pattern(this, result)
    }
  }

  /**
   * A class-like declaration: class, struct, interface (protocol), enum (or actor).
   * The syntactic kind is carried as a `modifier` (e.g. "class", "struct",
   * "interface", "enum", "extension"). The `"enum_case"` modifier additionally
   * marks a declaration as an enum case with associated values. Extensions are
   * represented as a class-like declaration with the `"extension"` modifier and
   * no `name`; the extended type appears as a `base_type`.
   */
  class ClassLikeDeclaration extends @unified_class_like_declaration, F::Member, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "ClassLikeDeclaration" }

    /** Gets the node corresponding to the field `base_type`. */
    final F::BaseType getBaseType(int i) {
      unified_class_like_declaration_base_type(this, i, result)
    }

    /** Gets the node corresponding to the field `base_type`. */
    final F::BaseType getABaseType() { result = this.getBaseType(_) }

    /** Gets the node corresponding to the field `extension_target`. */
    final F::Expr getExtensionTarget() {
      unified_class_like_declaration_extension_target(this, result)
    }

    /** Gets the node corresponding to the field `member`. */
    final F::Member getMember(int i) { unified_class_like_declaration_member(this, i, result) }

    /** Gets the node corresponding to the field `member`. */
    final F::Member getAMember() { result = this.getMember(_) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) {
      unified_class_like_declaration_modifier(this, i, result)
    }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `name_node`. */
    final override F::Identifier getNameNode() {
      unified_class_like_declaration_name_node(this, result)
    }

    /** Gets the node corresponding to the field `type_constraint`. */
    final F::TypeConstraint getTypeConstraint(int i) {
      unified_class_like_declaration_type_constraint(this, i, result)
    }

    /** Gets the node corresponding to the field `type_constraint`. */
    final F::TypeConstraint getATypeConstraint() { result = this.getTypeConstraint(_) }

    /** Gets the node corresponding to the field `type_parameter`. */
    final F::TypeParameter getTypeParameter(int i) {
      unified_class_like_declaration_type_parameter(this, i, result)
    }

    /** Gets the node corresponding to the field `type_parameter`. */
    final F::TypeParameter getATypeParameter() { result = this.getTypeParameter(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_class_like_declaration_base_type(this, _, result) or
      unified_class_like_declaration_extension_target(this, result) or
      unified_class_like_declaration_member(this, _, result) or
      unified_class_like_declaration_modifier(this, _, result) or
      unified_class_like_declaration_name_node(this, result) or
      unified_class_like_declaration_type_constraint(this, _, result) or
      unified_class_like_declaration_type_parameter(this, _, result)
    }
  }

  /**
   * A pattern that matches against a nested pattern, and subsequently checks a condition.
   * The match is rejected if the condition does not hold.
   * Variables bound in the nested pattern are in scope within the condition.
   */
  class ConditionalPattern extends @unified_conditional_pattern, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "ConditionalPattern" }

    /** Gets the node corresponding to the field `condition`. */
    final F::Expr getCondition() { unified_conditional_pattern_def(this, result, _) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_conditional_pattern_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `pattern`. */
    final F::Expr getPattern() { unified_conditional_pattern_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_conditional_pattern_def(this, result, _) or
      unified_conditional_pattern_modifier(this, _, result) or
      unified_conditional_pattern_def(this, _, result)
    }
  }

  /** A class representing `constructor_declaration` nodes. */
  class ConstructorDeclaration extends @unified_constructor_declaration, F::Callable, F::Member,
    F::Stmt
  {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "ConstructorDeclaration" }

    /** Gets the node corresponding to the field `body`. */
    final override F::Block getBody() { unified_constructor_declaration_def(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) {
      unified_constructor_declaration_modifier(this, i, result)
    }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `name_node`. */
    final override F::Identifier getNameNode() {
      unified_constructor_declaration_name_node(this, result)
    }

    /** Gets the node corresponding to the field `parameter`. */
    final override F::Parameter getParameter(int i) {
      unified_constructor_declaration_parameter(this, i, result)
    }

    /** Gets the node corresponding to the field `parameter`. */
    final override F::Parameter getAParameter() { result = this.getParameter(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_constructor_declaration_def(this, result) or
      unified_constructor_declaration_modifier(this, _, result) or
      unified_constructor_declaration_name_node(this, result) or
      unified_constructor_declaration_parameter(this, _, result)
    }
  }

  /** `continue` (with optional label) */
  class ContinueExpr extends @unified_continue_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "ContinueExpr" }

    /** Gets the node corresponding to the field `label_name_node`. */
    final F::Identifier getLabelNameNode() { unified_continue_expr_label_name_node(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_continue_expr_label_name_node(this, result)
    }
  }

  /** A class representing `defer_stmt` nodes. */
  class DeferStmt extends @unified_defer_stmt, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "DeferStmt" }

    /** Gets the node corresponding to the field `body`. */
    final F::Expr getBody() { unified_defer_stmt_def(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() { unified_defer_stmt_def(this, result) }
  }

  /** A destructor / finalizer (Swift `deinit`, C++ `~T()`, etc.). */
  class DestructorDeclaration extends @unified_destructor_declaration, F::Callable, F::Member,
    F::Stmt
  {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "DestructorDeclaration" }

    /** Gets the node corresponding to the field `body`. */
    final override F::Block getBody() { unified_destructor_declaration_def(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) {
      unified_destructor_declaration_modifier(this, i, result)
    }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_destructor_declaration_def(this, result) or
      unified_destructor_declaration_modifier(this, _, result)
    }
  }

  /** `repeat { body } while condition`. */
  class DoWhileStmt extends @unified_do_while_stmt, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "DoWhileStmt" }

    /** Gets the node corresponding to the field `body`. */
    final F::Block getBody() { unified_do_while_stmt_body(this, result) }

    /** Gets the node corresponding to the field `condition`. */
    final F::Expr getCondition() { unified_do_while_stmt_def(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_do_while_stmt_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_do_while_stmt_body(this, result) or
      unified_do_while_stmt_def(this, result) or
      unified_do_while_stmt_modifier(this, _, result)
    }
  }

  /**
   * An expression that does nothing. Used where the grammar permits an
   * empty statement (e.g. a stray `;`).
   */
  class EmptyExpr extends @unified_token_empty_expr, F::Expr, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "EmptyExpr" }
  }

  /**
   * A generic constraint of the form `T == U`, requiring two types to be
   * equal. Appears in `where` clauses on generic declarations
   * (e.g. Swift `func foo<T, U>() where T == U`).
   */
  class EqualityTypeConstraint extends @unified_equality_type_constraint, F::TypeConstraint {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "EqualityTypeConstraint" }

    /** Gets the node corresponding to the field `left`. */
    final F::Expr getLeft() { unified_equality_type_constraint_def(this, result, _) }

    /** Gets the node corresponding to the field `right`. */
    final F::Expr getRight() { unified_equality_type_constraint_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_equality_type_constraint_def(this, result, _) or
      unified_equality_type_constraint_def(this, _, result)
    }
  }

  class Expr extends @unified_expr, F::ExprOrOperator, F::Stmt { }

  /**
   * An element of an `unresolved_operator_sequence`: either an operand (`expr`)
   * or one of the infix operators separating the operands.
   */
  class ExprOrOperator extends @unified_expr_or_operator, F::AstNode { }

  /** A pattern expression with modifiers, such as `let x` or `var x`. */
  class ExprPattern extends @unified_expr_pattern, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "ExprPattern" }

    /** Gets the node corresponding to the field `expr`. */
    final F::Expr getExpr() { unified_expr_pattern_def(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_expr_pattern_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_expr_pattern_def(this, result) or unified_expr_pattern_modifier(this, _, result)
    }
  }

  /** Transfer control directly to the next switch case's body. */
  class FallthroughStmt extends @unified_token_fallthrough_stmt, F::Stmt, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "FallthroughStmt" }
  }

  /**
   * The fixity of a custom operator declaration (e.g. "prefix", "infix",
   * "postfix"). The value is the keyword string.
   */
  class Fixity extends @unified_token_fixity, F::AstNode, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "Fixity" }
  }

  /** A floating-point literal */
  class FloatLiteral extends @unified_float_literal, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "FloatLiteral" }

    /** Gets the string value of the field `raw_text`. */
    final string getRawText() { unified_float_literal_def(this, result) }

    /** Gets the string value of the field `value`. */
    final string getValue() { unified_float_literal_value(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() { none() }
  }

  /** `for pattern in iterable [where guard] { body }`. */
  class ForEachStmt extends @unified_for_each_stmt, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "ForEachStmt" }

    /** Gets the node corresponding to the field `body`. */
    final F::Block getBody() { unified_for_each_stmt_body(this, result) }

    /** Gets the node corresponding to the field `guard`. */
    final F::Expr getGuard() { unified_for_each_stmt_guard(this, result) }

    /** Gets the node corresponding to the field `iterable`. */
    final F::Expr getIterable() { unified_for_each_stmt_def(this, result, _) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_for_each_stmt_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `pattern`. */
    final F::Expr getPattern() { unified_for_each_stmt_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_for_each_stmt_body(this, result) or
      unified_for_each_stmt_guard(this, result) or
      unified_for_each_stmt_def(this, result, _) or
      unified_for_each_stmt_modifier(this, _, result) or
      unified_for_each_stmt_def(this, _, result)
    }
  }

  /**
   * A top-level function declaration.
   * A function with a parameter whose external name is the reserved name
   * `#newValue` is a setter method, such as the setter of a Swift subscript. A
   * call `x.foo(...)` that is the target of an assignment, or is otherwise
   * updated in place, invokes the setter method named `foo` (whereas a call in
   * a read position invokes the ordinary method `foo`), passing the new value
   * as the `#newValue` argument.
   */
  class FunctionDeclaration extends @unified_function_declaration, F::Callable, F::Member, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "FunctionDeclaration" }

    /** Gets the node corresponding to the field `body`. */
    final override F::Block getBody() { unified_function_declaration_body(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_function_declaration_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `name_node`. */
    final override F::Identifier getNameNode() { unified_function_declaration_def(this, result) }

    /** Gets the node corresponding to the field `parameter`. */
    final override F::Parameter getParameter(int i) {
      unified_function_declaration_parameter(this, i, result)
    }

    /** Gets the node corresponding to the field `parameter`. */
    final override F::Parameter getAParameter() { result = this.getParameter(_) }

    /** Gets the node corresponding to the field `return_type`. */
    final override F::Expr getReturnType() {
      unified_function_declaration_return_type(this, result)
    }

    /** Gets the node corresponding to the field `type_constraint`. */
    final F::TypeConstraint getTypeConstraint(int i) {
      unified_function_declaration_type_constraint(this, i, result)
    }

    /** Gets the node corresponding to the field `type_constraint`. */
    final F::TypeConstraint getATypeConstraint() { result = this.getTypeConstraint(_) }

    /** Gets the node corresponding to the field `type_parameter`. */
    final F::TypeParameter getTypeParameter(int i) {
      unified_function_declaration_type_parameter(this, i, result)
    }

    /** Gets the node corresponding to the field `type_parameter`. */
    final F::TypeParameter getATypeParameter() { result = this.getTypeParameter(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_function_declaration_body(this, result) or
      unified_function_declaration_modifier(this, _, result) or
      unified_function_declaration_def(this, result) or
      unified_function_declaration_parameter(this, _, result) or
      unified_function_declaration_return_type(this, result) or
      unified_function_declaration_type_constraint(this, _, result) or
      unified_function_declaration_type_parameter(this, _, result)
    }
  }

  /** A class representing `function_expr` nodes. */
  class FunctionExpr extends @unified_function_expr, F::Callable, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "FunctionExpr" }

    /** Gets the node corresponding to the field `body`. */
    final override F::Block getBody() { unified_function_expr_body(this, result) }

    /** Gets the node corresponding to the field `capture_declaration`. */
    final F::VariableDeclaration getCaptureDeclaration(int i) {
      unified_function_expr_capture_declaration(this, i, result)
    }

    /** Gets the node corresponding to the field `capture_declaration`. */
    final F::VariableDeclaration getACaptureDeclaration() { result = this.getCaptureDeclaration(_) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_function_expr_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `parameter`. */
    final override F::Parameter getParameter(int i) {
      unified_function_expr_parameter(this, i, result)
    }

    /** Gets the node corresponding to the field `parameter`. */
    final override F::Parameter getAParameter() { result = this.getParameter(_) }

    /** Gets the node corresponding to the field `return_type`. */
    final override F::Expr getReturnType() { unified_function_expr_return_type(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_function_expr_body(this, result) or
      unified_function_expr_capture_declaration(this, _, result) or
      unified_function_expr_modifier(this, _, result) or
      unified_function_expr_parameter(this, _, result) or
      unified_function_expr_return_type(this, result)
    }
  }

  /** A class representing `generic_type_expr` nodes. */
  class GenericTypeExpr extends @unified_generic_type_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "GenericTypeExpr" }

    /** Gets the node corresponding to the field `base`. */
    final F::Expr getBase() { unified_generic_type_expr_def(this, result) }

    /** Gets the node corresponding to the field `type_argument`. */
    final F::Expr getTypeArgument(int i) {
      unified_generic_type_expr_type_argument(this, i, result)
    }

    /** Gets the node corresponding to the field `type_argument`. */
    final F::Expr getATypeArgument() { result = this.getTypeArgument(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_generic_type_expr_def(this, result) or
      unified_generic_type_expr_type_argument(this, _, result)
    }
  }

  /**
   * Evaluate 'condition', and if false, execute 'else' which must break from the enclosing block scope (return, break, etc).
   * Any variables bound by 'condition' will be in scope for the remainder of the enclosing block scope
   * (which differs from how if_expr works).
   */
  class GuardIfStmt extends @unified_guard_if_stmt, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "GuardIfStmt" }

    /** Gets the node corresponding to the field `condition`. */
    final F::Expr getCondition() { unified_guard_if_stmt_def(this, result, _) }

    /** Gets the node corresponding to the field `else`. */
    final F::Block getElse() { unified_guard_if_stmt_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_guard_if_stmt_def(this, result, _) or unified_guard_if_stmt_def(this, _, result)
    }
  }

  /** A simple unqualified name token */
  class Identifier extends @unified_token_identifier, F::Expr, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "Identifier" }
  }

  /**
   * An if expression or a conditional compilation directive (which we view as a
   * compile-time evaluated if expression).
   */
  class IfExpr extends @unified_if_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "IfExpr" }

    /** Gets the node corresponding to the field `condition`. */
    final F::Expr getCondition() { unified_if_expr_def(this, result) }

    /** Gets the node corresponding to the field `else`. */
    final F::Expr getElse() { unified_if_expr_else(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_if_expr_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `then`. */
    final F::Expr getThen() { unified_if_expr_then(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_if_expr_def(this, result) or
      unified_if_expr_else(this, result) or
      unified_if_expr_modifier(this, _, result) or
      unified_if_expr_then(this, result)
    }
  }

  /** A pattern that accepts any incoming value, usually written as an `_`. */
  class IgnorePattern extends @unified_token_ignore_pattern, F::Expr, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "IgnorePattern" }
  }

  /**
   * An import declaration.
   * The semantics of an import are generally:
   * - Evaluate the 'imported_expr' to a value (possibly a compile-time value, such as namespace)
   * - Filter away possible values based on modifiers (e.g. type-only imports only accept types)
   * - Assign the value to the pattern, binding variables and/or type names in scope
   */
  class ImportDeclaration extends @unified_import_declaration, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "ImportDeclaration" }

    /** Gets the node corresponding to the field `imported_expr`. */
    final F::Expr getImportedExpr() { unified_import_declaration_def(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_import_declaration_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `pattern`. */
    final F::Expr getPattern() { unified_import_declaration_pattern(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_import_declaration_def(this, result) or
      unified_import_declaration_modifier(this, _, result) or
      unified_import_declaration_pattern(this, result)
    }
  }

  /**
   * A type expression that refers to a type inferred from the contextual type.
   * This is used to translate Swift's leading-dot syntax, `.foo`, which means `T.foo` where
   * `T` is the contextual type of some enclosing expression. This is translated to a member_access
   * with an inferred_type_expr as the base.
   */
  class InferredTypeExpr extends @unified_token_inferred_type_expr, F::Expr, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "InferredTypeExpr" }
  }

  /** A class representing `infix_operator` tokens. */
  class InfixOperator extends @unified_token_infix_operator, F::ExprOrOperator, F::Operator,
    F::Token
  {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "InfixOperator" }
  }

  /** Static or instance initializer block. That is, code that runs at initialization time of either the class or an instance. */
  class InitializerDeclaration extends @unified_initializer_declaration, F::Callable, F::Member {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "InitializerDeclaration" }

    /** Gets the node corresponding to the field `body`. */
    final override F::Block getBody() { unified_initializer_declaration_def(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) {
      unified_initializer_declaration_modifier(this, i, result)
    }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_initializer_declaration_def(this, result) or
      unified_initializer_declaration_modifier(this, _, result)
    }
  }

  /** An integer literal */
  class IntLiteral extends @unified_int_literal, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "IntLiteral" }

    /** Gets the string value of the field `raw_text`. */
    final string getRawText() { unified_int_literal_def(this, result) }

    /** Gets the string value of the field `value`. */
    final string getValue() { unified_int_literal_value(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() { none() }
  }

  /**
   * A key-value pair, usually appearing as a named argument or as part of a map literal.
   * For some languages, the key-value pair is a first class value and this type of expression
   * may thus appear anywhere in the general case.
   */
  class KeyValuePair extends @unified_key_value_pair, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "KeyValuePair" }

    /** Gets the node corresponding to the field `key`. */
    final F::Expr getKey() { unified_key_value_pair_def(this, result, _) }

    /** Gets the node corresponding to the field `value`. */
    final F::Expr getValue() { unified_key_value_pair_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_key_value_pair_def(this, result, _) or unified_key_value_pair_def(this, _, result)
    }
  }

  /**
   * A labeled statement, such as `outer: for ... { ... }`. The labeled
   * statement appears as the `stmt` field; `break`/`continue` may target
   * the label.
   */
  class LabeledStmt extends @unified_labeled_stmt, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "LabeledStmt" }

    /** Gets the node corresponding to the field `label_name_node`. */
    final F::Identifier getLabelNameNode() { unified_labeled_stmt_def(this, result, _) }

    /** Gets the node corresponding to the field `stmt`. */
    final F::Stmt getStmt() { unified_labeled_stmt_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_labeled_stmt_def(this, result, _) or unified_labeled_stmt_def(this, _, result)
    }
  }

  /**
   * A macro call expression, such as `#expect(x == y)` in Swift or
   * `assert!(x == y)` in Rust.
   */
  class MacroCallExpr extends @unified_macro_call_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "MacroCallExpr" }

    /** Gets the node corresponding to the field `argument`. */
    final F::Argument getArgument(int i) { unified_macro_call_expr_argument(this, i, result) }

    /** Gets the node corresponding to the field `argument`. */
    final F::Argument getAnArgument() { result = this.getArgument(_) }

    /** Gets the node corresponding to the field `macro_name_node`. */
    final F::Identifier getMacroNameNode() { unified_macro_call_expr_def(this, result) }

    /** Gets the node corresponding to the field `type_argument`. */
    final F::Expr getTypeArgument(int i) { unified_macro_call_expr_type_argument(this, i, result) }

    /** Gets the node corresponding to the field `type_argument`. */
    final F::Expr getATypeArgument() { result = this.getTypeArgument(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_macro_call_expr_argument(this, _, result) or
      unified_macro_call_expr_def(this, result) or
      unified_macro_call_expr_type_argument(this, _, result)
    }
  }

  /** A class representing `map_literal` nodes. */
  class MapLiteral extends @unified_map_literal, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "MapLiteral" }

    /** Gets the node corresponding to the field `element`. */
    final F::Expr getElement(int i) { unified_map_literal_element(this, i, result) }

    /** Gets the node corresponding to the field `element`. */
    final F::Expr getAnElement() { result = this.getElement(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() { unified_map_literal_element(this, _, result) }
  }

  /** A member is anything that can appear in the body of a class-like declaration */
  class Member extends @unified_member, F::AstNode {
    /** Gets the node corresponding to the field `name_node`. */
    F::Identifier getNameNode() { none() }
  }

  /**
   * Member access, such as `obj.member`.
   * For `super.x` the base will be an instance of `super_expr`.
   */
  class MemberAccessExpr extends @unified_member_access_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "MemberAccessExpr" }

    /** Gets the node corresponding to the field `base`. */
    final F::Expr getBase() { unified_member_access_expr_def(this, result, _) }

    /** Gets the node corresponding to the field `member_name_node`. */
    final F::Identifier getMemberNameNode() { unified_member_access_expr_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_member_access_expr_def(this, result, _) or
      unified_member_access_expr_def(this, _, result)
    }
  }

  /**
   * A type with a modifier. In Swift this can be specifiers or attributes, such
   * as `inout T`, `sending T` or `@escaping () -> Void`.
   */
  class ModifiedTypeExpr extends @unified_modified_type_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "ModifiedTypeExpr" }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_modified_type_expr_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `type`. */
    final F::Expr getType() { unified_modified_type_expr_def(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_modified_type_expr_modifier(this, _, result) or
      unified_modified_type_expr_def(this, result)
    }
  }

  /** A modifier such as 'static', 'public', or 'async'. For now this is just a leaf node with a string value. */
  class Modifier extends @unified_token_modifier, F::AstNode, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "Modifier" }
  }

  /** A pattern that binds the incoming value to a name, and then applies it to a sub-pattern. */
  class NamedPattern extends @unified_named_pattern, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "NamedPattern" }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_named_pattern_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `name_node`. */
    final F::Identifier getNameNode() { unified_named_pattern_def(this, result, _) }

    /** Gets the node corresponding to the field `sub_pattern`. */
    final F::Expr getSubPattern() { unified_named_pattern_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_named_pattern_modifier(this, _, result) or
      unified_named_pattern_def(this, result, _) or
      unified_named_pattern_def(this, _, result)
    }
  }

  class Operator extends @unified_operator, F::AstNode { }

  /** `infix operator +++` (and the like) declares a custom operator. */
  class OperatorSyntaxDeclaration extends @unified_operator_syntax_declaration, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "OperatorSyntaxDeclaration" }

    /** Gets the node corresponding to the field `fixity`. */
    final F::Fixity getFixity() { unified_operator_syntax_declaration_fixity(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) {
      unified_operator_syntax_declaration_modifier(this, i, result)
    }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `name_node`. */
    final F::Identifier getNameNode() { unified_operator_syntax_declaration_def(this, result) }

    /** Gets the node corresponding to the field `precedence`. */
    final F::Expr getPrecedence() { unified_operator_syntax_declaration_precedence(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_operator_syntax_declaration_fixity(this, result) or
      unified_operator_syntax_declaration_modifier(this, _, result) or
      unified_operator_syntax_declaration_def(this, result) or
      unified_operator_syntax_declaration_precedence(this, result)
    }
  }

  /** A disjunction pattern that matches if any of its sub-patterns match. */
  class OrPattern extends @unified_or_pattern, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "OrPattern" }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_or_pattern_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `pattern`. */
    final F::Expr getPattern(int i) { unified_or_pattern_pattern(this, i, result) }

    /** Gets the node corresponding to the field `pattern`. */
    final F::Expr getAPattern() { result = this.getPattern(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_or_pattern_modifier(this, _, result) or unified_or_pattern_pattern(this, _, result)
    }
  }

  /**
   * A parameter.
   * `type` is its declared type annotation (if any)
   * `pattern` binds the parameter's internal name(s). For a simple parameter this is a
   * `named_pattern`, but may be an arbitrary expression where languages allow destructuring.
   * `external_name` is the name by which to call sites refer to the parameter, if the parameter
   * can be passed as a named parameter. For example, the Swift function `func greet(person id: String)`
   * would have `person` as the external name and a `named_pattern` wrapping `id` as the parameter's pattern.
   */
  class Parameter extends @unified_parameter, F::AstNode {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "Parameter" }

    /** Gets the node corresponding to the field `default`. */
    final F::Expr getDefault() { unified_parameter_default(this, result) }

    /** Gets the node corresponding to the field `external_name_node`. */
    final F::Identifier getExternalNameNode() { unified_parameter_external_name_node(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_parameter_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `pattern`. */
    final F::Expr getPattern() { unified_parameter_pattern(this, result) }

    /** Gets the node corresponding to the field `type`. */
    final F::Expr getType() { unified_parameter_type(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_parameter_default(this, result) or
      unified_parameter_external_name_node(this, result) or
      unified_parameter_modifier(this, _, result) or
      unified_parameter_pattern(this, result) or
      unified_parameter_type(this, result)
    }
  }

  /**
   * Evaluate 'expr' and match its result against 'pattern', and return true if it matches.
   * Variables bound by the pattern will be in scope within the 'true' branch controlled by this expression.
   * In Swift, `if case let PATTERN = EXPR` maps to this node
   * Java: 'if (x instanceof Foo y && w ...) { ... }'
   */
  class PatternGuardExpr extends @unified_pattern_guard_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "PatternGuardExpr" }

    /** Gets the node corresponding to the field `pattern`. */
    final F::Expr getPattern() { unified_pattern_guard_expr_def(this, result, _) }

    /** Gets the node corresponding to the field `value`. */
    final F::Expr getValue() { unified_pattern_guard_expr_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_pattern_guard_expr_def(this, result, _) or
      unified_pattern_guard_expr_def(this, _, result)
    }
  }

  /** A class representing `postfix_operator` tokens. */
  class PostfixOperator extends @unified_token_postfix_operator, F::Operator, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "PostfixOperator" }
  }

  /** A class representing `prefix_operator` tokens. */
  class PrefixOperator extends @unified_token_prefix_operator, F::Operator, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "PrefixOperator" }
  }

  /** A regex literal */
  class RegexLiteral extends @unified_token_regex_literal, F::Expr, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "RegexLiteral" }
  }

  /** `return value` or bare `return` */
  class ReturnExpr extends @unified_return_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "ReturnExpr" }

    /** Gets the node corresponding to the field `value`. */
    final F::Expr getValue() { unified_return_expr_value(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() { unified_return_expr_value(this, result) }
  }

  /**
   * A statement is anything that can appear in a block.
   * This type contains all of 'expr' and has partial overlap with 'member'.
   * For example, type_alias_declaration can appear either as a stmt or member.
   */
  class Stmt extends @unified_stmt, F::AstNode { }

  /** A string interpolation expression. Constant parts are stored as string literals. */
  class StringInterpolationExpr extends @unified_string_interpolation_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "StringInterpolationExpr" }

    /** Gets the node corresponding to the field `element`. */
    final F::Expr getElement(int i) { unified_string_interpolation_expr_element(this, i, result) }

    /** Gets the node corresponding to the field `element`. */
    final F::Expr getAnElement() { result = this.getElement(_) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) {
      unified_string_interpolation_expr_modifier(this, i, result)
    }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_string_interpolation_expr_element(this, _, result) or
      unified_string_interpolation_expr_modifier(this, _, result)
    }
  }

  /** A string literal */
  class StringLiteral extends @unified_string_literal, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "StringLiteral" }

    /** Gets the string value of the field `raw_text`. */
    final string getRawText() { unified_string_literal_def(this, result, _) }

    /** Gets the string value of the field `value`. */
    final string getValue() { unified_string_literal_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() { none() }
  }

  /** A `super` token, which can usually only appear as the base of member access. */
  class SuperExpr extends @unified_token_super_expr, F::Expr, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "SuperExpr" }
  }

  /**
   * A single `case ...:` (or `default:`) entry in a switch.
   * An entry with multiple `case p1, p2:` patterns uses an `or_pattern`.
   * A `default:` entry has no pattern.
   */
  class SwitchCase extends @unified_switch_case, F::AstNode {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "SwitchCase" }

    /** Gets the node corresponding to the field `body`. */
    final F::Block getBody() { unified_switch_case_def(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_switch_case_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `pattern`. */
    final F::Expr getPattern() { unified_switch_case_pattern(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_switch_case_def(this, result) or
      unified_switch_case_modifier(this, _, result) or
      unified_switch_case_pattern(this, result)
    }
  }

  /** `switch value { case pattern: body case ...: default: body }` */
  class SwitchExpr extends @unified_switch_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "SwitchExpr" }

    /** Gets the node corresponding to the field `case`. */
    final F::SwitchCase getCase(int i) { unified_switch_expr_case(this, i, result) }

    /** Gets the node corresponding to the field `case`. */
    final F::SwitchCase getACase() { result = this.getCase(_) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_switch_expr_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `value`. */
    final F::Expr getValue() { unified_switch_expr_def(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_switch_expr_case(this, _, result) or
      unified_switch_expr_modifier(this, _, result) or
      unified_switch_expr_def(this, result)
    }
  }

  /** `throw value` */
  class ThrowExpr extends @unified_throw_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "ThrowExpr" }

    /** Gets the node corresponding to the field `value`. */
    final F::Expr getValue() { unified_throw_expr_value(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() { unified_throw_expr_value(this, result) }
  }

  /**
   * Top-level is the root node, containing a single block of statements
   * (which are themselves expressions or declarations).
   */
  class TopLevel extends @unified_top_level, F::Callable {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "TopLevel" }

    /** Gets the node corresponding to the field `body`. */
    final override F::Block getBody() { unified_top_level_def(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() { unified_top_level_def(this, result) }
  }

  /**
   * `do { body } catch pattern { ... } catch ...`. Swift uses `do`/`catch`
   * for error handling; for languages with `try`/`catch`, this is the same shape.
   */
  class TryExpr extends @unified_try_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "TryExpr" }

    /** Gets the node corresponding to the field `body`. */
    final F::Block getBody() { unified_try_expr_def(this, result) }

    /** Gets the node corresponding to the field `catch_clause`. */
    final F::CatchClause getCatchClause(int i) { unified_try_expr_catch_clause(this, i, result) }

    /** Gets the node corresponding to the field `catch_clause`. */
    final F::CatchClause getACatchClause() { result = this.getCatchClause(_) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_try_expr_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_try_expr_def(this, result) or
      unified_try_expr_catch_clause(this, _, result) or
      unified_try_expr_modifier(this, _, result)
    }
  }

  /** A tuple expression, pattern, or type, such as `(a, b, c)`. */
  class TupleExpr extends @unified_tuple_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "TupleExpr" }

    /** Gets the node corresponding to the field `element`. */
    final F::Argument getElement(int i) { unified_tuple_expr_element(this, i, result) }

    /** Gets the node corresponding to the field `element`. */
    final F::Argument getAnElement() { result = this.getElement(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() { unified_tuple_expr_element(this, _, result) }
  }

  /** `typealias Name = Type` */
  class TypeAliasDeclaration extends @unified_type_alias_declaration, F::Member, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "TypeAliasDeclaration" }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) {
      unified_type_alias_declaration_modifier(this, i, result)
    }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `name_node`. */
    final override F::Identifier getNameNode() {
      unified_type_alias_declaration_def(this, result, _)
    }

    /** Gets the node corresponding to the field `type`. */
    final F::Expr getType() { unified_type_alias_declaration_def(this, _, result) }

    /** Gets the node corresponding to the field `type_constraint`. */
    final F::TypeConstraint getTypeConstraint(int i) {
      unified_type_alias_declaration_type_constraint(this, i, result)
    }

    /** Gets the node corresponding to the field `type_constraint`. */
    final F::TypeConstraint getATypeConstraint() { result = this.getTypeConstraint(_) }

    /** Gets the node corresponding to the field `type_parameter`. */
    final F::TypeParameter getTypeParameter(int i) {
      unified_type_alias_declaration_type_parameter(this, i, result)
    }

    /** Gets the node corresponding to the field `type_parameter`. */
    final F::TypeParameter getATypeParameter() { result = this.getTypeParameter(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_type_alias_declaration_modifier(this, _, result) or
      unified_type_alias_declaration_def(this, result, _) or
      unified_type_alias_declaration_def(this, _, result) or
      unified_type_alias_declaration_type_constraint(this, _, result) or
      unified_type_alias_declaration_type_parameter(this, _, result)
    }
  }

  /**
   * A type cast expression, such as `x as T`, `x as? T`, or `x as! T`. The
   * operator distinguishes between the variants.
   */
  class TypeCastExpr extends @unified_type_cast_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "TypeCastExpr" }

    /** Gets the node corresponding to the field `expr`. */
    final F::Expr getExpr() { unified_type_cast_expr_def(this, result, _, _) }

    /** Gets the node corresponding to the field `operator`. */
    final F::InfixOperator getOperator() { unified_type_cast_expr_def(this, _, result, _) }

    /** Gets the node corresponding to the field `type`. */
    final F::Expr getType() { unified_type_cast_expr_def(this, _, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_type_cast_expr_def(this, result, _, _) or
      unified_type_cast_expr_def(this, _, result, _) or
      unified_type_cast_expr_def(this, _, _, result)
    }
  }

  class TypeConstraint extends @unified_type_constraint, F::AstNode { }

  /** A class representing `type_parameter` nodes. */
  class TypeParameter extends @unified_type_parameter, F::AstNode {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "TypeParameter" }

    /** Gets the node corresponding to the field `bound`. */
    final F::Expr getBound() { unified_type_parameter_bound(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_type_parameter_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `name_node`. */
    final F::Identifier getNameNode() { unified_type_parameter_def(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_type_parameter_bound(this, result) or
      unified_type_parameter_modifier(this, _, result) or
      unified_type_parameter_def(this, result)
    }
  }

  /**
   * A type-test expression, such as `x is T`. Yields a boolean indicating
   * whether `expr` is an instance of `type`.
   */
  class TypeTestExpr extends @unified_type_test_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "TypeTestExpr" }

    /** Gets the node corresponding to the field `expr`. */
    final F::Expr getExpr() { unified_type_test_expr_def(this, result, _) }

    /** Gets the node corresponding to the field `operator`. */
    final F::InfixOperator getOperator() { unified_type_test_expr_operator(this, result) }

    /** Gets the node corresponding to the field `type`. */
    final F::Expr getType() { unified_type_test_expr_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_type_test_expr_def(this, result, _) or
      unified_type_test_expr_operator(this, result) or
      unified_type_test_expr_def(this, _, result)
    }
  }

  /** Application of a unary operator, such as `!x` */
  class UnaryExpr extends @unified_unary_expr, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "UnaryExpr" }

    /** Gets the node corresponding to the field `operand`. */
    final F::Expr getOperand() { unified_unary_expr_def(this, result, _) }

    /** Gets the node corresponding to the field `operator`. */
    final F::Operator getOperator() { unified_unary_expr_def(this, _, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_unary_expr_def(this, result, _) or unified_unary_expr_def(this, _, result)
    }
  }

  /** A node kind that has no explicit translation or unsupported classification */
  class UnhandledNode extends @unified_token_unhandled_node, F::Expr, F::Member, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "UnhandledNode" }
  }

  /**
   * A flat, unresolved operator sequence such as `a <+> b <+> c`.
   * Swift's grammar doesn't encode operator precedence, so an operator chain is
   * first parsed as a flat list of operands and operators. The parser front-end
   * resolves this into structured `binary_expr` trees when it knows the
   * operators' precedence (standard-library operators, and operators declared in
   * the same file). When it encounters an operator whose precedence it can't
   * determine (e.g. one imported from another module), it leaves that chain
   * unresolved and emits it here rather than guessing a (possibly wrong)
   * structure. The `element`s alternate operands (`expr`) and infix operators.
   */
  class UnresolvedOperatorSequence extends @unified_unresolved_operator_sequence, F::Expr {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "UnresolvedOperatorSequence" }

    /** Gets the node corresponding to the field `element`. */
    final F::ExprOrOperator getElement(int i) {
      unified_unresolved_operator_sequence_element(this, i, result)
    }

    /** Gets the node corresponding to the field `element`. */
    final F::ExprOrOperator getAnElement() { result = this.getElement(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_unresolved_operator_sequence_element(this, _, result)
    }
  }

  /** A node that we don't yet translate */
  class UnsupportedNode extends @unified_token_unsupported_node, F::Expr, F::Member, F::Token {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "UnsupportedNode" }
  }

  /**
   * A variable declaration or destructuring assignment that introduces new variables.
   * Any occurrence of `var_patterns` in 'pattern' result in fresh bindings that are
   * in scope for the rest of the enclosing block.
   * The initializer is optional (but typically cannot be omitted if combined with a non-trivial pattern).
   * Modifiers should include 'var', 'let', 'const', etc, if they are significant.
   * A grouped declaration like `let x = 1, y = 2` is emitted as a sequence of
   * `variable_declaration`s directly into the enclosing stmt/member slot; every
   * declaration after the first in such a group is tagged with a synthetic
   * `chained_declaration` modifier so the grouping can be recovered downstream.
   */
  class VariableDeclaration extends @unified_variable_declaration, F::Member, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "VariableDeclaration" }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_variable_declaration_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets the node corresponding to the field `pattern`. */
    final F::Expr getPattern() { unified_variable_declaration_def(this, result) }

    /** Gets the node corresponding to the field `type`. */
    final F::Expr getType() { unified_variable_declaration_type(this, result) }

    /** Gets the node corresponding to the field `value`. */
    final F::Expr getValue() { unified_variable_declaration_value(this, result) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_variable_declaration_modifier(this, _, result) or
      unified_variable_declaration_def(this, result) or
      unified_variable_declaration_type(this, result) or
      unified_variable_declaration_value(this, result)
    }
  }

  /** `while condition { body }`. */
  class WhileStmt extends @unified_while_stmt, F::Stmt {
    /** Gets the name of the primary QL class for this element. */
    final override string getAPrimaryQlClass() { result = "WhileStmt" }

    /** Gets the node corresponding to the field `body`. */
    final F::Block getBody() { unified_while_stmt_body(this, result) }

    /** Gets the node corresponding to the field `condition`. */
    final F::Expr getCondition() { unified_while_stmt_def(this, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getModifier(int i) { unified_while_stmt_modifier(this, i, result) }

    /** Gets the node corresponding to the field `modifier`. */
    final F::Modifier getAModifier() { result = this.getModifier(_) }

    /** Gets a field or child node of this node. */
    final override F::AstNode getAFieldOrChild() {
      unified_while_stmt_body(this, result) or
      unified_while_stmt_def(this, result) or
      unified_while_stmt_modifier(this, _, result)
    }
  }

  /** Provides predicates for mapping AST nodes to their named children. */
  module PrintAst {
    /** Gets a child of `node` returned by the member predicate with the given `name`. If the predicate takes an index argument, `i` is bound to that index, otherwise `i` is `-1` (which is never a valid index). */
    F::AstNode getChild(F::AstNode node, string name, int i) {
      result = node.(AccessorDeclaration).getAccessorKind() and i = -1 and name = "getAccessorKind"
      or
      result = node.(AccessorDeclaration).getBody() and i = -1 and name = "getBody"
      or
      result = node.(AccessorDeclaration).getModifier(i) and name = "getModifier"
      or
      result = node.(AccessorDeclaration).getNameNode() and i = -1 and name = "getNameNode"
      or
      result = node.(AccessorDeclaration).getParameter(i) and name = "getParameter"
      or
      result = node.(AccessorDeclaration).getReturnType() and i = -1 and name = "getReturnType"
      or
      result = node.(Argument).getModifier(i) and name = "getModifier"
      or
      result = node.(Argument).getNameNode() and i = -1 and name = "getNameNode"
      or
      result = node.(Argument).getValue() and i = -1 and name = "getValue"
      or
      result = node.(ArrayLiteral).getElement(i) and name = "getElement"
      or
      result = node.(AssociatedTypeDeclaration).getBound() and i = -1 and name = "getBound"
      or
      result = node.(AssociatedTypeDeclaration).getModifier(i) and name = "getModifier"
      or
      result = node.(AssociatedTypeDeclaration).getNameNode() and i = -1 and name = "getNameNode"
      or
      result = node.(BaseType).getModifier(i) and name = "getModifier"
      or
      result = node.(BaseType).getType() and i = -1 and name = "getType"
      or
      result = node.(BinaryExpr).getLeft() and i = -1 and name = "getLeft"
      or
      result = node.(BinaryExpr).getOperator() and i = -1 and name = "getOperator"
      or
      result = node.(BinaryExpr).getRight() and i = -1 and name = "getRight"
      or
      result = node.(Block).getStmt(i) and name = "getStmt"
      or
      result = node.(BoundTypeConstraint).getBound() and i = -1 and name = "getBound"
      or
      result = node.(BoundTypeConstraint).getType() and i = -1 and name = "getType"
      or
      result = node.(BreakExpr).getLabelNameNode() and i = -1 and name = "getLabelNameNode"
      or
      result = node.(BulkImportingPattern).getModifier(i) and name = "getModifier"
      or
      result = node.(CallExpr).getArgument(i) and name = "getArgument"
      or
      result = node.(CallExpr).getCallee() and i = -1 and name = "getCallee"
      or
      result = node.(CallExpr).getModifier(i) and name = "getModifier"
      or
      result = node.(CatchClause).getBody() and i = -1 and name = "getBody"
      or
      result = node.(CatchClause).getModifier(i) and name = "getModifier"
      or
      result = node.(CatchClause).getPattern() and i = -1 and name = "getPattern"
      or
      result = node.(ClassLikeDeclaration).getBaseType(i) and name = "getBaseType"
      or
      result = node.(ClassLikeDeclaration).getExtensionTarget() and
      i = -1 and
      name = "getExtensionTarget"
      or
      result = node.(ClassLikeDeclaration).getMember(i) and name = "getMember"
      or
      result = node.(ClassLikeDeclaration).getModifier(i) and name = "getModifier"
      or
      result = node.(ClassLikeDeclaration).getNameNode() and i = -1 and name = "getNameNode"
      or
      result = node.(ClassLikeDeclaration).getTypeConstraint(i) and name = "getTypeConstraint"
      or
      result = node.(ClassLikeDeclaration).getTypeParameter(i) and name = "getTypeParameter"
      or
      result = node.(ConditionalPattern).getCondition() and i = -1 and name = "getCondition"
      or
      result = node.(ConditionalPattern).getModifier(i) and name = "getModifier"
      or
      result = node.(ConditionalPattern).getPattern() and i = -1 and name = "getPattern"
      or
      result = node.(ConstructorDeclaration).getBody() and i = -1 and name = "getBody"
      or
      result = node.(ConstructorDeclaration).getModifier(i) and name = "getModifier"
      or
      result = node.(ConstructorDeclaration).getNameNode() and i = -1 and name = "getNameNode"
      or
      result = node.(ConstructorDeclaration).getParameter(i) and name = "getParameter"
      or
      result = node.(ContinueExpr).getLabelNameNode() and i = -1 and name = "getLabelNameNode"
      or
      result = node.(DeferStmt).getBody() and i = -1 and name = "getBody"
      or
      result = node.(DestructorDeclaration).getBody() and i = -1 and name = "getBody"
      or
      result = node.(DestructorDeclaration).getModifier(i) and name = "getModifier"
      or
      result = node.(DoWhileStmt).getBody() and i = -1 and name = "getBody"
      or
      result = node.(DoWhileStmt).getCondition() and i = -1 and name = "getCondition"
      or
      result = node.(DoWhileStmt).getModifier(i) and name = "getModifier"
      or
      result = node.(EqualityTypeConstraint).getLeft() and i = -1 and name = "getLeft"
      or
      result = node.(EqualityTypeConstraint).getRight() and i = -1 and name = "getRight"
      or
      result = node.(ExprPattern).getExpr() and i = -1 and name = "getExpr"
      or
      result = node.(ExprPattern).getModifier(i) and name = "getModifier"
      or
      result = node.(ForEachStmt).getBody() and i = -1 and name = "getBody"
      or
      result = node.(ForEachStmt).getGuard() and i = -1 and name = "getGuard"
      or
      result = node.(ForEachStmt).getIterable() and i = -1 and name = "getIterable"
      or
      result = node.(ForEachStmt).getModifier(i) and name = "getModifier"
      or
      result = node.(ForEachStmt).getPattern() and i = -1 and name = "getPattern"
      or
      result = node.(FunctionDeclaration).getBody() and i = -1 and name = "getBody"
      or
      result = node.(FunctionDeclaration).getModifier(i) and name = "getModifier"
      or
      result = node.(FunctionDeclaration).getNameNode() and i = -1 and name = "getNameNode"
      or
      result = node.(FunctionDeclaration).getParameter(i) and name = "getParameter"
      or
      result = node.(FunctionDeclaration).getReturnType() and i = -1 and name = "getReturnType"
      or
      result = node.(FunctionDeclaration).getTypeConstraint(i) and name = "getTypeConstraint"
      or
      result = node.(FunctionDeclaration).getTypeParameter(i) and name = "getTypeParameter"
      or
      result = node.(FunctionExpr).getBody() and i = -1 and name = "getBody"
      or
      result = node.(FunctionExpr).getCaptureDeclaration(i) and name = "getCaptureDeclaration"
      or
      result = node.(FunctionExpr).getModifier(i) and name = "getModifier"
      or
      result = node.(FunctionExpr).getParameter(i) and name = "getParameter"
      or
      result = node.(FunctionExpr).getReturnType() and i = -1 and name = "getReturnType"
      or
      result = node.(GenericTypeExpr).getBase() and i = -1 and name = "getBase"
      or
      result = node.(GenericTypeExpr).getTypeArgument(i) and name = "getTypeArgument"
      or
      result = node.(GuardIfStmt).getCondition() and i = -1 and name = "getCondition"
      or
      result = node.(GuardIfStmt).getElse() and i = -1 and name = "getElse"
      or
      result = node.(IfExpr).getCondition() and i = -1 and name = "getCondition"
      or
      result = node.(IfExpr).getElse() and i = -1 and name = "getElse"
      or
      result = node.(IfExpr).getModifier(i) and name = "getModifier"
      or
      result = node.(IfExpr).getThen() and i = -1 and name = "getThen"
      or
      result = node.(ImportDeclaration).getImportedExpr() and i = -1 and name = "getImportedExpr"
      or
      result = node.(ImportDeclaration).getModifier(i) and name = "getModifier"
      or
      result = node.(ImportDeclaration).getPattern() and i = -1 and name = "getPattern"
      or
      result = node.(InitializerDeclaration).getBody() and i = -1 and name = "getBody"
      or
      result = node.(InitializerDeclaration).getModifier(i) and name = "getModifier"
      or
      result = node.(KeyValuePair).getKey() and i = -1 and name = "getKey"
      or
      result = node.(KeyValuePair).getValue() and i = -1 and name = "getValue"
      or
      result = node.(LabeledStmt).getLabelNameNode() and i = -1 and name = "getLabelNameNode"
      or
      result = node.(LabeledStmt).getStmt() and i = -1 and name = "getStmt"
      or
      result = node.(MacroCallExpr).getArgument(i) and name = "getArgument"
      or
      result = node.(MacroCallExpr).getMacroNameNode() and i = -1 and name = "getMacroNameNode"
      or
      result = node.(MacroCallExpr).getTypeArgument(i) and name = "getTypeArgument"
      or
      result = node.(MapLiteral).getElement(i) and name = "getElement"
      or
      result = node.(MemberAccessExpr).getBase() and i = -1 and name = "getBase"
      or
      result = node.(MemberAccessExpr).getMemberNameNode() and i = -1 and name = "getMemberNameNode"
      or
      result = node.(ModifiedTypeExpr).getModifier(i) and name = "getModifier"
      or
      result = node.(ModifiedTypeExpr).getType() and i = -1 and name = "getType"
      or
      result = node.(NamedPattern).getModifier(i) and name = "getModifier"
      or
      result = node.(NamedPattern).getNameNode() and i = -1 and name = "getNameNode"
      or
      result = node.(NamedPattern).getSubPattern() and i = -1 and name = "getSubPattern"
      or
      result = node.(OperatorSyntaxDeclaration).getFixity() and i = -1 and name = "getFixity"
      or
      result = node.(OperatorSyntaxDeclaration).getModifier(i) and name = "getModifier"
      or
      result = node.(OperatorSyntaxDeclaration).getNameNode() and i = -1 and name = "getNameNode"
      or
      result = node.(OperatorSyntaxDeclaration).getPrecedence() and
      i = -1 and
      name = "getPrecedence"
      or
      result = node.(OrPattern).getModifier(i) and name = "getModifier"
      or
      result = node.(OrPattern).getPattern(i) and name = "getPattern"
      or
      result = node.(Parameter).getDefault() and i = -1 and name = "getDefault"
      or
      result = node.(Parameter).getExternalNameNode() and i = -1 and name = "getExternalNameNode"
      or
      result = node.(Parameter).getModifier(i) and name = "getModifier"
      or
      result = node.(Parameter).getPattern() and i = -1 and name = "getPattern"
      or
      result = node.(Parameter).getType() and i = -1 and name = "getType"
      or
      result = node.(PatternGuardExpr).getPattern() and i = -1 and name = "getPattern"
      or
      result = node.(PatternGuardExpr).getValue() and i = -1 and name = "getValue"
      or
      result = node.(ReturnExpr).getValue() and i = -1 and name = "getValue"
      or
      result = node.(StringInterpolationExpr).getElement(i) and name = "getElement"
      or
      result = node.(StringInterpolationExpr).getModifier(i) and name = "getModifier"
      or
      result = node.(SwitchCase).getBody() and i = -1 and name = "getBody"
      or
      result = node.(SwitchCase).getModifier(i) and name = "getModifier"
      or
      result = node.(SwitchCase).getPattern() and i = -1 and name = "getPattern"
      or
      result = node.(SwitchExpr).getCase(i) and name = "getCase"
      or
      result = node.(SwitchExpr).getModifier(i) and name = "getModifier"
      or
      result = node.(SwitchExpr).getValue() and i = -1 and name = "getValue"
      or
      result = node.(ThrowExpr).getValue() and i = -1 and name = "getValue"
      or
      result = node.(TopLevel).getBody() and i = -1 and name = "getBody"
      or
      result = node.(TryExpr).getBody() and i = -1 and name = "getBody"
      or
      result = node.(TryExpr).getCatchClause(i) and name = "getCatchClause"
      or
      result = node.(TryExpr).getModifier(i) and name = "getModifier"
      or
      result = node.(TupleExpr).getElement(i) and name = "getElement"
      or
      result = node.(TypeAliasDeclaration).getModifier(i) and name = "getModifier"
      or
      result = node.(TypeAliasDeclaration).getNameNode() and i = -1 and name = "getNameNode"
      or
      result = node.(TypeAliasDeclaration).getType() and i = -1 and name = "getType"
      or
      result = node.(TypeAliasDeclaration).getTypeConstraint(i) and name = "getTypeConstraint"
      or
      result = node.(TypeAliasDeclaration).getTypeParameter(i) and name = "getTypeParameter"
      or
      result = node.(TypeCastExpr).getExpr() and i = -1 and name = "getExpr"
      or
      result = node.(TypeCastExpr).getOperator() and i = -1 and name = "getOperator"
      or
      result = node.(TypeCastExpr).getType() and i = -1 and name = "getType"
      or
      result = node.(TypeParameter).getBound() and i = -1 and name = "getBound"
      or
      result = node.(TypeParameter).getModifier(i) and name = "getModifier"
      or
      result = node.(TypeParameter).getNameNode() and i = -1 and name = "getNameNode"
      or
      result = node.(TypeTestExpr).getExpr() and i = -1 and name = "getExpr"
      or
      result = node.(TypeTestExpr).getOperator() and i = -1 and name = "getOperator"
      or
      result = node.(TypeTestExpr).getType() and i = -1 and name = "getType"
      or
      result = node.(UnaryExpr).getOperand() and i = -1 and name = "getOperand"
      or
      result = node.(UnaryExpr).getOperator() and i = -1 and name = "getOperator"
      or
      result = node.(UnresolvedOperatorSequence).getElement(i) and name = "getElement"
      or
      result = node.(VariableDeclaration).getModifier(i) and name = "getModifier"
      or
      result = node.(VariableDeclaration).getPattern() and i = -1 and name = "getPattern"
      or
      result = node.(VariableDeclaration).getType() and i = -1 and name = "getType"
      or
      result = node.(VariableDeclaration).getValue() and i = -1 and name = "getValue"
      or
      result = node.(WhileStmt).getBody() and i = -1 and name = "getBody"
      or
      result = node.(WhileStmt).getCondition() and i = -1 and name = "getCondition"
      or
      result = node.(WhileStmt).getModifier(i) and name = "getModifier"
    }
  }
}

module UnifiedFinal {
  private import FacadeAst::Unified as F
  import F

  final class AstNode = F::AstNode;

  final class Token = F::Token;

  final class TriviaToken = F::TriviaToken;

  final class AccessorDeclaration = F::AccessorDeclaration;

  final class AccessorKind = F::AccessorKind;

  final class Argument = F::Argument;

  final class ArrayLiteral = F::ArrayLiteral;

  final class AssociatedTypeDeclaration = F::AssociatedTypeDeclaration;

  final class BaseType = F::BaseType;

  final class BinaryExpr = F::BinaryExpr;

  final class Block = F::Block;

  final class BooleanLiteral = F::BooleanLiteral;

  final class BoundTypeConstraint = F::BoundTypeConstraint;

  final class BreakExpr = F::BreakExpr;

  final class BuiltinExpr = F::BuiltinExpr;

  final class BulkImportingPattern = F::BulkImportingPattern;

  final class CallExpr = F::CallExpr;

  final class Callable = F::Callable;

  final class CatchClause = F::CatchClause;

  final class ClassLikeDeclaration = F::ClassLikeDeclaration;

  final class ConditionalPattern = F::ConditionalPattern;

  final class ConstructorDeclaration = F::ConstructorDeclaration;

  final class ContinueExpr = F::ContinueExpr;

  final class DeferStmt = F::DeferStmt;

  final class DestructorDeclaration = F::DestructorDeclaration;

  final class DoWhileStmt = F::DoWhileStmt;

  final class EmptyExpr = F::EmptyExpr;

  final class EqualityTypeConstraint = F::EqualityTypeConstraint;

  final class Expr = F::Expr;

  final class ExprOrOperator = F::ExprOrOperator;

  final class ExprPattern = F::ExprPattern;

  final class FallthroughStmt = F::FallthroughStmt;

  final class Fixity = F::Fixity;

  final class FloatLiteral = F::FloatLiteral;

  final class ForEachStmt = F::ForEachStmt;

  final class FunctionDeclaration = F::FunctionDeclaration;

  final class FunctionExpr = F::FunctionExpr;

  final class GenericTypeExpr = F::GenericTypeExpr;

  final class GuardIfStmt = F::GuardIfStmt;

  final class Identifier = F::Identifier;

  final class IfExpr = F::IfExpr;

  final class IgnorePattern = F::IgnorePattern;

  final class ImportDeclaration = F::ImportDeclaration;

  final class InferredTypeExpr = F::InferredTypeExpr;

  final class InfixOperator = F::InfixOperator;

  final class InitializerDeclaration = F::InitializerDeclaration;

  final class IntLiteral = F::IntLiteral;

  final class KeyValuePair = F::KeyValuePair;

  final class LabeledStmt = F::LabeledStmt;

  final class MacroCallExpr = F::MacroCallExpr;

  final class MapLiteral = F::MapLiteral;

  final class Member = F::Member;

  final class MemberAccessExpr = F::MemberAccessExpr;

  final class ModifiedTypeExpr = F::ModifiedTypeExpr;

  final class Modifier = F::Modifier;

  final class NamedPattern = F::NamedPattern;

  final class Operator = F::Operator;

  final class OperatorSyntaxDeclaration = F::OperatorSyntaxDeclaration;

  final class OrPattern = F::OrPattern;

  final class Parameter = F::Parameter;

  final class PatternGuardExpr = F::PatternGuardExpr;

  final class PostfixOperator = F::PostfixOperator;

  final class PrefixOperator = F::PrefixOperator;

  final class RegexLiteral = F::RegexLiteral;

  final class ReturnExpr = F::ReturnExpr;

  final class Stmt = F::Stmt;

  final class StringInterpolationExpr = F::StringInterpolationExpr;

  final class StringLiteral = F::StringLiteral;

  final class SuperExpr = F::SuperExpr;

  final class SwitchCase = F::SwitchCase;

  final class SwitchExpr = F::SwitchExpr;

  final class ThrowExpr = F::ThrowExpr;

  final class TopLevel = F::TopLevel;

  final class TryExpr = F::TryExpr;

  final class TupleExpr = F::TupleExpr;

  final class TypeAliasDeclaration = F::TypeAliasDeclaration;

  final class TypeCastExpr = F::TypeCastExpr;

  final class TypeConstraint = F::TypeConstraint;

  final class TypeParameter = F::TypeParameter;

  final class TypeTestExpr = F::TypeTestExpr;

  final class UnaryExpr = F::UnaryExpr;

  final class UnhandledNode = F::UnhandledNode;

  final class UnresolvedOperatorSequence = F::UnresolvedOperatorSequence;

  final class UnsupportedNode = F::UnsupportedNode;

  final class VariableDeclaration = F::VariableDeclaration;

  final class WhileStmt = F::WhileStmt;
}
