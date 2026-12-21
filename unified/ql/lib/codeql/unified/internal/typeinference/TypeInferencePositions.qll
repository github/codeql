/**
 * Provides raw call-site argument positions for type inference.
 *
 * Type inference resolves call targets itself, so arguments cannot be positioned by
 * their resolved parameters as in data flow. Instead, an argument is identified by its
 * index in the call signature, and matched against parameter positions by signature.
 */

private import unified
private import codeql.unified.internal.ParameterPositions as PP
private import CallSignatures as Signatures

private newtype TArgumentPosition =
  TReceiverArgumentPosition() or
  TCalleeArgumentPosition() or
  TSourceArgumentPosition(string signature, int index) {
    exists(CallExpr call |
      exists(call.getArgument(index)) and signature = Signatures::callSignature(call)
    )
  }

/** A position of an argument, as seen by type inference. */
class ArgumentPosition extends TArgumentPosition {
  predicate isReceiver() { this = TReceiverArgumentPosition() }

  predicate isCallee() { this = TCalleeArgumentPosition() }

  /** Holds if this is raw argument `index` in call signature `signature`. */
  predicate isSourcePosition(string signature, int index) {
    this = TSourceArgumentPosition(signature, index)
  }

  string toString() {
    this.isReceiver() and result = "receiver"
    or
    this.isCallee() and result = "callee"
    or
    exists(string signature, int index | this.isSourcePosition(signature, index) |
      result = "argument " + index + " of " + signature
    )
  }
}

bindingset[ppos, apos]
pragma[inline_late]
predicate parameterMatch(PP::ParameterPosition ppos, ArgumentPosition apos) {
  ppos.isReceiver() and apos.isReceiver()
  or
  ppos.isCallee() and apos.isCallee()
  or
  exists(string parameters, string arguments, int group, int index |
    ppos.isSourcePosition(parameters, group) and
    apos.isSourcePosition(arguments, index) and
    Signatures::matchesPosition(arguments, index, parameters, group)
  )
}

ArgumentPosition getArgumentPosition(CallExpr call, Argument arg) {
  exists(int index | arg = call.getArgument(index) |
    result = TSourceArgumentPosition(Signatures::callSignature(call), index)
  )
}
