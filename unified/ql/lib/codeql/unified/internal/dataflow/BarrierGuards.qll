/**
 * Provides Barrier Guard modules for computing barrier nodes from guard checks.
 */

private import unified
private import codeql.util.Unit
private import codeql.unified.internal.controlflow.Guards
private import codeql.unified.internal.dataflow.LocalSsa
private import codeql.unified.internal.dataflow.DataFlowNode

/**
 * Holds if the guard `g` validates the expression `e` upon evaluating to `gv`.
 *
 * The expression `e` is expected to be a syntactic part of the guard `g`.
 * For example, the guard `g` might be a call `isSafe(x)` and the expression `e`
 * the argument `x`.
 */
signature predicate guardChecksSig(Guard g, Expr e, GuardValue gv);

/**
 * Provides a set of barrier nodes for a guard that validates an expression.
 *
 * This is expected to be used in `isBarrier`/`isSanitizer` definitions
 * in data flow and taint tracking.
 */
module BarrierGuard<guardChecksSig/3 guardChecks> {
  private predicate guardChecksWithWrappers(
    Guard g, LocalSsaOutput::Definition def, GuardValue val, Unit state
  ) {
    Guards_v1::ValidationWrapper<guardChecks/3>::guardChecksDef(g, def, val) and
    exists(state)
  }

  /** Gets a node that is safely guarded by the given guard check. */
  Node getABarrierNode() {
    result =
      getNodeFromLocalSsaNode(LocalSsaDataFlowOutput::SsaBarrierGuardWithState<Unit, guardChecksWithWrappers/4>::getABarrierNode(_))
  }
}

bindingset[this]
private signature class ParamSig;

private module WithParam<ParamSig P> {
  /**
   * Holds if the guard `g` validates the expression `e` upon evaluating to `gv`.
   *
   * The expression `e` is expected to be a syntactic part of the guard `g`.
   * For example, the guard `g` might be a call `isSafe(x)` and the expression `e`
   * the argument `x`.
   */
  signature predicate guardChecksSig(Guard g, Expr e, GuardValue gv, P param);
}

/**
 * Provides a set of barrier nodes for a guard that validates an expression.
 *
 * This is expected to be used in `isBarrier`/`isSanitizer` definitions
 * in data flow and taint tracking.
 */
module ParameterizedBarrierGuard<ParamSig P, WithParam<P>::guardChecksSig/4 guardChecks> {
  private predicate guardChecksWithWrappers(
    Guard g, LocalSsaOutput::Definition def, GuardValue val, P param
  ) {
    Guards_v1::ParameterizedValidationWrapper<P, guardChecks/4>::guardChecksDef(g, def, val, param)
  }

  /** Gets a node that is safely guarded by the given guard check. */
  Node getABarrierNode(P param) {
    result =
      getNodeFromLocalSsaNode(LocalSsaDataFlowOutput::SsaBarrierGuardWithState<P, guardChecksWithWrappers/4>::getABarrierNode(param))
  }
}
