/** Provides models of random number generator calls and their outputs. */

private import cpp
private import semmle.code.cpp.ir.dataflow.DataFlow

/**
 * Models a generator named `name` in `namespace` and declaring class `type`.
 * An empty namespace matches the global or std namespace. An empty type selects free functions.
 * An empty `output` selects the return value, otherwise it identifies the output buffer argument.
 * `secure` holds for cryptographically secure generators.
 *
 * Only model functions that produce random output. Seeding functions such as `srand`,
 * `srandom`, `srand48`, and `seed48` initialize generator state and belong outside this model.
 *
 * Rows that match the same call should agree on `secure`. If they disagree,
 * `isCryptographicallySecure()` holds for the call as long as any matching row sets
 * `secure` to `true`.
 */
extensible predicate randomNumberGeneratorModel(
  string namespace, string type, string name, string output, boolean secure
);

/** Holds if the Linux GRND_INSECURE bit (0x0004) is known to be set or clear in `flags`. */
private predicate insecureBit(Expr flags, boolean set) {
  exists(int value | value = flags.getValue().toInt() |
    if value.bitAnd(4) = 0 then set = false else set = true
  )
  or
  set = true and insecureBit(flags.(BitwiseOrExpr).getAnOperand(), true)
  or
  set = false and insecureBit(flags.(BitwiseAndExpr).getAnOperand(), false)
}

private predicate generator(Call call, string generatorName, string output, boolean secure) {
  exists(string ns, string type, string name, string base |
    randomNumberGeneratorModel(ns, type, name, output, secure) and
    (
      call.getTarget().hasQualifiedName(ns, type, name)
      or
      ns = "" and call.getTarget().hasQualifiedName("std", type, name)
    ) and
    (if type = "" then base = name else base = type) and
    (if ns = "" then generatorName = base else generatorName = ns + "::" + base)
  )
  or
  call.getTarget().hasGlobalName("getrandom") and
  generatorName = "getrandom" and
  output = "0" and
  insecureBit(call.getArgument(2), secure.booleanNot())
}

/** A call producing random output with a known security classification. */
class RandomNumberGeneration extends Call {
  string generatorName;
  string output;
  boolean secure;

  RandomNumberGeneration() { generator(this, generatorName, output, secure) }

  /** Gets the name of the generator. */
  string getGeneratorName() { result = generatorName }

  /** Gets the generated value, or the contents of the buffer immediately after the call. */
  DataFlow::Node getOutputNode() {
    output = "" and result.asExpr() = this
    or
    result.asDefiningArgument(1) = this.getArgument(output.toInt())
  }

  /** Holds if this generator produces cryptographically secure output. */
  predicate isCryptographicallySecure() { secure = true }
}
