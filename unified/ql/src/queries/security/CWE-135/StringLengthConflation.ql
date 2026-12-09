/**
 * @name String length conflation
 * @description Using a length value from an `NSString` in a `String`, or a count from a `String` in an `NSString`, may cause unexpected behavior.
 * @kind path-problem
 * @problem.severity error
 * @security-severity 7.8
 * @precision high
 * @id unified/swift/string-length-conflation
 * @tags security
 *       external/cwe/cwe-135
 */

import unified

private newtype TStringType =
  TString() or
  TNsString() or
  TStringUtf8() or
  TStringUtf16() or
  TStringUnicodeScalars()

/**
 * A type of Swift string encoding. This class is used as a flow state for
 * the string length conflation taint tracking configuration.
 */
class StringType extends TStringType {
  string name;
  string singular;
  TStringType equivClass;
  string modelKind;

  StringType() {
    this = TString() and
    name = "String" and
    singular = "a String" and
    equivClass = this and
    modelKind = "string-length"
    or
    this = TNsString() and
    name = "NSString" and
    singular = "an NSString" and
    equivClass = this and
    modelKind = "nsstring-length"
    or
    this = TStringUtf8() and
    name = "String.UTF8View" and
    singular = "a String.UTF8View" and
    equivClass = this and
    modelKind = "string-utf8-length"
    or
    this = TStringUtf16() and
    name = "String.UTF16View" and
    singular = "a String.UTF16View" and
    equivClass = TNsString() and
    modelKind = "string-utf16-length"
    or
    this = TStringUnicodeScalars() and
    name = "String.UnicodeScalarView" and
    singular = "a String.UnicodeScalarView" and
    equivClass = this and
    modelKind = "string-unicodescalars-length"
  }

  /**
   * Gets a textual representation of this string type.
   */
  string toString() { result = name }

  /**
   * Gets the equivalence class for this string type. If these are equal,
   * they should be treated as equivalent.
   */
  StringType getEquivClass() { result = equivClass }

  /**
   * Gets text for the singular form of this string type.
   */
  string getSingular() { result = singular }

  /**
   * Gets the kind label for this string type in models-as-data models.
   */
  string getModelKind() { result = modelKind }
}

/**
 * Holds if `node` is a source of string length values for `stringType`.
 */
private predicate isLengthSource(DataFlow::Node node, StringType stringType) {
  Models::isSource(node, stringType.getModelKind())
  // TODO: Port `ExtraStringLengthConflationSource` from original Swift's
  // `StringLengthConflationExtensions.qll` for `String.UTF8View.count`,
  // `String.UTF16View.count`, and `String.UnicodeScalarView.count`.
}

/**
 * Holds if `node` is a sink expecting a string length value of `stringType`.
 */
private predicate isLengthSink(DataFlow::Node node, StringType stringType) {
  Models::isSink(node, stringType.getModelKind())
  // TODO: Port `ExtraStringLengthConflationSink` from original Swift's
  // `StringLengthConflationExtensions.qll` for `dropFirst(_:)`, `dropLast(_:)`,
  // `prefix(_:)`, `suffix(_:)`, `removeFirst(_:)`, `removeLast(_:)`,
  // `formIndex(_:offsetBy:)`, and `formIndex(_:offsetBy:limitBy:)` on
  // `String` and its encoding views.
}

/**
 * A configuration for tracking string lengths originating from a source that
 * is a `String` or an `NSString` object, to a sink of a different kind that
 * expects an incompatible measure of length.
 */
module StringLengthConflationConfig implements DataFlow::StateConfigSig {
  class FlowState = StringType;

  predicate isSource(DataFlow::Node node, FlowState flowstate) { isLengthSource(node, flowstate) }

  predicate isSink(DataFlow::Node node, FlowState flowstate) {
    // Permit any *incorrect* flowstate, as those are the results the query
    // should report.
    exists(FlowState correctFlowState |
      isLengthSink(node, correctFlowState) and
      flowstate.getEquivClass() != correctFlowState.getEquivClass()
    )
  }

  predicate isBarrierOut(DataFlow::Node node) {
    // make sinks barriers so that we only report the closest instance
    isSink(node, _)
  }

  predicate observeDiffInformedIncrementalMode() { any() }
}

/**
 * Detect taint flow of string lengths originating from a source that is
 * a `String` or an `NSString` object, to a sink of a different kind that
 * expects an incompatible measure of length.
 */
module StringLengthConflationFlow = TaintTracking::GlobalWithState<StringLengthConflationConfig>;

import StringLengthConflationFlow::PathGraph

from
  StringLengthConflationFlow::PathNode source, StringLengthConflationFlow::PathNode sink,
  StringType sourceType, StringType sinkType, string message
where
  StringLengthConflationFlow::flowPath(source, sink) and
  StringLengthConflationConfig::isSource(source.getNode(), sourceType) and
  isLengthSink(sink.getNode(), sinkType) and
  sourceType.getEquivClass() != sinkType.getEquivClass() and
  message =
    "This " + sourceType + " length is used in " + sinkType.getSingular() +
      ", but it may not be equivalent."
select sink.getNode(), source, sink, message
