/** Provides flow through variables captured by Go function literals. */
overlay[local?]
module;

private import go
private import semmle.go.controlflow.ControlFlowGraphImpl
private import semmle.go.dataflow.SsaImpl as SsaImpl
private import codeql.dataflow.VariableCapture as Shared
private import DataFlowPrivate
private import DataFlowUtil

private DefinedType definedFunctionTypeWithMethod(string m, SignatureType mt) {
  result.getUnderlyingType() instanceof SignatureType and
  result.hasMethod(m, mt)
}

private predicate mayHoldCallableValue(CapturedVariable v) {
  v.getType() instanceof TypeParamType
  or
  exists(Type t | t = v.getType().getUnderlyingType() |
    t instanceof SignatureType
    or
    t instanceof InvalidType
    or
    exists(InterfaceType iface | iface = t |
      not exists(iface.getMethodType(_))
      or
      exists(string m, SignatureType mt, DefinedType dt |
        iface.hasMethod(m, mt) and
        dt = definedFunctionTypeWithMethod(m, mt) and
        forall(string m2, SignatureType mt2 | iface.hasMethod(m2, mt2) |
          dt = definedFunctionTypeWithMethod(m2, mt2)
        )
      )
    )
  )
}

private predicate flowInsensitiveInstructionStep(IR::Instruction nodeFrom, IR::Instruction nodeTo) {
  exists(CapturedVariable v, IR::WriteInstruction write |
    mayHoldCallableValue(v) and
    write.writes(v, nodeFrom) and
    nodeTo.reads(v)
  )
}

/**
 * Holds if a captured variable may carry a function value from `nodeFrom` to `nodeTo`.
 * Only used for discovering call targets, not ordinary value flow.
 */
predicate flowInsensitiveStep(Node nodeFrom, Node nodeTo) {
  flowInsensitiveInstructionStep(nodeFrom.asInstruction(), nodeTo.asInstruction())
  or
  flowInsensitiveInstructionStep(IR::initParamInstruction(nodeFrom.asParameter()),
    nodeTo.asInstruction())
}

private ControlFlow::Root immediateEnclosingFunction(FuncLit inner) {
  result = pragma[only_bind_out](CfgImpl::getEnclosingCallable(pragma[only_bind_into](inner))) and
  result instanceof FuncDef
}

private predicate strictlyEnclosesFunctionRec(ControlFlow::Root outer, FuncLit inner) {
  outer = immediateEnclosingFunction(inner)
  or
  strictlyEnclosesFunctionRec(outer, immediateEnclosingFunction(inner))
}

bindingset[outer, inner]
pragma[inline_late]
private predicate strictlyEnclosesFunction(ControlFlow::Root outer, ControlFlow::Root inner) {
  strictlyEnclosesFunctionRec(outer, inner)
}

private predicate closureSsaDef(SsaExplicitWrite write, SsaDefinition def) {
  reachesClosureInstruction(write.getDefinition().getRhs()) and
  def = write
  or
  exists(SsaDefinition prev | closureSsaDef(write, prev) |
    prev = def.(SsaPhiDefinition).getAnInput() or
    prev = def.(SsaUncertainWrite).getPriorDefinition()
  )
}

bindingset[def]
pragma[inline_late]
private predicate ssaDefReachesReadNode(SsaDefinition def, IR::Instruction read) {
  exists(SsaSourceVariable v, BasicBlock bb, int i |
    v = def.getSourceVariable() and
    SsaImpl::ssaDefReachesRead(v, def, bb, i) and
    SsaImpl::useAt(bb, i, v) and
    read = bb.getNode(i)
  )
}

private predicate closureDirectInstructionStep(IR::Instruction nodeFrom, IR::Instruction nodeTo) {
  exists(SsaDefinition def, SsaExplicitWrite write |
    closureSsaDef(write, def) and
    nodeFrom = write.getDefinition().getRhs() and
    ssaDefReachesReadNode(def, nodeTo)
  )
  or
  reachesClosureInstruction(nodeFrom) and
  (
    typeAssertionFlowStep(nodeFrom, nodeTo)
    or
    exists(ConversionExpr conv |
      nodeFrom = IR::evalExprInstruction(conv.getOperand().stripParens()) and
      nodeTo = IR::evalExprInstruction(conv)
    )
    or
    SsaImpl::tempDefUseStep(nodeFrom, nodeTo)
  )
}

