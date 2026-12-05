/** Provides models of random number generator calls and their outputs. */

private import cpp
private import semmle.code.cpp.ir.dataflow.DataFlow

/**
 * Models a generator named `name` in `namespace` and declaring class `type`.
 * An empty namespace matches the global or std namespace. An empty type selects free functions.
 * An empty `output` selects the return value, otherwise it identifies the output buffer argument.
 * `secure` holds for cryptographically secure generators.
 */
extensible predicate randomNumberGeneratorModel(
  string namespace, string type, string name, string output, boolean secure
);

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
  // Linux UAPI defines GRND_INSECURE as 0x0004. Unknown flags do not establish security.
  exists(int flags | flags = call.getArgument(2).getValue().toInt() |
    if flags.bitAnd(4) = 0 then secure = true else secure = false
  )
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
