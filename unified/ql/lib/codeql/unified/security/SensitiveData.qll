/**
 * Provides classes and predicates for identifying sensitive data.
 *
 * 'Sensitive' data is anything that should not be sent in unencrypted form. This library tries to
 * guess where sensitive data may either be stored in a variable or produced by a method.
 */

import unified
import codeql.concepts.internal.SensitiveDataHeuristics
private import codeql.unified.internal.typeinference.TypeInference as TypeInference

/**
 * A data flow node that might contain sensitive data.
 */
cached
abstract class SensitiveData extends DataFlow::Node {
  /**
   * Gets the classification of sensitive data this expression might contain.
   */
  cached
  abstract SensitiveDataClassification getClassification();
}

/**
 * An identifier or member access that might contain sensitive data. This includes a member
 * itself and components of a receiver chain, for example:
 * ```
 * object.password
 * password.value
 * password.getValue()
 * ```
 */
private class SensitiveDataNamedExpr extends SensitiveData {
  SensitiveDataClassification classification;

  SensitiveDataNamedExpr() {
    exists(Expr e |
      e = this.asExpr() and
      (e instanceof IdentifierExpr or e instanceof MemberAccessExpr) and
      HeuristicNames::nameIndicatesSensitiveData(getSimpleNameFromExpr(e), classification)
    )
  }

  override SensitiveDataClassification getClassification() { result = classification }
}

/**
 * A function call that might produce sensitive data.
 */
private class SensitiveDataCall extends SensitiveData {
  SensitiveDataClassification classification;

  SensitiveDataCall() {
    exists(CallExpr call |
      call = this.asExpr() and
      HeuristicNames::nameIndicatesSensitiveData(call.getCalleeName(), classification)
    )
  }

  override SensitiveDataClassification getClassification() { result = classification }
}
