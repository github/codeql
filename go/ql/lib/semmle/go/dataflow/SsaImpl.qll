/**
 * INTERNAL: Analyses should use module `SSA` instead.
 *
 * Provides predicates for constructing an SSA representation for functions.
 */
overlay[local]
module;

import go
private import codeql.ssa.Ssa as SsaImplCommon
private import semmle.go.controlflow.BasicBlocks as BasicBlocks
private import semmle.go.controlflow.ControlFlowGraphImpl

private class BasicBlock = BasicBlocks::BasicBlock;

cached
private module Internal {
  cached
  newtype TSsaSourceVariable =
    MkLocalVar(LocalVariable v) { not v.getScope() instanceof FileScope } or
    MkTempVar(IR::TempVariable v)

  /** Holds if the `i`th node of `bb` defines local variable `v`. */
  cached
  predicate localDefAt(BasicBlock bb, int i, LocalVariable v) {
    not v.getScope() instanceof FileScope and
    bb.getNode(i).(IR::Instruction).writes(v, _)
  }

  /** Holds if the `i`th node of `bb` writes `rhs` to synthetic temporary `v`. */
  cached
  predicate tempDefAt(BasicBlock bb, int i, IR::TempVariable v, ControlFlow::Node rhs) {
    exists(ControlFlow::Node insn |
      IR::tempWriteNode(insn, v, rhs) and
      insn = bb.getNode(i)
    )
  }

  /** Holds if the `i`th node of `bb` defines `v`. */
  cached
  predicate defAt(BasicBlock bb, int i, SsaSourceVariable v) {
    exists(LocalVariable lv | v = MkLocalVar(lv) and localDefAt(bb, i, lv))
    or
    exists(IR::TempVariable tv | v = MkTempVar(tv) and tempDefAt(bb, i, tv, _))
  }

  /** Holds if the `i`th node of `bb` reads `v`. */
  cached
  predicate useAt(BasicBlock bb, int i, SsaSourceVariable v) {
    exists(LocalVariable lv |
      v = MkLocalVar(lv) and
      bb.getNode(i).(IR::Instruction).reads(lv)
    )
    or
    exists(IR::TempVariable tv, ControlFlow::Node read |
      v = MkTempVar(tv) and
      IR::tempReadNode(read, tv) and
      read = bb.getNode(i)
    )
  }

  /**
   * Holds if `v` is a captured variable which is declared in `declFun` and read in `useFun`.
   */
  private predicate readsCapturedVar(FuncDef useFun, LocalVariable v, FuncDef declFun) {
    not v.getScope() instanceof FileScope and
    declFun = v.getDeclaringFunction() and
    useFun = any(IR::Instruction u | u.reads(v)).getRoot() and
    v.isCaptured()
  }

  /** Holds if the `i`th node of `bb` in function `f` is an entry node. */
  private predicate entryNode(FuncDef f, BasicBlock bb, int i) {
    f = bb.getScope() and
    bb.getNode(i).(ControlFlow::Node).isEntryNode()
  }

  /**
   * Holds if the `i`th node of `bb` in function `f` is a function call.
   */
  private predicate callNode(FuncDef f, BasicBlock bb, int i) {
    f = bb.getScope() and
    bb.getNode(i).(IR::EvalInstruction).getExpr() instanceof CallExpr
  }

  /**
   * Holds if the `i`th node of basic block `bb` may induce a pseudo-definition for
   * modeling updates to captured variable `v`.
   */
  cached
  predicate mayUpdateCapturedVariable(BasicBlock bb, int i, SsaSourceVariable v) {
    exists(LocalVariable lv, FuncDef capturingContainer, FuncDef declContainer |
      v = MkLocalVar(lv)
    |
      // capture initial value of variable declared in enclosing scope
      readsCapturedVar(capturingContainer, lv, declContainer) and
      capturingContainer != declContainer and
      entryNode(capturingContainer, bb, i)
      or
      // re-capture value of variable after a call if it is assigned non-locally
      readsCapturedVar(capturingContainer, lv, declContainer) and
      assignedThroughClosure(v) and
      callNode(capturingContainer, bb, i)
    )
  }

