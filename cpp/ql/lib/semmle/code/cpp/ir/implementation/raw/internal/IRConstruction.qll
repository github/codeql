private import cpp
import semmle.code.cpp.ir.implementation.raw.IR
private import semmle.code.cpp.ir.implementation.internal.OperandTag
private import semmle.code.cpp.ir.implementation.internal.IRFunctionBase
private import semmle.code.cpp.ir.implementation.internal.TInstruction
private import semmle.code.cpp.ir.implementation.internal.TIRVariable
private import semmle.code.cpp.ir.internal.CppType
private import semmle.code.cpp.ir.internal.Overlap
private import semmle.code.cpp.ir.internal.TempVariableTag
private import InstructionTag
private import TranslatedCondition
private import TranslatedElement
private import TranslatedExpr
private import TranslatedCall
private import TranslatedStmt
private import TranslatedFunction
private import TranslatedGlobalVar
private import TranslatedNonStaticDataMember
private import TranslatedInitialization

TranslatedElement getInstructionTranslatedElement(Instruction instruction) {
  instruction = TRawInstruction(result, _)
}

InstructionTag getInstructionTag(Instruction instruction) {
  instruction = TRawInstruction(_, result)
}

/**
 * Provides the portion of the parameterized IR interface that is used to construct the initial
 * "raw" stage of the IR. The other stages of the IR do not expose these predicates.
 */
cached
module Raw {
  class InstructionTag1 = TranslatedElement;

  class InstructionTag2 = InstructionTag;

  cached
  predicate functionHasIR(Function func) { exists(getTranslatedFunction(func)) }

  cached
  predicate varHasIRFunc(Variable var) {
    (
      var instanceof GlobalOrNamespaceVariable
      or
      not var.isFromUninstantiatedTemplate(_) and
      var instanceof StaticInitializedStaticLocalVariable
      or
      not var.isFromUninstantiatedTemplate(_) and
      var instanceof Field
    ) and
    var.hasInitializer() and
    (
      not var.getType().isDeeplyConst()
      or
      var.getInitializer().getExpr() instanceof StringLiteral
    )
  }

  cached
  predicate hasInstruction(TranslatedElement element, InstructionTag tag) {
    element.hasInstruction(_, tag, _)
  }

  cached
  predicate hasUserVariable(Declaration decl, Variable var, CppType type) {
    getTranslatedFunction(decl).hasUserVariable(var, type)
    or
    getTranslatedVarInit(decl).hasUserVariable(var, type)
    or
    getTranslatedFieldInit(decl).hasUserVariable(var, type)
  }

  cached
  predicate hasTempVariable(Declaration decl, Locatable ast, TempVariableTag tag, CppType type) {
    exists(TranslatedElement element |
      element.getAst() = ast and
      decl = element.getFunction() and
      element.hasTempVariable(tag, type)
    )
  }

  cached
  predicate hasStringLiteral(Declaration decl, Locatable ast, CppType type, StringLiteral literal) {
    literal = ast and
    literal.getEnclosingDeclaration() = decl and
    getTypeForPRValue(literal.getType()) = type
  }

  cached
  predicate hasDynamicInitializationFlag(
    Function func, RuntimeInitializedStaticLocalVariable var, CppType type
  ) {
    var.getFunction() = func and
    type = getBoolType()
  }

  cached
  TIRVariable getInstructionVariable(Instruction instruction) {
    exists(TranslatedElement element, InstructionTag tag |
      element = getInstructionTranslatedElement(instruction) and
      tag = getInstructionTag(instruction) and
      (
        result = element.getInstructionVariable(tag) or
        result.(IRStringLiteral).getAst() = element.getInstructionStringLiteral(tag)
      )
    )
  }

  cached
  Field getInstructionField(Instruction instruction) {
    result =
      getInstructionTranslatedElement(instruction)
          .getInstructionField(getInstructionTag(instruction))
  }

  cached
  Declaration getInstructionFunction(Instruction instruction) {
    result =
      getInstructionTranslatedElement(instruction)
          .getInstructionFunction(getInstructionTag(instruction))
  }

