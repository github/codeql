/** Models the contained value of standard and BDE optional objects. */

private import cpp
private import semmle.code.cpp.dataflow.internal.FlowSummaryImpl::Public
private import semmle.code.cpp.PODType03

private predicate isOptional(Class c) {
  c.hasQualifiedName(["std", "bsl"], "optional") or
  c.hasQualifiedName("BloombergLP::bslstl", "Optional_Base")
}

private predicate isScalar(Type t) { isScalarType03(t) or t instanceof NullPointerType }

/** Handwritten input and output paths for each kind of optional flow. */
extensible private predicate optionalFlowModel(string kind, string input, string output);

/** Restrict value operations to types that need no user-defined conversion. */
private class OptionalValueOperation extends SummarizedCallable {
  Type sourceType;
  Type targetType;
  string storeKind;

  OptionalValueOperation() {
    isOptional(this.getDeclaringType()) and
    targetType = this.getDeclaringType().getTemplateArgument(0).(Type).getUnspecifiedType() and
    exists(Type argType |
      argType =
        this.getParameter(0).getUnspecifiedType().(ReferenceType).getBaseType().getUnspecifiedType() and
      (
        (this instanceof Constructor or this.hasName("operator=")) and
        // BDE constrains constructors with trailing defaulted tag parameters.
        forall(Parameter p | p = this.getAParameter() and p.getIndex() > 0 |
          p.getUnspecifiedType()
              .(Class)
              .hasQualifiedName("BloombergLP::bslstl", "Optional_OptNoSuchType")
        ) and
        (
          isOptional(argType.(Class)) and
          storeKind = "copy" and
          sourceType = argType.(Class).getTemplateArgument(0).(Type).getUnspecifiedType()
          or
          storeKind = "store" and
          sourceType = argType
        )
        or
        this.hasName("emplace") and
        this.getNumberOfParameters() = 1 and
        isScalar(targetType) and
        storeKind = "store" and
        sourceType = argType
      )
    ) and
    (
      sourceType = targetType
      or
      isScalar(sourceType) and isScalar(targetType)
    )
  }

  override predicate propagatesFlow(
    string input, string output, boolean preservesValue, Provenance provenance, boolean isExact,
    string model
  ) {
    (
      (
        optionalFlowModel(storeKind, input, output)
        or
        this.hasName("emplace") and optionalFlowModel("emplaceResult", input, output)
      ) and
      (if sourceType = targetType then preservesValue = true else preservesValue = false)
      or
      (
        this.hasName("emplace") and optionalFlowModel("emplaceWrite", input, output)
        or
        this.hasName("operator=") and optionalFlowModel("assignmentResult", input, output)
      ) and
      preservesValue = true
    ) and
    provenance = "manual" and
    isExact = true and
    model = ""
  }
}