  /**
   * Holds if `v` is assigned outside its declaring function.
   */
  cached
  predicate assignedThroughClosure(SsaSourceVariable v) {
    exists(LocalVariable lv |
      v = MkLocalVar(lv) and
      any(IR::Instruction def | def.writes(lv, _)).getRoot() != lv.getDeclaringFunction()
    )
  }

  /** SSA input. */
  cached
  module SsaInput implements SsaImplCommon::InputSig<Location, BasicBlock> {
    class SourceVariable = SsaSourceVariable;

    /**
     * Holds if the `i`th node of basic block `bb` is a (potential) write to source
     * variable `v`. The Boolean `certain` indicates whether the write is certain.
     *
     * Certain writes are explicit definitions; uncertain writes are captures.
     */
    cached
    predicate variableWrite(BasicBlock bb, int i, SourceVariable v, boolean certain) {
      (
        defAt(bb, i, v)
        or
        // Uninitialized entry definition so conditional/loop `defer`s and
        // `panic`/`recover` paths satisfy SSA dominance without bogus values.
        exists(IR::TempVariable tv |
          v = MkTempVar(tv) and
          entryNode(tv.getEnclosingFunction(), bb, i)
        )
      ) and
      certain = true
      or
      mayUpdateCapturedVariable(bb, i, v) and certain = false
    }

    /**
     * Holds if the `i`th node of basic block `bb` reads source variable `v`.
     *
     * We add a synthetic uncertain read at the exit node of every function
     * that references a captured variable `v`. This ensures that definitions
     * of captured variables are included in the SSA graph even when the
     * variable is not locally read in that function scope (but may be read
     * by another function sharing the same closure).
     */
    cached
    predicate variableRead(BasicBlock bb, int i, SourceVariable v, boolean certain) {
      useAt(bb, i, v) and certain = true
      or
      exists(LocalVariable lv, FuncDef f |
        v = MkLocalVar(lv) and
        lv.isCaptured() and
        f = bb.getScope() and
        bb.getLastNode().(ControlFlow::Node).isExitNode() and
        i = bb.length() - 1 and
        certain = false
      |
        // The declaring function: captures may be read after calls to closures
        f = lv.getDeclaringFunction()
        or
        // Any function that writes `lv`: the write may be observed by the
        // declaring function or another closure sharing the same variable
        any(IR::Instruction def | def.writes(lv, _)).getRoot() = f
      )
    }

    cached
    predicate ssaCachedStageRevRef() {
      SsaImpl2::ssaCachedStageRevRef1() and
      DataFlowIntegrationImpl::ssaCachedStageRevRef2() and
      (DataFlowIntegration::localFlowStep(_, _, _, _) implies any()) and
      (firstUse(_, _) implies any()) and
      (adjacentUseUse(_, _) implies any()) and
      (tempDefUseStep(_, _) implies any())
    }
  }
}

import Internal
import SsaImplCommon::Make<Location, CfgImpl::Cfg, SsaInput> as Impl

private module PublicSsaInput implements Impl::SsaInputSig {
  private import go as G

  class Expr = G::Expr;

  class Parameter = G::Parameter;

  class VariableWrite extends IR::WriteInstruction {
    Expr asExpr() { none() }

    Expr getValue() { result = this.getRhs().(IR::EvalInstruction).getExpr() }

    predicate isParameterInit(Parameter p) { this = IR::initParamInstruction(p) }
  }

  predicate explicitWrite(VariableWrite w, BasicBlock bb, int i, SsaSourceVariable v) {
    exists(LocalVariable lv |
      v = MkLocalVar(lv) and
      w = bb.getNode(i) and
      localDefAt(bb, i, lv)
    )
  }