  cached
  string getInstructionConstantValue(Instruction instruction) {
    result =
      getInstructionTranslatedElement(instruction)
          .getInstructionConstantValue(getInstructionTag(instruction))
  }

  cached
  int getInstructionIndex(Instruction instruction) {
    result =
      getInstructionTranslatedElement(instruction)
          .getInstructionIndex(getInstructionTag(instruction))
  }

  cached
  BuiltInOperation getInstructionBuiltInOperation(Instruction instruction) {
    result =
      getInstructionTranslatedElement(instruction)
          .getInstructionBuiltInOperation(getInstructionTag(instruction))
  }

  cached
  CppType getInstructionExceptionType(Instruction instruction) {
    result =
      getInstructionTranslatedElement(instruction)
          .getInstructionExceptionType(getInstructionTag(instruction))
  }

  cached
  predicate getInstructionInheritance(Instruction instruction, Class baseClass, Class derivedClass) {
    getInstructionTranslatedElement(instruction)
        .getInstructionInheritance(getInstructionTag(instruction), baseClass, derivedClass)
  }

  cached
  int getInstructionElementSize(Instruction instruction) {
    result =
      getInstructionTranslatedElement(instruction)
          .getInstructionElementSize(getInstructionTag(instruction))
  }

  cached
  predicate needsUnknownOpaqueType(int byteSize) {
    exists(TranslatedElement element | element.needsUnknownOpaqueType(byteSize))
  }

  cached
  Expr getInstructionConvertedResultExpression(Instruction instruction) {
    exists(TranslatedExpr translatedExpr |
      translatedExpr = getTranslatedExpr(result) and
      instruction = translatedExpr.getResult() and
      // Only associate `instruction` with this expression if the translated
      // expression actually produced the instruction; not if it merely
      // forwarded the result of another translated expression.
      instruction = translatedExpr.getInstruction(_)
    )
    or
    // Consider the snippet `if(x) { ... }` where `x` is an integer.
    // In C++ there is a `BoolConversion` conversion on `x` which generates a
    // `CompareNEInstruction` whose `getInstructionConvertedResultExpression`
    // is the `BoolConversion` (by the logic in the disjunct above). Thus,
    // calling `getInstructionUnconvertedResultExpression` on the
    // `CompareNEInstruction` gives `x` in C++ code.
    // However, in C there is no such conversion to return. So instead we have
    // to map the result of `getInstructionConvertedResultExpression` on the
    // `CompareNEInstruction` to `x` manually. This ensures that calling
    // `getInstructionUnconvertedResultExpression` on the `CompareNEInstruction`
    // gives `x` in both the C case and C++ case.
    exists(TranslatedValueCondition translatedValueCondition |
      translatedValueCondition = getTranslatedCondition(result) and
      translatedValueCondition.shouldGenerateCompareNE() and
      instruction = translatedValueCondition.getInstruction(ValueConditionCompareTag())
    )
  }

  cached
  Expr getInstructionUnconvertedResultExpression(Instruction instruction) {
    result = getInstructionConvertedResultExpression(instruction).getUnconverted()
  }

  /**
   * Gets the expression associated with the instruction `instr` that computes
   * the `Convert` instruction on the extent expression of an allocation.
   */
  cached
  Expr getAllocationExtentConvertExpr(Instruction instr) {
    exists(TranslatedNonConstantAllocationSize tas |
      instr = tas.getInstruction(AllocationExtentConvertTag()) and
      result = tas.getExtent().getExpr()
    )
  }

  /**
   * Gets the `ParenthesisExpr` associated with a transparent conversion
   * instruction, if any.
   */
  cached
  ParenthesisExpr getTransparentConversionParenthesisExpr(Instruction instr) {
    exists(TranslatedTransparentConversion ttc |
      result = ttc.getExpr() and
      instr = ttc.getResult()
    )
  }

  /**
   * Holds if `instr` belongs to a `TranslatedCoreExpr` that produces an
   * expression result. This indicates that the instruction represents a
   * definition whose result should be mapped back to the expression.
   */
  cached
  predicate instructionProducesExprResult(Instruction instr) {
    exists(TranslatedCoreExpr tco |
      tco.getInstruction(_) = instr and
      tco.producesExprResult()
    )
  }

