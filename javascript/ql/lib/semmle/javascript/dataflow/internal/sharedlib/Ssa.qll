/**
 * Instantiates the shared SSA library for JavaScript, providing SSA data flow
 * for uncaptured local variables and use-use flow for `this`.
 *
 * JavaScript's old SSA library is still used for early-stage local flow and type inference.
 */
overlay[local?]
module;

private import javascript as js
private import codeql.ssa.Ssa
private import semmle.javascript.internal.BasicBlockInternal as BasicBlockInternal
private import semmle.javascript.dataflow.internal.VariableOrThis

module SsaConfig implements InputSig<js::Location, js::Cfg::BasicBlock> {
  class SourceVariable extends LocalVariableOrThis {
    SourceVariable() { not this.isCaptured() }
  }

  pragma[nomagic]
  private js::EntryBasicBlock getEntryBlock(js::StmtContainer container) {
    result.getContainer() = container
  }

  predicate variableWrite(js::Cfg::BasicBlock bb, int i, SourceVariable v, boolean certain) {
    bb instanceof js::ReachableBasicBlock and
    certain = true and
    (
      bb.defAt(i, v.asLocalVariable(), _)
      or
      // Implicit initialization and function parameters
      bb = getEntryBlock(v.getDeclaringContainer().getFunctionBoundary()) and
      i = -1
    )
  }

  predicate variableRead(js::Cfg::BasicBlock bb, int i, SourceVariable v, boolean certain) {
    bb instanceof js::ReachableBasicBlock and
    certain = true and
    (
      bb.useAt(i, v.asLocalVariable(), _)
      or
      bb.getNode(i).(ThisUse).getBindingContainer() = v.asThisContainer()
    )
  }

  predicate ssaCachedStageRevRef() { DataFlowIntegrationImpl::ssaCachedStageRevRef2() }
}

import Make<js::Location, js::Cfg, SsaConfig>

pragma[nomagic]
js::ControlFlowNode getARead(Definition def) {
  exists(SsaConfig::SourceVariable v, js::Cfg::BasicBlock bb, int i |
    ssaDefReachesRead(v, def, bb, i) and
    SsaConfig::variableRead(bb, i, v, true) and
    bb.getNode(i) = result
  )
}

module SsaDataflowInput implements DataFlowIntegrationInputSig {
  private import codeql.util.Boolean

  predicate ssaDefHasSource(WriteDefinition def) {
    exists(SsaConfig::SourceVariable v, js::Cfg::BasicBlock bb, int i | def.definesAt(v, bb, i) |
      any(js::SsaExplicitDefinition d).definesAt(bb, i, v.asLocalVariable())
      or
      i = -1 and any(js::SsaImplicitInit d).definesAt(bb, _, v.asLocalVariable())
    )
  }

  predicate includeWriteDefsInFlowStep() { none() }

  class GuardValue = Boolean;

  class Guard extends js::ControlFlowNode {
    Guard() { this = any(js::ConditionGuardNode g).getTest() }

    /**
     * Holds if the evaluation of this guard to `branch` corresponds to the edge
     * from `bb1` to `bb2`.
     */
    predicate hasValueBranchEdge(js::Cfg::BasicBlock bb1, js::Cfg::BasicBlock bb2, GuardValue branch) {
      exists(js::ConditionGuardNode g |
        g.getTest() = this and
        bb1 = this.getBasicBlock() and
        bb2 = g.getBasicBlock() and
        branch = g.getOutcome()
      )
    }

    /**
     * Holds if this guard evaluating to `branch` controls the control-flow
     * branch edge from `bb1` to `bb2`. That is, following the edge from
     * `bb1` to `bb2` implies that this guard evaluated to `branch`.
     */
    predicate valueControlsBranchEdge(
      js::Cfg::BasicBlock bb1, js::Cfg::BasicBlock bb2, GuardValue branch
    ) {
      this.hasValueBranchEdge(bb1, bb2, branch)
    }
  }

  overlay[caller?]
  pragma[inline]
  predicate guardDirectlyControlsBlock(Guard guard, js::Cfg::BasicBlock bb, GuardValue branch) {
    exists(js::ConditionGuardNode g |
      g.getTest() = guard and
      g.dominates(bb) and
      branch = g.getOutcome()
    )
  }
}

private module DataFlowIntegrationImpl = DataFlowIntegration<SsaDataflowInput>;

import DataFlowIntegrationImpl
