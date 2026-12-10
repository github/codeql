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
  /** Holds if the `i`th node of `bb` defines `v`. */
  cached
  predicate defAt(BasicBlock bb, int i, SsaSourceVariable v) {
    bb.getNode(i).(IR::Instruction).writes(v, _)
  }

  /** Holds if the `i`th node of `bb` reads `v`. */
  cached
  predicate useAt(BasicBlock bb, int i, SsaSourceVariable v) {
    bb.getNode(i).(IR::Instruction).reads(v)
  }

  /** Holds if `v` is a local variable referenced inside a nested function. */
  cached
  predicate isCapturedVariable(SsaSourceVariable v) {
    v.getDeclaringFunction() != CfgImpl::getEnclosingCallable(v.getAReference())
  }

  /** Gets the control-flow root containing `bb`. */
  cached
  ControlFlow::Root getBasicBlockRoot(BasicBlock bb) {
    result = bb.getFirstNode().(ControlFlow::Node).getRoot()
  }

  /**
   * Holds if `v` is a captured variable which is declared in `declFun` and read in `useFun`.
   */
  private predicate readsCapturedVar(FuncDef useFun, SsaSourceVariable v, FuncDef declFun) {
    isCapturedVariable(v) and
    declFun = v.getDeclaringFunction() and
    exists(IR::Instruction u |
      u.reads(pragma[only_bind_into](v)) and
      useFun = pragma[only_bind_out](u).getRoot()
    )
  }

  /** Holds if the `i`th node of `bb` in function `f` is an entry node. */
  private predicate entryNode(FuncDef f, BasicBlock bb, int i) {
    f = getBasicBlockRoot(bb) and
    bb.getNode(i).(ControlFlow::Node).isEntryNode()
  }

  /**
   * Holds if the `i`th node of `bb` in function `f` is a function call.
   */
  private predicate callNode(FuncDef f, BasicBlock bb, int i) {
    f = getBasicBlockRoot(bb) and
    bb.getNode(i).(IR::EvalInstruction).getExpr() instanceof CallExpr
  }

  /**
   * Holds if the `i`th node of basic block `bb` may induce a pseudo-definition for
   * modeling updates to captured variable `v`.
   */
  cached
  predicate mayUpdateCapturedVariable(BasicBlock bb, int i, SsaSourceVariable v) {
    exists(FuncDef capturingContainer, FuncDef declContainer |
      // capture initial value of variable declared in enclosing scope
      readsCapturedVar(capturingContainer, v, declContainer) and
      capturingContainer != declContainer and
      entryNode(capturingContainer, bb, i)
      or
      // re-capture value of variable after a call if it is assigned non-locally
      readsCapturedVar(capturingContainer, v, declContainer) and
      assignedThroughClosure(v) and
      callNode(capturingContainer, bb, i)
    )
  }

  /**
   * Holds if `v` is assigned outside its declaring function.
   */
  cached
  predicate assignedThroughClosure(SsaSourceVariable v) {
    any(IR::Instruction def | def.writes(v, _)).getRoot() != v.getDeclaringFunction()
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
      defAt(bb, i, v) and certain = true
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
      isCapturedVariable(v) and
      exists(FuncDef f |
        f = getBasicBlockRoot(bb) and
        bb.getLastNode().(ControlFlow::Node).isExitNode() and
        i = bb.length() - 1 and
        certain = false
      |
        // The declaring function: captures may be read after calls to closures
        f = v.getDeclaringFunction()
        or
        // Any function that writes `v`: the write may be observed by the
        // declaring function or another closure sharing the same variable
        any(IR::Instruction def | def.writes(v, _)).getRoot() = f
      )
    }

    cached
    predicate ssaCachedStageRevRef() {
      Ssa::ssaCachedStageRevRef1() and DataFlowIntegrationImpl::ssaCachedStageRevRef2()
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
    w = bb.getNode(i) and
    defAt(bb, i, v)
  }

  predicate explicitRead(Expr e, SsaSourceVariable v) { IR::evalExprInstruction(e).reads(v) }
}

module Ssa = Impl::MakeSsa<PublicSsaInput>;

private module DataFlowIntegrationInput implements Impl::DataFlowIntegrationInputSig {
  private import codeql.util.Void

  predicate ssaDefHasSource(Impl::WriteDefinition def) { def instanceof Ssa::SsaExplicitWrite }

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
    DataFlowIntegrationImpl::localFlowStep(v, nodeFrom, nodeTo, isUseStep)
  }
}