  /**
   * Gets the expression associated with a `StoreInstruction` generated
   * by an `TranslatedAssignOperation`.
   */
  cached
  Expr getAssignOperationStoreExpr(StoreInstruction store) {
    exists(TranslatedAssignOperation tao |
      store = tao.getInstruction(AssignmentStoreTag()) and
      result = tao.getExpr()
    )
  }

  /**
   * Gets the expression associated with a `StoreInstruction` generated
   * by an `TranslatedCrementOperation`.
   */
  cached
  Expr getCrementOperationStoreExpr(StoreInstruction store) {
    exists(TranslatedCrementOperation tco |
      store = tco.getInstruction(CrementStoreTag()) and
      result = tco.getExpr()
    )
  }

  /**
   * Holds if `store` is a `StoreInstruction` that defines the temporary
   * `IRVariable` generated as part of the translation of a ternary expression.
   */
  cached
  predicate isConditionalExprTempStore(StoreInstruction store) {
    exists(TranslatedConditionalExpr tce |
      store = tce.getInstruction(ConditionValueFalseStoreTag())
      or
      store = tce.getInstruction(ConditionValueTrueStoreTag())
    )
  }

  /**
   * Gets the `TemporaryObjectExpr` whose temporary object is initialized by
   * `store`.
   */
  cached
  TemporaryObjectExpr getTemporaryObjectInitializationStoreExpr(StoreInstruction store) {
    exists(TranslatedTemporaryObjectExpr ttoe |
      store = ttoe.getInitialization().getInstruction(InitializerStoreTag()) and
      result = ttoe.getExpr()
    )
  }

  /** Gets the instruction that computes the address used to initialize `v`. */
  cached
  Instruction getInitializationTargetAddress(IRVariable v) {
    exists(TranslatedVariableInitialization init |
      init.getIRVariable() = v and
      result = init.getTargetAddress()
    )
  }
}

class TStageInstruction = TRawInstruction or TRawUnreachedInstruction;

predicate hasInstruction(TStageInstruction instr) { any() }

predicate hasModeledMemoryResult(Instruction instruction) { none() }

predicate hasConflatedMemoryResult(Instruction instruction) {
  instruction instanceof AliasedDefinitionInstruction
  or
  instruction.getOpcode() instanceof Opcode::InitializeNonLocal
}

Instruction getRegisterOperandDefinition(Instruction instruction, RegisterOperandTag tag) {
  result =
    getInstructionTranslatedElement(instruction)
        .getInstructionRegisterOperand(getInstructionTag(instruction), tag)
}

Instruction getMemoryOperandDefinition(
  Instruction instruction, MemoryOperandTag tag, Overlap overlap
) {
  none()
}

predicate hasIncompleteSsa(IRFunction f) { none() }

/**
 * Holds if the operand totally overlaps with its definition and consumes the
 * bit range `[startBitOffset, endBitOffset)`.
 */
predicate getUsedInterval(Operand operand, int startBit, int endBit) { none() }

predicate chiOnlyPartiallyUpdatesLocation(ChiInstruction chi) { none() }

/** Gets a non-phi instruction that defines an operand of `instr`. */
private Instruction getNonPhiOperandDef(Instruction instr) {
  result = getRegisterOperandDefinition(instr, _)
  or
  result = getMemoryOperandDefinition(instr, _, _)
}

/**
 * Gets a non-phi instruction that defines an operand of `instr` but only if
 * both `instr` and the result have neighbor on the other side of the edge
 * between them. This is a necessary condition for being in a cycle, and it
 * removes about two thirds of the tuples that would otherwise be in this
 * predicate.
 */
private Instruction getNonPhiOperandDefOfIntermediate(Instruction instr) {
  result = getNonPhiOperandDef(instr) and
  exists(getNonPhiOperandDef(result)) and
  instr = getNonPhiOperandDef(_)
}