private predicate closureCapturedInstructionStep(IR::Instruction nodeFrom, IR::Instruction nodeTo) {
  reachesClosureInstruction(nodeFrom) and
  flowInsensitiveInstructionStep(nodeFrom, nodeTo) and
  strictlyEnclosesFunction(nodeFrom.getRoot(), nodeTo.getRoot())
}

private predicate reachesClosureInstruction(IR::Instruction insn) {
  insn.(IR::EvalInstruction).getExpr() instanceof FuncLit
  or
  closureDirectInstructionStep(_, insn)
  or
  closureCapturedInstructionStep(_, insn)
}

private module CaptureInput implements Shared::InputSig<Location, BasicBlock> {
  class Callable extends ControlFlow::Root {
    predicate isConstructor() { none() }
  }

  Callable basicBlockGetEnclosingCallable(BasicBlock bb) { result = SsaImpl::getBasicBlockRoot(bb) }

  class CapturedVariable extends SsaSourceVariable {
    CapturedVariable() { SsaImpl::isCapturedVariable(this) }

    Callable getCallable() { result = this.getDeclaringFunction() }
  }

  class CapturedParameter extends CapturedVariable instanceof Parameter { }

  class Expr extends IR::Instruction {
    Expr() {
      this.reads(any(CapturedVariable v)) or
      reachesClosureInstruction(this)
    }

    predicate hasCfgNode(BasicBlock bb, int i) { this = bb.getNode(i) }
  }

  class VariableWrite extends IR::WriteInstruction {
    CapturedVariable v;

    VariableWrite() {
      this.writes(v, _) and
      not this instanceof IR::InitParameterInstruction
    }

    CapturedVariable getVariable() { result = v }

    predicate hasCfgNode(BasicBlock bb, int i) { this = bb.getNode(i) }
  }

  class VariableRead extends Expr {
    CapturedVariable v;

    VariableRead() { this.reads(v) }

    CapturedVariable getVariable() { result = v }
  }

  private predicate closureFlowStep(IR::Instruction nodeFrom, IR::Instruction nodeTo) {
    closureDirectInstructionStep(nodeFrom, nodeTo)
    or
    closureCapturedInstructionStep(nodeFrom, nodeTo)
  }

  private predicate closureFlowReaches(ClosureExpr ce, Expr e) {
    closureFlowStep(ce, e)
    or
    exists(Expr mid |
      closureFlowReaches(ce, mid) and
      closureFlowStep(mid, e)
    )
  }

  private predicate escapesCurrentCallable(IR::Instruction insn) {
    reachesClosureInstruction(insn) and
    exists(CapturedVariable v, IR::WriteInstruction write |
      write.writes(v, insn) and
      v.getDeclaringFunction() != insn.getRoot()
    )
  }

  class ClosureExpr extends Expr {
    ClosureExpr() { this.(IR::EvalInstruction).getExpr() instanceof FuncLit }

    predicate hasBody(Callable body) { body = this.(IR::EvalInstruction).getExpr() }

    predicate hasAliasedAccess(Expr e) {
      closureFlowReaches(this, e) and
      (
        not closureFlowStep(e, _)
        or
        escapesCurrentCallable(e)
      )
    }
  }
}

class CapturedVariable = CaptureInput::CapturedVariable;

module Flow = Shared::Flow<Location, CfgImpl::Cfg, CaptureInput>;

private Flow::ClosureNode asClosureNode(Node n) {
  result = n.(CaptureNode).getSynthesizedCaptureNode()
  or
  result.(Flow::ExprNode).getExpr() = n.asInstruction()
  or
  exists(IR::Instruction insn |
    insn = n.(PostUpdateNode).getPreUpdateNode().asInstruction() and
    (
      not DataFlow::insnHasOnlyDeferredPostUpdateNode(insn) or
      insn instanceof IR::DeferReadInstruction
    ) and
    result.(Flow::ExprPostUpdateNode).getExpr() = insn
  )
  or
  result.(Flow::ParameterNode).getParameter() = n.asParameter()
  or
  result.(Flow::ThisParameterNode).getCallable() = n.(CapturedVariablesParameterNode).getFunction()
  or
  exists(IR::WriteInstruction vw |
    vw = pragma[only_bind_out](result.(Flow::VariableWriteSourceNode).getVariableWrite()) and
    vw.getRhs() = n.asInstruction()
  )
}

