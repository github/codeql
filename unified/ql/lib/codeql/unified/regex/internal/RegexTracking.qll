/**
 * Provides classes and predicates that track strings and regular expressions
 * to where they are used, along with properties of the regex such as parse
 * mode flags that have been set.
 *
 * Pattern tracking has two routes from a string literal to a `RegexEval`,
 * depending whether the string is used directly or converted into a regular
 * expression object before use. Arrows show forward data flow, labelled with
 * the flow module in brackets; the dotted link is object construction, not a
 * data-flow step.
 *
 * ```
 *   StringLiteral -- (StringLiteralUseFlow) --> RegexCreation.getStringInput()
 *         |                                                 :
 *         | (StringLiteralUseFlow)                          : constructs
 *         v                                                 v
 *   RegexEval.getRegexPatternNode() <-- (RegexUseFlow) -- RegexCreation
 * ```
 *
 * `RegexEval.getARegex()` follows either route above back to the `RegExp`
 * associated with the source string literal.
 *
 * Parse modes are tracked independently of the pattern, with one flow state
 * per `RegexParseMode`:
 *
 * ```
 *   RegexAdditionalFlowStep.setsParseMode(..., true)
 *                         |
 *                 (RegexParseModeFlow)
 *                         |
 *             +-----------+----------------------+
 *             v                                  v
 *   RegexEval.getRegexPatternNode()     RegexEval.getAnOptionsInput()
 * ```
 *
 * `RegexParseModeFlow` propagates flags from constructor options into
 * `RegexCreation` objects, then through to their uses. Flags can also be
 * supplied directly as evaluation options. A `setsParseMode(..., false)`
 * node blocks the corresponding mode.
 *
 * `RegexEval.getAParseMode()` exposes flags reaching an evaluation. `RegExp`
 * combines these with inline pattern flags for parsing and tree queries.
 *
 * Finally, `NSStringCompareOptionsFlagFlow` (in `Regex.qll`) tracks the
 * `NSString.CompareOptions.regularExpression` option to `regex-eval-options`
 * inputs, determining which conditional string API calls actually perform
 * regular expression operations.
 */

import unified
import codeql.unified.regex.RegexTreeView
private import ParseRegex
private import codeql.unified.regex.Regex

/**
 * A data flow configuration for tracking string literals that are used to
 * create regular expression objects, or are evaluated directly as regular
 * expressions.
 */
private module StringLiteralUseConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) { node.asExpr() instanceof StringLiteral }

  predicate isSink(DataFlow::Node node) {
    // evaluated directly as a regular expression
    node = any(RegexEval eval).getRegexPatternNode()
    or
    // used to create a regular expression object
    node = any(RegexCreation regexCreation).getStringInput()
  }

  predicate observeDiffInformedIncrementalMode() { none() }
}

module StringLiteralUseFlow = DataFlow::Global<StringLiteralUseConfig>;

/**
 * A data flow configuration for tracking regular expression objects from
 * creation to the point of use.
 */
private module RegexUseConfig implements DataFlow::ConfigSig {
  predicate isSource(DataFlow::Node node) {
    // creation of the regex
    node instanceof RegexCreation
  }

  predicate isSink(DataFlow::Node node) {
    // evaluation of the regex
    node = any(RegexEval eval).getRegexPatternNode()
  }

  predicate isAdditionalFlowStep(DataFlow::Node nodeFrom, DataFlow::Node nodeTo) {
    any(RegexAdditionalFlowStep s).step(nodeFrom, nodeTo)
  }

  predicate observeDiffInformedIncrementalMode() { none() }
}

module RegexUseFlow = DataFlow::Global<RegexUseConfig>;

/**
 * A data flow configuration for tracking regular expression parse mode
 * flags from wherever they are created or set through to regular expression
 * evaluation. The flow state encodes which parse mode flag was set.
 */
private module RegexParseModeConfig implements DataFlow::StateConfigSig {
  class FlowState = RegexParseMode;

  predicate isSource(DataFlow::Node node, FlowState flowstate) {
    // parse mode flag is set
    any(RegexAdditionalFlowStep s).setsParseMode(node, flowstate, true)
  }

  predicate isSink(DataFlow::Node node, FlowState flowstate) {
    // evaluation of a regex
    (
      node = any(RegexEval eval).getRegexPatternNode() or
      node = any(RegexEval eval).getAnOptionsInput()
    ) and
    exists(flowstate)
  }

  predicate isBarrier(DataFlow::Node node) { none() }

  predicate isBarrier(DataFlow::Node node, FlowState flowstate) {
    // parse mode flag is unset
    any(RegexAdditionalFlowStep s).setsParseMode(node, flowstate, false)
  }

  predicate isAdditionalFlowStep(DataFlow::Node nodeFrom, DataFlow::Node nodeTo) {
    // flow through array construction
    exists(ArrayLiteral arr |
      nodeFrom.asExpr() = arr.getAnElement() and
      nodeTo.asExpr() = arr
    )
    or
    // flow through regex creation
    exists(RegexCreation create |
      nodeFrom = create.getAnOptionsInput() and
      nodeTo = create
    )
    or
    // additional flow steps for regular expression objects
    any(RegexAdditionalFlowStep s).step(nodeFrom, nodeTo)
  }

  predicate isAdditionalFlowStep(
    DataFlow::Node nodeFrom, FlowState flowstateFrom, DataFlow::Node nodeTo, FlowState flowStateTo
  ) {
    none()
  }

  predicate observeDiffInformedIncrementalMode() { none() }
}

module RegexParseModeFlow = DataFlow::GlobalWithState<RegexParseModeConfig>;
