/**
 * @name Suspicious add with sizeof
 * @description Explicitly scaled pointer arithmetic expressions
 *              can cause buffer overflow conditions if the offset is also
 *              implicitly scaled.
 * @kind problem
 * @problem.severity warning
 * @security-severity 8.8
 * @precision high
 * @id cpp/suspicious-add-sizeof
 * @tags security
 *       external/cwe/cwe-468
 */

import cpp
import IncorrectPointerScalingCommon

private predicate isCharSzPtrExpr(Expr e) {
  exists(PointerType pt, Type bt |
    pt = e.getFullyConverted().getUnspecifiedType() and bt = pt.getBaseType()
  |
    bt instanceof CharType or
    bt instanceof VoidType or
    bt.(Enum).hasQualifiedName("std", "byte") or
    bt instanceof ErroneousType // this could be char / void type in a successful compilation
  )
}

from Expr sizeofExpr, Expr e
where
  // If we see an addWithSizeof then we expect the type of
  // the pointer expression to be `char*`, `void*`, or `std::byte*`.
  // Otherwise it is probably a mistake.
  addWithSizeof(e, sizeofExpr, _) and
  not isCharSzPtrExpr(e)
select sizeofExpr,
  "Suspicious sizeof offset in a pointer arithmetic expression. The type of the pointer is $@.",
  e.getFullyConverted().getType() as t, t.toString()