predicate storeStep(Node nodeFrom, CapturedVariableContent c, Node nodeTo) {
  Flow::storeStep(asClosureNode(nodeFrom), c.getVariable(), asClosureNode(nodeTo))
}

predicate readStep(Node nodeFrom, CapturedVariableContent c, Node nodeTo) {
  Flow::readStep(asClosureNode(nodeFrom), c.getVariable(), asClosureNode(nodeTo))
}

predicate clearsContent(Node n, CapturedVariableContent c) {
  Flow::clearsContent(asClosureNode(n), c.getVariable())
}

predicate localFlowStep(Node nodeFrom, Node nodeTo) {
  Flow::localFlowStep(asClosureNode(nodeFrom), asClosureNode(nodeTo))
}

private predicate deferCaptureSeed(DeferStmt d, IR::Instruction anc, CapturedVariable v) {
  DataFlow::isOnDeferSavedAccessPath(d, anc) and
  DataFlow::insnHasPostUpdateNode(anc) and
  anc.reads(v)
}

private predicate directCaptureWriteAt(CapturedVariable v, BasicBlock bb, int i) {
  exists(CaptureInput::VariableWrite vw |
    vw.writes(v, _) and
    vw.hasCfgNode(bb, i)
  )
}

private predicate deferSeedReachesBlockStart(
  DeferStmt d, IR::Instruction anc, CapturedVariable v, BasicBlock bb
) {
  exists(BasicBlock startBb, int startIdx |
    deferCaptureSeed(d, anc, v) and
    anc = startBb.getNode(startIdx) and
    not exists(int writeIdx |
      writeIdx > startIdx and
      directCaptureWriteAt(v, startBb, writeIdx)
    ) and
    bb = startBb.getASuccessor()
  )
  or
  exists(BasicBlock pred |
    deferSeedReachesBlockStart(d, anc, v, pred) and
    not directCaptureWriteAt(v, pred, _) and
    bb = pred.getASuccessor()
  )
}

private predicate deferSeedReachesDeferCallWithoutWrite(
  DeferStmt d, IR::Instruction anc, CapturedVariable v
) {
  exists(IR::Instruction deferCall | deferCall = IR::evalExprInstruction(d.getCall()) |
    exists(BasicBlock bb, int startIdx, int endIdx |
      deferCaptureSeed(d, anc, v) and
      anc = bb.getNode(startIdx) and
      deferCall = bb.getNode(endIdx) and
      endIdx > startIdx and
      not exists(int writeIdx |
        writeIdx > startIdx and
        writeIdx < endIdx and
        directCaptureWriteAt(v, bb, writeIdx)
      )
    )
    or
    exists(BasicBlock bb, int endIdx |
      deferSeedReachesBlockStart(d, anc, v, bb) and
      deferCall = bb.getNode(endIdx) and
      not exists(int writeIdx |
        writeIdx < endIdx and
        directCaptureWriteAt(v, bb, writeIdx)
      )
    )
  )
}

/**
 * Holds if `target` is a synthesized capture-store target for captured variable
 * `v` at `laterRead`, and `anc` on `d`'s saved access path updates `v` without
 * `v` being overwritten before `d` runs (unless `inPlace` holds, in which case
 * `d` mutates `v` in place).
 */
pragma[inline]
predicate deferredPostUpdateReachesCaptureNode(
  DeferStmt d, IR::Instruction anc, boolean inPlace, IR::Instruction laterRead,
  Flow::SynthesizedCaptureNode target
) {
  exists(CapturedVariable v, Flow::ExprNode closureNode |
    deferCaptureSeed(d, anc, v) and
    closureNode.getExpr() = laterRead and
    Flow::storeStep(target, v, closureNode)
  |
    inPlace = true
    or
    inPlace = false and
    deferSeedReachesDeferCallWithoutWrite(d, anc, v)
  )
}

/**
 * Holds if `laterRead` is a named `ReadResultInstruction` reading captured
 * variable `v`, and `anc` on `d`'s saved access path updates `v` without `v`
 * being overwritten before `d` runs.
 */
predicate deferredPostUpdateReachesCapturedResultRead(
  DeferStmt d, IR::Instruction anc, IR::Instruction laterRead
) {
  exists(CapturedVariable v |
    deferCaptureSeed(d, anc, v) and
    laterRead instanceof IR::ReadResultInstruction and
    laterRead.reads(v) and
    deferSeedReachesDeferCallWithoutWrite(d, anc, v)
  )
}