/**
 * Holds if `instr` is part of a cycle in the operand graph that doesn't go
 * through a phi instruction and therefore should be impossible.
 *
 * If such cycles are present, either due to a programming error in the IR
 * generation or due to a malformed database, it can cause infinite loops in
 * analyses that assume a cycle-free graph of non-phi operands. Therefore it's
 * better to remove these operands than to leave cycles in the operand graph.
 */
pragma[noopt]
predicate isInCycle(Instruction instr) {
  instr instanceof Instruction and
  getNonPhiOperandDefOfIntermediate+(instr) = instr
}

CppType getInstructionOperandType(Instruction instruction, TypedOperandTag tag) {
  // For all `LoadInstruction`s, the operand type of the `LoadOperand` is the same as
  // the result type of the load.
  tag instanceof LoadOperandTag and
  result = instruction.(LoadInstruction).getResultLanguageType()
  or
  not instruction instanceof LoadInstruction and
  result =
    getInstructionTranslatedElement(instruction)
        .getInstructionMemoryOperandType(getInstructionTag(instruction), tag)
}

Instruction getPhiInstructionBlockStart(PhiInstruction instr) { none() }

Instruction getInstructionSuccessor(Instruction instruction, EdgeKind kind) {
  result =
    getInstructionTranslatedElement(instruction)
        .getInstructionSuccessor(getInstructionTag(instruction), kind)
}

/**
 * Holds if the CFG edge (`sourceElement`, `sourceTag`) ---`kind`-->
 * `targetInstruction` is a back edge under the condition that
 * `requiredAncestor` is an ancestor of `sourceElement`.
 */
private predicate backEdgeCandidate(
  TranslatedElement sourceElement, InstructionTag sourceTag, TranslatedElement requiredAncestor,
  Instruction targetInstruction, EdgeKind kind
) {
  // While loop:
  // Any edge from within the body of the loop to the condition of the loop
  // is a back edge. This includes edges from `continue` and the fall-through
  // edge(s) after the last instruction(s) in the body.
  exists(TranslatedWhileStmt s |
    targetInstruction = s.getFirstConditionInstruction(_) and
    targetInstruction = sourceElement.getInstructionSuccessor(sourceTag, kind) and
    requiredAncestor = s.getBody()
  )
  or
  // Do-while loop:
  // The back edge should be the edge(s) from the condition to the
  // body. This ensures that it's the back edge that will be pruned in a `do
  // { ... } while (0)` statement. Note that all `continue` statements in a
  // do-while loop produce forward edges.
  exists(TranslatedDoStmt s |
    targetInstruction = s.getBody().getFirstInstruction(_) and
    targetInstruction = sourceElement.getInstructionSuccessor(sourceTag, kind) and
    requiredAncestor = s.getCondition()
  )
  or
  // For loop:
  // Any edge from within the body or update of the loop to the condition of
  // the loop is a back edge. When there is no loop update expression, this
  // includes edges from `continue` and the fall-through edge(s) after the
  // last instruction(s) in the body. A for loop may not have a condition, in
  // which case `getFirstConditionInstruction` returns the body instead.
  exists(TranslatedForStmt s |
    targetInstruction = s.getFirstConditionInstruction(_) and
    targetInstruction = sourceElement.getInstructionSuccessor(sourceTag, kind) and
    (
      requiredAncestor = s.getUpdate()
      or
      not exists(s.getUpdate()) and
      requiredAncestor = s.getBody()
    )
  )
  or
  // Range-based for loop:
  // Any edge from within the update of the loop to the condition of
  // the loop is a back edge.
  exists(TranslatedRangeBasedForStmt s |
    targetInstruction = s.getCondition().getFirstInstruction(_) and
    targetInstruction = sourceElement.getInstructionSuccessor(sourceTag, kind) and
    requiredAncestor = s.getUpdate()
  )
}

private predicate jumpSourceHasAncestor(TranslatedElement jumpSource, TranslatedElement ancestor) {
  backEdgeCandidate(jumpSource, _, _, _, _) and
  ancestor = jumpSource
  or
  // For performance, we don't want a fastTC here
  jumpSourceHasAncestor(jumpSource, ancestor.getAChild())
}

