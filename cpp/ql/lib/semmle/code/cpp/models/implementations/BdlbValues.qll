/**
 * Models contained values, copying, assignment, and scalar emplacement in BDE wrappers.
 * `NullableValue` inherits `operator*` and `operator->` from optional; those
 * declarations belong to the separate optional models, not to this module.
 */

private import cpp
private import semmle.code.cpp.dataflow.ExternalFlow as ExternalFlow
private import semmle.code.cpp.models.implementations.internal.ValueWrapper
private import semmle.code.cpp.dataflow.internal.FlowSummaryImpl as CppSummary
private import semmle.code.cpp.ir.dataflow.internal.DataFlowImplSpecific::CppDataFlow as CppDataFlow
private import codeql.dataflow.internal.FlowSummaryImpl as FlowSummary

private module Native = FlowSummary::Make<Location, CppDataFlow, CppSummary::Input>;

private import Native::Private
private import Native::Public

/** Gets the unqualified type referred to by reference type `t`. */
private Type getReferencedType(Type t) {
  result = t.getUnspecifiedType().(ReferenceType).getBaseType().getUnspecifiedType()
}

private SummaryComponentStack arg(int index, int depth) {
  result = SummaryComponentStack::argument(CppDataFlow::TIndirectionPosition(index, depth))
}

private SummaryComponentStack returned(int depth) {
  result =
    SummaryComponentStack::return(any(CppDataFlow::ReturnKind rk |
        rk.isNormalReturn() and rk.getIndirectionIndex() = depth
      ))
}

private SummaryComponent element(int depth) {
  exists(CppDataFlow::ElementContent c | c.getIndirectionIndex() = depth |
    result = SummaryComponent::content(c)
  )
}

/** Only the receiver, source argument and returned wrapper can carry wrapper contents. */
private class WrapperElementStack extends RequiredSummaryComponentStack {
  override predicate required(SummaryComponent head, SummaryComponentStack tail) {
    head = element(_) and tail = [arg(-1, 1), arg(0, 1), returned(1)]
  }
}

private SummaryComponentStack contents(SummaryComponentStack wrapper, int depth) {
  result = SummaryComponentStack::push(element(depth), wrapper)
}

private SummaryComponentStack stored(int depth) { result = contents(arg(-1, 1), depth) }

/** The first indirection is the storedReference YAML rule. */
private predicate writesIndirectContents(SummaryComponentStack input, SummaryComponentStack output) {
  exists(int depth | depth > 1 | input = returned(depth) and output = stored(depth))
}

abstract private class BdeCallable extends SummarizedCallableImpl {
  bindingset[this]
  BdeCallable() { any() }

  abstract predicate flow(
    SummaryComponentStack input, SummaryComponentStack output, boolean preservesValue
  );

  final override predicate propagatesFlow(
    SummaryComponentStack input, SummaryComponentStack output, boolean preservesValue,
    Provenance provenance, boolean isExact, string model
  ) {
    this.flow(input, output, preservesValue) and
    provenance = "manual" and
    isExact = true and
    model = ""
  }
}

/** A value-preserving flow shared by BDE methods matching the same type constraints. */
extensible private predicate bdeValueFlowModel(string kind, string input, string output);

/**
 * C++ dispatch checks the string-based summary when a function has a body. Select one
 * first-level YAML flow for each modeled overload so the typed summary also applies.
 */
private class BdeCallableAdapter extends SummarizedCallable instanceof BdeCallable {
  override predicate propagatesFlow(
    string input, string output, boolean preservesValue, Provenance provenance, boolean isExact,
    string model
  ) {
    exists(string kind |
      kind = "storedReference" and
      this.hasName(["makeValue", "makeValueInplace", "createInPlace"])
      or
      kind = "receiverReference" and this.hasName("assign")
      or
      kind = "copyContents" and this instanceof WrapperCopy
    |
      bdeValueFlowModel(kind, input, output)
    ) and
    preservesValue = true and
    provenance = "manual" and
    isExact = true and
    model = ""
  }
}

/** The deprecated pointer overload of `valueOr` has the same semantics as `addressOr`. */
private class PointerValueOr extends SummarizedCallable {
  PointerValueOr() {
    this.hasQualifiedName("BloombergLP::bdlb", "NullableValue", "valueOr") and
    this.getParameter(0).getUnspecifiedType() instanceof PointerType
  }

  override predicate propagatesFlow(
    string input, string output, boolean preservesValue, Provenance provenance, boolean isExact,
    string model
  ) {
    ExternalFlow::summaryModel("BloombergLP::bdlb", "NullableValue", false, "addressOr", "", "",
      input, output, "value", "manual", model) and
    preservesValue = true and
    provenance = "manual" and
    isExact = true
  }
}

/** Assignments preserve aggregate fields when the input has the stored type. */
private class WrapperAssignment extends BdeCallable {
  Type inputType;
  Type storedType;
  boolean nullable;

