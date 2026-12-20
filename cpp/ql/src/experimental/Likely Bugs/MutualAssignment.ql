/**
 * @name Redundant reverse assignment
 * @description Copying a value back to the variable it came from may indicate a mistaken assignment.
 * @kind problem
 * @problem.severity recommendation
 * @precision medium
 * @id cpp/mutual-assignment
 * @tags maintainability
 *       reliability
 *       experimental
 */

import cpp

/** Gets the local pointer used to access a field. */
private StackVariable base(PointerFieldAccess f) {
  result = f.getQualifier().(VariableAccess).getTarget() and
  not result.getType().resolveTypedefs().isVolatile() and
  exists(PointerType ptr |
    ptr = result.getType().stripTopLevelSpecifiers() and
    not ptr.getBaseType().resolveTypedefs().isVolatile()
  ) and
  not f.getQualifier().getConversion+() instanceof Cast
}

/** The first copy stores the value of a local in another local or a field. */
private predicate copy(ControlFlowNode first, StackVariable original, VariableAccess read) {
  exists(Initializer init |
    first = init and
    init.getDeclaration() = read.getTarget().(StackVariable) and
    not init.getExpr().getConversion+() instanceof Cast and
    init.getExpr().(VariableAccess).getTarget() = original
  )
  or
  exists(AssignExpr a, VariableAccess dest |
    first = a and
    not a.getRValue().getConversion+() instanceof Cast and
    a.getRValue().(VariableAccess).getTarget() = original and
    dest = a.getLValue() and
    dest.getTarget() = read.getTarget() and
    (
      dest.getTarget() instanceof StackVariable
      or
      base(dest) = base(read) and
      not dest.getTarget() instanceof BitField and
      not dest.getTarget().(Field).getDeclaringType() instanceof Union
    )
  )
}

/** Reject calls and writes that may change either value or the field's base. */
private predicate mayChange(ControlFlowNode n, StackVariable original, VariableAccess read) {
  n instanceof AsmStmt
  or
  n instanceof Call
  or
  n instanceof CrementOperation
  or
  exists(Assignment a | n = a |
    not exists(VariableAccess v |
      v = a.getLValue() and
      v.getTarget() != original and
      v.getTarget() != read.getTarget() and
      not v.getTarget() = base(read) and
      not v.getTarget().getUnspecifiedType() instanceof ReferenceType and
      (
        v.getTarget() instanceof StackVariable
        or
        v instanceof PointerFieldAccess and
        not v.(FieldAccess).getTarget().getDeclaringType() instanceof Union
      )
    )
  )
}

from
  AssignExpr back, VariableAccess read, StackVariable original, ControlFlowNode first,
  BasicBlock block, int i, int j
where
  // A sibling argument can run before the copy back, even if the CFG places it later.
  back = any(ExprStmt stmt).getExpr() and
  original = back.getLValue().(VariableAccess).getTarget() and
  read = back.getRValue() and
  not read.getConversion+() instanceof Cast and
  read.getTarget() != original and
  copy(first, original, read) and
  not original.getType().resolveTypedefs().isVolatile() and
  not read.getTarget().getType().resolveTypedefs().isVolatile() and
  original.getType() = read.getTarget().getType() and
  (
    original.getType().getUnspecifiedType() instanceof IntegralType or
    original.getType().getUnspecifiedType() instanceof PointerType
  ) and
  block.getNode(i) = first and
  block.getNode(j) = back and
  i < j and
  not exists(int k | k in [i + 1 .. j - 1] | mayChange(block.getNode(k), original, read))
select back, "This assignment copies the value of '" + original.getName() + "' back from the $@.",
  first, "earlier copy"