  predicate explicitRead(Expr e, SsaSourceVariable v) {
    IR::evalExprInstruction(e).reads(v.asLocalVariable())
  }
}

module SsaImpl2 = Impl::MakeSsa<PublicSsaInput>;

module Ssa = SsaImpl2::Ssa;

private module DataFlowIntegrationInput implements Impl::DataFlowIntegrationInputSig {
  private import codeql.util.Void

  predicate ssaDefHasSource(Impl::WriteDefinition def) {
    def instanceof Ssa::SsaExplicitWrite
    or
    exists(BasicBlock bb, int i, IR::TempVariable tv |
      def.definesAt(MkTempVar(tv), bb, i) and
      tempDefAt(bb, i, tv, _)
    )
  }

  predicate allowFlowIntoUncertainDef(Impl::UncertainWriteDefinition def) { any() }

  // Keep Go's field-sensitive barrier guards rather than adding definition-level barriers.
  class GuardValue = Void;

  class Guard extends Void {
    string toString() { none() }

    predicate hasValueBranchEdge(BasicBlock bb1, BasicBlock bb2, GuardValue val) { none() }

    predicate valueControlsBranchEdge(BasicBlock bb1, BasicBlock bb2, GuardValue val) { none() }
  }

  predicate guardDirectlyControlsBlock(Guard guard, BasicBlock bb, GuardValue val) { none() }

  predicate supportBarrierGuardsOnPhiEdges() { none() }
}

private module DataFlowIntegrationImpl = Impl::DataFlowIntegration<DataFlowIntegrationInput>;

/**
 * Holds if `def` is the synthetic uninitialized entry write of a
 * `TempVariable`, added only to satisfy SSA dominance.
 */
private predicate isUninitTempEntryDef(Impl::Definition def) {
  def instanceof Impl::WriteDefinition and
  exists(BasicBlock bb, int i, IR::TempVariable tv |
    def.definesAt(MkTempVar(tv), bb, i) and
    not tempDefAt(bb, i, tv, _)
  )
}

/** Provides shared SSA nodes and local flow steps for Go data-flow analysis. */
cached
module DataFlowIntegration {
  import DataFlowIntegrationImpl

  /**
   * Holds if the value of `v` flows from `nodeFrom` to `nodeTo` in one local SSA step.
   *
   * `isUseStep` is `true` when `nodeFrom` is a (post-update) read node and
   * `nodeTo` is a read node or phi (read) node.
   */
  cached
  predicate localFlowStep(SsaSourceVariable v, Node nodeFrom, Node nodeTo, boolean isUseStep) {
    DataFlowIntegrationImpl::localFlowStep(v, nodeFrom, nodeTo, isUseStep) and
    // Synthetic `TempVariable` entry writes exist only to satisfy SSA dominance on
    // static CFG paths where a conditional/loop `defer` was not registered or an
    // unrecovered panic unwinds before `return`; they carry no runtime value.
    // Drop their outgoing flow steps here (rather than omitting `MkSsaNode`) so
    // every `SsaDefinition` keeps a unique `DataFlow::SsaNode` while sourceless
    // placeholder roots do not pollute backward `localFlow` walks or virtual dispatch.
    not isUninitTempEntryDef(nodeFrom.(SsaDefinitionNode).getDefinition())
  }
}

/** Gets the control-flow root containing `def`. */
ControlFlow::Root getSsaDefinitionRoot(Ssa::SsaDefinition def) {
  result = def.getBasicBlock().getScope()
}

final class Definition = Impl::Definition;

final class WriteDefinition = Impl::WriteDefinition;

final class UncertainWriteDefinition = Impl::UncertainWriteDefinition;

final class PhiNode = Impl::PhiNode;

module Consistency = Impl::Consistency;

/**
 * Holds if the SSA definition of `v` at `def` reaches a read at index `i` in
 * basic block `bb`.
 */
predicate ssaDefReachesRead(SsaSourceVariable v, Definition def, BasicBlock bb, int i) {
  Impl::ssaDefReachesRead(v, def, bb, i)
}