/** Gets the control-flow root containing `def`. */
ControlFlow::Root getSsaDefinitionRoot(Ssa::SsaDefinition def) {
  result = getBasicBlockRoot(def.getBasicBlock())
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

cached
private module TempInternal {
  /** Holds if the `i`th node of `bb` writes `rhs` to synthetic temporary `v`. */
  cached
  predicate tempDefAt(BasicBlock bb, int i, IR::TempVariable v, ControlFlow::Node rhs) {
    exists(ControlFlow::Node insn |
      IR::tempWriteNode(insn, v, rhs) and
      insn = bb.getNode(i)
    )
  }

  /** Holds if the `i`th node of `bb` (`read`) reads synthetic temporary `v`. */
  cached
  predicate tempUseAt(BasicBlock bb, int i, IR::TempVariable v, ControlFlow::Node read) {
    IR::tempReadNode(read, v) and
    read = bb.getNode(i)
  }

  private predicate tempEntryNode(FuncDef f, BasicBlock bb, int i) {
    f = getBasicBlockRoot(bb) and
    bb.getNode(i).(ControlFlow::Node).isEntryNode()
  }

  /** SSA input for synthetic temporary variables. */
  cached
  module TempSsaInput implements SsaImplCommon::InputSig<Location, BasicBlock> {
    class SourceVariable = IR::TempVariable;

    cached
    predicate variableWrite(BasicBlock bb, int i, SourceVariable v, boolean certain) {
      (
        tempDefAt(bb, i, v, _)
        or
        // Uninitialized entry definition so conditional/loop `defer`s and
        // `panic`/`recover` paths satisfy SSA dominance without bogus values.
        tempEntryNode(v.getEnclosingFunction(), bb, i)
      ) and
      certain = true
    }

    cached
    predicate variableRead(BasicBlock bb, int i, SourceVariable v, boolean certain) {
      tempUseAt(bb, i, v, _) and certain = true
    }

    cached
    predicate ssaCachedStageRevRef() {
      TempDataFlowIntegrationImpl::ssaCachedStageRevRef2() and
      (TempDataFlowIntegration::localFlowStep(_, _, _, _) implies any()) and
      (tempDefUseStep(_, _) implies any())
    }
  }
}

import TempInternal
private import SsaImplCommon::Make<Location, CfgImpl::Cfg, TempSsaInput> as TempImpl

private module TempDataFlowIntegrationInput implements TempImpl::DataFlowIntegrationInputSig {
  private import codeql.util.Void

  predicate ssaDefHasSource(TempImpl::WriteDefinition def) {
    exists(BasicBlock bb, int i, IR::TempVariable v |
      def.definesAt(v, bb, i) and
      tempDefAt(bb, i, v, _)
    )
  }

  predicate allowFlowIntoUncertainDef(TempImpl::UncertainWriteDefinition def) { none() }

  class GuardValue = Void;

  class Guard extends Void {
    string toString() { none() }

    predicate hasValueBranchEdge(BasicBlock bb1, BasicBlock bb2, GuardValue val) { none() }

    predicate valueControlsBranchEdge(BasicBlock bb1, BasicBlock bb2, GuardValue val) { none() }
  }

  predicate guardDirectlyControlsBlock(Guard guard, BasicBlock bb, GuardValue val) { none() }

  predicate supportBarrierGuardsOnPhiEdges() { none() }

  predicate includeWriteDefsInFlowStep() { none() }
}

private module TempDataFlowIntegrationImpl =
  TempImpl::DataFlowIntegration<TempDataFlowIntegrationInput>;

/** Provides SSA nodes and local flow steps for synthetic temporary variables. */
cached
module TempDataFlowIntegration {
  import TempDataFlowIntegrationImpl

  /**
   * Holds if the value of `v` flows from `nodeFrom` to `nodeTo` in one local SSA step.
   */
  cached
  predicate localFlowStep(IR::TempVariable v, Node nodeFrom, Node nodeTo, boolean isUseStep) {
    TempDataFlowIntegrationImpl::localFlowStep(v, nodeFrom, nodeTo, isUseStep)
  }
}

module TempConsistency = TempImpl::Consistency;

private TempImpl::WriteDefinition getATempOriginWrite(TempImpl::Definition def) {
  result = def
  or
  exists(TempImpl::Definition inp |
    TempImpl::phiHasInputFromBlock(def, inp, _) and
    result = getATempOriginWrite(inp)
  )
}

/**
 * Holds if `rhs` is saved into a synthetic temporary variable and reaches
 * `read` (possibly through phi nodes).
 */
cached
predicate tempDefUseStep(ControlFlow::Node rhs, ControlFlow::Node read) {
  exists(
    IR::TempVariable v, TempImpl::Definition def, TempImpl::WriteDefinition w, BasicBlock bbDef,
    int iDef, BasicBlock bbRead, int iRead
  |
    TempImpl::ssaDefReachesRead(v, def, bbRead, iRead) and
    tempUseAt(bbRead, iRead, v, read) and
    w = getATempOriginWrite(def) and
    w.definesAt(v, bbDef, iDef) and
    tempDefAt(bbDef, iDef, v, rhs)
  )
}

/**
 * Holds if unnamed result read `rr` can be reached along a `panic` path without
 * an explicit `return` assignment and a deferred call in `rr.getFunction()` may
 * recover that panic, leaving the result at its zero value.
 */
predicate unnamedResultMayBeZeroedByRecover(IR::ReadUnnamedResultInstruction rr) {
  exists(DeferStmt d |
    CfgImpl::deferRecoversPanic(d) and
    CfgImpl::getEnclosingCallable(pragma[only_bind_out](d)) = rr.getFunction()
  ) and
  exists(
    IR::TempVariable v, TempImpl::Definition def, TempImpl::WriteDefinition w, BasicBlock bbDef,
    int iDef, BasicBlock bbRead, int iRead
  |
    TempImpl::ssaDefReachesRead(v, def, bbRead, iRead) and
    tempUseAt(bbRead, iRead, v, rr) and
    w = getATempOriginWrite(def) and
    w.definesAt(v, bbDef, iDef) and
    not tempDefAt(bbDef, iDef, v, _)
  )
}

private predicate isClearInstruction(IR::Instruction clearInstr) {
  exists(CallExpr ce |
    ce.getTarget() = Builtin::clear() and
    clearInstr = IR::evalExprInstruction(ce)
  )
}

private predicate tempWriteReachesDefWithoutClear(
  TempImpl::Definition def, IR::Instruction rhs, IR::Instruction clearInstr
) {
  isClearInstruction(clearInstr) and
  getBasicBlockRoot(def.getBasicBlock()) = clearInstr.getRoot() and
  (
    exists(IR::TempVariable v, BasicBlock bbDef, int iDef |
      def.(TempImpl::WriteDefinition).definesAt(v, bbDef, iDef) and
      tempDefAt(bbDef, iDef, v, rhs) and
      not clearInstr.dominatesNode(bbDef.getNode(iDef))
    )
    or
    exists(TempImpl::Definition inp, BasicBlock predBb |
      TempImpl::phiHasInputFromBlock(def, inp, predBb) and
      tempWriteReachesDefWithoutClear(inp, rhs, clearInstr) and
      not clearInstr.getBasicBlock().dominates(predBb)
    )
  )
}

/**
 * Holds if `rhs` is saved into an unnamed result temporary and can reach `rr`
 * along a control-flow path that does not execute `clearInstr`.
 */
predicate tempWriteReachesReadWithoutClear(
  IR::Instruction rhs, IR::ReadUnnamedResultInstruction rr, IR::Instruction clearInstr
) {
  exists(IR::TempVariable v, TempImpl::Definition def, BasicBlock bbRead, int iRead |
    TempImpl::ssaDefReachesRead(v, def, bbRead, iRead) and
    tempUseAt(bbRead, iRead, v, rr) and
    tempWriteReachesDefWithoutClear(def, rhs, clearInstr) and
    not clearInstr.dominatesNode(rr)
  )
}

private predicate ssaWriteReachesDefWithoutClear(
  Impl::Definition def, Impl::Definition writeDef, IR::Instruction clearInstr
) {
  isClearInstruction(clearInstr) and
  getBasicBlockRoot(def.getBasicBlock()) = clearInstr.getRoot() and
  (
    exists(BasicBlock bbDef, int iDef |
      def = writeDef and
      writeDef.(Impl::WriteDefinition).definesAt(_, bbDef, iDef) and
      not clearInstr.dominatesNode(bbDef.getNode(iDef))
    )
    or
    exists(Impl::Definition inp, BasicBlock predBb |
      Impl::phiHasInputFromBlock(def, inp, predBb) and
      ssaWriteReachesDefWithoutClear(inp, writeDef, clearInstr) and
      not clearInstr.getBasicBlock().dominates(predBb)
    )
  )
}

/**
 * Holds if `writeDef` can reach result read `rr` along a control-flow path that
 * does not execute `clearInstr`.
 */
predicate ssaWriteReachesReadWithoutClear(
  Ssa::SsaDefinition writeDef, IR::ReadResultInstruction rr, IR::Instruction clearInstr
) {
  exists(SsaSourceVariable v, Impl::Definition def, BasicBlock bbRead, int iRead |
    Impl::ssaDefReachesRead(v, def, bbRead, iRead) and
    rr = bbRead.getNode(iRead) and
    rr.reads(v) and
    ssaWriteReachesDefWithoutClear(def, writeDef, clearInstr) and
    not clearInstr.dominatesNode(rr)
  )
}
