import unified
import codeql.unified.regex.Regex
private import codeql.unified.regex.internal.ParseRegex
private import codeql.unified.regex.RegexTreeView::RegexTreeView as TreeView
import codeql.regex.nfa.ExponentialBackTracking::Make<TreeView>
import utils.test.InlineExpectationsTest

bindingset[s]
string quote(string s) { if s.matches("% %") then result = "\"" + s + "\"" else result = s }

module RegexTest implements TestSig {
  string getARelevantTag() {
    result =
      [
        "regex", "unevaluated-regex", "input", "redos-vulnerable", "hasParseFailure", "modes",
        "replacement"
      ]
  }

  predicate hasActualResult(Location location, string element, string tag, string value) {
    exists(TreeView::RegExpTerm t |
      hasReDoSResult(t, _, _, _) and
      location = t.getLocation() and
      element = t.toString() and
      tag = "redos-vulnerable" and
      value = ""
    )
    or
    exists(RegexEval eval, RegExp regex |
      eval.getARegex() = regex and
      regex.failedToParse(_) and
      location = eval.getLocation() and
      element = eval.toString() and
      tag = "hasParseFailure" and
      value = ""
    )
    or
    exists(RegexEval eval, RegExp regex |
      eval.getARegex() = regex and
      location = eval.getLocation() and
      element = eval.toString() and
      tag = "modes" and
      value = quote(regex.getFlags()) and
      value != ""
    )
    or
    exists(RegexEval eval, RegExp regex |
      eval.getARegex() = regex and
      location = eval.getLocation() and
      element = eval.toString() and
      tag = "regex" and
      value = quote(regex.getText().replaceAll("\n", "NEWLINE"))
    )
    or
    exists(RegExp regex |
      // unevaluated regex
      not exists(RegexEval eval | eval.getARegex() = regex) and
      location = regex.getLocation() and
      element = regex.toString() and
      tag = "unevaluated-regex" and
      value = quote(regex.getText().replaceAll("\n", "NEWLINE"))
    )
    or
    exists(RegexEval eval |
      eval.isUsedAsReplace() and
      location = eval.getLocation() and
      element = eval.toString() and
      tag = "replacement" and
      value = ""
    )
  }

  predicate hasOptionalResult(Location location, string element, string tag, string value) {
    exists(RegexEval eval, Expr input |
      (
        eval.getSubjectInputNode().asExpr() = input
        or
        // Use the receiver expression's location and text for an implicit `Argument[self]` node.
        eval.getSubjectInputNode().isReceiverArgument(eval) and
        input = eval.getCallee().(MemberAccessExpr).getBase()
      ) and
      location = input.getLocation() and
      element = input.toString() and
      tag = "input" and
      value = quote(input.toString())
    )
  }
}

import MakeTest<RegexTest>