  WrapperAssignment() {
    this.getNumberOfParameters() = 1 and
    inputType = getReferencedType(this.getParameter(0).getType()) and
    (
      this.hasName("makeValue") and
      this.getDeclaringType().hasQualifiedName("BloombergLP::bdlb", "NullableValue") and
      nullable = true and
      storedType = getReferencedType(this.getType())
      or
      this.hasName("assign") and
      this.getDeclaringType().hasQualifiedName("BloombergLP::bdlb", "VariantImp") and
      nullable = false and
      storedType = inputType
    ) and
    noUserDefinedConversion(inputType, storedType)
  }

  override predicate flow(
    SummaryComponentStack input, SummaryComponentStack output, boolean preservesValue
  ) {
    exists(int depth |
      input = arg(0, depth) and
      (
        output = stored(depth)
        or
        nullable = true and output = returned(depth)
      ) and
      exists(element(depth)) and
      preservesValue = preservesConvertedValue(inputType, storedType, depth)
    )
    or
    nullable = true and writesIndirectContents(input, output) and preservesValue = true
  }
}

/**
 * Models single-argument scalar emplacement only. Class-typed and multi-argument
 * construction is left to body analysis; see `multiArgumentNullable` and
 * `ignoredArgumentNullable` in `emplacement.cpp`. Body analysis can track the
 * direct result, but does not automatically populate abstract wrapper contents.
 * Broader emplacement and `bdlat_NullableValueFunctions::accessValue` and
 * `manipulateValue` belong with the separate Bloomberg pack models.
 */
private class ScalarEmplacement extends BdeCallable {
  Type inputType;
  Type storedType;

  ScalarEmplacement() {
    (
      this.hasName("makeValueInplace") and
      this.getDeclaringType().hasQualifiedName("BloombergLP::bdlb", "NullableValue")
      or
      this.hasName("createInPlace") and
      this.getDeclaringType().hasQualifiedName("BloombergLP::bdlb", "VariantImp")
    ) and
    this.getNumberOfParameters() = 1 and
    // Class inputs may invoke user-defined conversions even when the stored type is scalar.
    inputType = getReferencedType(this.getParameter(0).getType()) and
    (isNumeric(inputType) or inputType instanceof PointerType) and
    storedType = getReferencedType(this.getType()) and
    (isNumeric(storedType) or storedType instanceof PointerType) and
    noUserDefinedConversion(inputType, storedType)
  }

  override predicate flow(
    SummaryComponentStack input, SummaryComponentStack output, boolean preservesValue
  ) {
    exists(int depth |
      input = arg(0, depth) and
      exists(element(depth)) and
      output = [stored(depth), returned(depth)] and
      preservesValue = preservesConvertedValue(inputType, storedType, depth)
    )
    or
    writesIndirectContents(input, output) and preservesValue = true
  }
}

/** Models writes through the reference returned by default construction. */
private class DefaultMakeValue extends BdeCallable {
  DefaultMakeValue() {
    this.hasQualifiedName("BloombergLP::bdlb", "NullableValue", "makeValue") and
    this.getNumberOfParameters() = 0 and
    // A class default constructor can itself supply data to the returned object.
    not (exists(this.getBlock()) and getReferencedType(this.getType()) instanceof Class)
  }

  override predicate flow(
    SummaryComponentStack input, SummaryComponentStack output, boolean preservesValue
  ) {
    writesIndirectContents(input, output) and preservesValue = true
  }
}

/** Holds if `c` is a BDE value wrapper with its own copy and move declarations. */
private predicate isValueWrapper(Class c) {
  c.hasQualifiedName("BloombergLP::bdlb", ["NullableValue", "VariantImp", "Variant"])
  or
  c.hasQualifiedName("BloombergLP::bdlb", "Variant" + [2 .. 19].toString())
}

/**
 * Models same-specialization copies and C++11 moves, including allocator-extended
 * constructors. C++03 `bslmf::MovableRef` class-based move emulation is out of scope.
 * Scalar/value converting constructors and assignments are not wrapper copies.
 */
private class WrapperCopy extends BdeCallable {
  WrapperCopy() {
    isValueWrapper(this.getDeclaringType()) and
    getReferencedType(this.getParameter(0).getType()) = this.getDeclaringType() and
    (
      this instanceof Constructor and
      (
        this.getNumberOfParameters() = 1
        or
        this.getNumberOfParameters() = 2 and
        exists(Type paramType | paramType = this.getParameter(1).getType() |
          paramType
              .getUnspecifiedType()
              .(PointerType)
              .getBaseType()
              .getUnspecifiedType()
              .(Class)
              .hasQualifiedName("BloombergLP::bslma", "Allocator")
          or
          getReferencedType(paramType).(Class).hasQualifiedName("bsl", "allocator")
        )
      )
      or
      this.hasName("operator=") and this.getNumberOfParameters() = 1
    )
  }

  override predicate flow(
    SummaryComponentStack input, SummaryComponentStack output, boolean preservesValue
  ) {
    preservesValue = true and
    (
      exists(int depth |
        input = contents(arg(0, 1), depth) and
        (
          depth > 1 and output = stored(depth)
          or
          this.hasName("operator=") and output = contents(returned(1), depth)
        )
      )
      or
      this.hasName("operator=") and input = arg(-1, 1) and output = returned(1)
    )
  }
}