/**
 * Gets an SSA definition read by control-flow node `insn`.
 */
bindingset[insn]
pragma[inline_late]
Definition insnReadsSsaDef(ControlFlow::Node insn) {
  exists(SsaSourceVariable v, BasicBlock bb, int i |
    Impl::ssaDefReachesRead(v, result, bb, i) and
    useAt(bb, i, v) and
    insn = bb.getNode(i)
  )
}

/**
 * Gets a control-flow node that reads SSA definition `def`.
 */
bindingset[def]
pragma[inline_late]
ControlFlow::Node getAReadOfSsaDef(Definition def) {
  exists(SsaSourceVariable v, BasicBlock bb, int i |
    Impl::ssaDefReachesRead(v, def, bb, i) and
    useAt(bb, i, v) and
    result = bb.getNode(i)
  )
}

/**
 * Holds if the SSA definition of `v` at `def` reaches the end of basic block `bb`.
 */
predicate ssaDefReachesEndOfBlock(BasicBlock bb, Definition def, SsaSourceVariable v) {
  Impl::ssaDefReachesEndOfBlock(bb, def, v)
}

/**
 * Holds if `inp` is an input to the phi node `phi` along the edge originating in `bb`.
 */
predicate phiHasInputFromBlock(PhiNode phi, Definition inp, BasicBlock bb) {
  Impl::phiHasInputFromBlock(phi, inp, bb)
}

/**
 * NB: This predicate should be cached.
 *
 * Holds if `def` reaches the first use `use` without going through any other use,
 * but possibly through phi nodes.
 */
cached
predicate firstUse(Definition def, IR::Instruction use) {
  exists(BasicBlock bb, int i |
    Impl::firstUse(def, bb, i, _) and
    use = bb.getNode(i)
  )
}

/**
 * NB: This predicate should be cached.
 *
 * Holds if `use1` and `use2` form an adjacent use-use-pair of the same SSA
 * variable, that is, the value read in `use1` can reach `use2` without passing
 * through any other use or any SSA definition of the variable except for phi nodes
 * and uncertain implicit updates.
 */
cached
predicate adjacentUseUse(IR::Instruction use1, IR::Instruction use2) {
  exists(BasicBlock bb1, int i1, BasicBlock bb2, int i2 |
    Impl::adjacentUseUse(bb1, i1, bb2, i2, _, _) and
    use1 = bb1.getNode(i1) and
    use2 = bb2.getNode(i2)
  )
}

/**
 * Holds if `rhs` is saved into a synthetic temporary variable and reaches
 * `read` (possibly through phi nodes).
 */
cached
predicate tempDefUseStep(ControlFlow::Node rhs, ControlFlow::Node read) {
  exists(
    IR::TempVariable tv, Ssa::SsaDefinition def, Ssa::SsaDefinition ult, BasicBlock bbDef, int iDef,
    BasicBlock bbRead, int iRead
  |
    Impl::ssaDefReachesRead(MkTempVar(tv), def, bbRead, iRead) and
    useAt(bbRead, iRead, MkTempVar(tv)) and
    read = bbRead.getNode(iRead) and
    ult = def.getAnUltimateDefinition() and
    ult.definesAt(MkTempVar(tv), bbDef, iDef) and
    tempDefAt(bbDef, iDef, tv, rhs)
  )
}

/**
 * Holds if `rr` may read the zero value of its unnamed result slot along a
 * path where a panic occurs before `return` and is recovered by a `defer`.
 */
predicate unnamedResultMayBeZeroedByRecover(IR::ReadUnnamedResultInstruction rr) {
  exists(DeferStmt d |
    CfgImpl::deferRecoversPanic(d) and
    CfgImpl::getEnclosingCallable(pragma[only_bind_out](d)) = rr.getFunction()
  ) and
  isUninitTempEntryDef(insnReadsSsaDef(rr).(Ssa::SsaDefinition).getAnUltimateDefinition())
}