Instruction getInstructionBackEdgeSuccessor(Instruction instruction, EdgeKind kind) {
  exists(
    TranslatedElement sourceElement, InstructionTag sourceTag, TranslatedElement requiredAncestor
  |
    backEdgeCandidate(sourceElement, sourceTag, requiredAncestor, result, kind) and
    jumpSourceHasAncestor(sourceElement, requiredAncestor) and
    instruction = sourceElement.getInstruction(sourceTag)
  )
  or
  // Goto statement:
  // As a conservative approximation, any edge out of `goto` is a back edge
  // unless it goes strictly forward in the program text. A `goto` whose
  // source and target are both inside a macro will be seen as having the
  // same location for source and target, so we conservatively assume that
  // such a `goto` creates a back edge.
  exists(TranslatedElement s, GotoStmt goto |
    not isStrictlyForwardGoto(goto) and
    goto = s.getAst() and
    exists(InstructionTag tag |
      result = s.getInstructionSuccessor(tag, kind) and
      instruction = s.getInstruction(tag)
    )
  )
}

/** Holds if `goto` jumps strictly forward in the program text. */
private predicate isStrictlyForwardGoto(GotoStmt goto) {
  goto.getLocation().isBefore(goto.getTarget().getLocation(), _)
}

Locatable getInstructionAst(TStageInstruction instr) {
  result = getInstructionTranslatedElement(instr).getAst()
  or
  exists(IRFunction irFunc |
    instr = TRawUnreachedInstruction(irFunc) and
    result = irFunc.getFunction()
  )
}

CppType getInstructionResultType(TStageInstruction instr) {
  getInstructionTranslatedElement(instr).hasInstruction(_, getInstructionTag(instr), result)
  or
  instr instanceof TRawUnreachedInstruction and
  result = getVoidType()
}

IRType getInstructionResultIRType(Instruction instr) {
  result = instr.getResultLanguageType().getIRType()
}

predicate getInstructionOpcode(Opcode opcode, TStageInstruction instr) {
  getInstructionTranslatedElement(instr).hasInstruction(opcode, getInstructionTag(instr), _)
  or
  instr instanceof TRawUnreachedInstruction and
  opcode instanceof Opcode::Unreached
}

IRFunctionBase getInstructionEnclosingIRFunction(TStageInstruction instr) {
  result.getFunction() = getInstructionTranslatedElement(instr).getFunction()
  or
  instr = TRawUnreachedInstruction(result)
}

Instruction getPrimaryInstructionForSideEffect(SideEffectInstruction instruction) {
  result =
    getInstructionTranslatedElement(instruction)
        .getPrimaryInstructionForSideEffect(getInstructionTag(instruction))
}

predicate hasUnreachedInstruction(IRFunction func) {
  exists(Call c |
    c.getEnclosingFunction() = func.getFunction() and
    any(Options opt).exits(c.getTarget())
  )
}

IRVariable getAnUninitializedGroupVariable(UninitializedGroupInstruction instr) { none() }

import CachedForDebugging

cached
private module CachedForDebugging {
  cached
  string getTempVariableUniqueId(IRTempVariable var) {
    exists(TranslatedElement element |
      var = element.getTempVariable(_) and
      result = element.getId().toString() + ":" + getTempVariableTagId(var.getTag())
    )
  }

  cached
  predicate instructionHasSortKeys(Instruction instruction, int key1, int key2) {
    key1 = getInstructionTranslatedElement(instruction).getId() and
    getInstructionTag(instruction) = tagByRank(key2)
  }

  pragma[nomagic]
  private InstructionTag tagByRank(int key2) {
    result =
      rank[key2](InstructionTag tag, string tagId |
        tagId = getInstructionTagId(tag)
      |
        tag order by tagId
      )
  }

  cached
  string getInstructionUniqueId(Instruction instruction) {
    result =
      getInstructionTranslatedElement(instruction).getId() + ":" +
        getInstructionTagId(getInstructionTag(instruction))
  }
}
