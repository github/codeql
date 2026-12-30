/**
 * Provides default sources, sinks and sanitizers for reasoning about unsafe-quoting
 * vulnerabilities, as well as extension points for adding your own.
 */

import go

/**
 * Provides extension points for customizing the taint tracking configuration for reasoning about
 * unsafe-quoting vulnerabilities.
 */
module StringBreak {
  /** A (single or double) quote. */
  class Quote extends string {
    Quote() { this = "'" or this = "\"" }

    /** Gets the type of this quote, either single or double. */
    string getType() { if this = "'" then result = "single" else result = "double" }
  }

  /**
   * A data flow source for unsafe-quoting vulnerabilities.
   */
  abstract class Source extends DataFlow::Node { }

  /**
   * A data flow sink for unsafe-quoting vulnerabilities.
   */
  abstract class Sink extends DataFlow::Node {
    /** Gets the quote character for which this is a sink. */
    abstract Quote getQuote();
  }

  /**
   * A sanitizer for unsafe-quoting vulnerabilities.
   */
  abstract class Sanitizer extends DataFlow::Node {
    /** Gets the quote character for which this is a sanitizer. */
    Quote getQuote() { any() }
  }

  /** Holds if `l` contains a `quote` (either single or double). */
  private predicate containsQuote(StringOps::ConcatenationLeaf l, Quote quote) {
    quote = l.getStringValue().regexpFind("['\"]", _, _)
  }

  /** A call to `json.Marshal`, considered as a taint source for unsafe quoting. */
  class JsonMarshalAsSource extends Source {
    JsonMarshalAsSource() {
      exists(MarshalingFunction jsonMarshal | jsonMarshal.getFormat() = "JSON" |
        this = jsonMarshal.getOutput().getNode(jsonMarshal.getACall())
      )
    }
  }

  /** A string concatenation with quotes, considered as a taint sink for unsafe quoting. */
  class StringConcatenationAsSink extends Sink {
    Quote quote;

    StringConcatenationAsSink() {
      exists(StringOps::ConcatenationLeaf lf | lf.asNode() = this |
        containsQuote(lf.getPreviousLeaf(), quote) and
        containsQuote(lf.getNextLeaf(), quote)
      )
    }

    override Quote getQuote() { result = quote }
  }

  /** A call to `json.Unmarshal`, considered as a sanitizer for unsafe quoting. */
  class UnmarshalSanitizer extends Sanitizer {
    UnmarshalSanitizer() {
      exists(UnmarshalingFunction jsonUnmarshal | jsonUnmarshal.getFormat() = "JSON" |
        this = jsonUnmarshal.getOutput().getNode(jsonUnmarshal.getACall())
      )
    }
  }

  /**
   * Holds if `nd` is derived from a `[]byte` value where backslashes have been
   * replaced, for example `string(bytes.ReplaceAll(bs, []byte("\\"), []byte("\\\\")))`.
   */
  private predicate bytesBackslashesReplaced(DataFlow::Node nd) {
    exists(DataFlow::CallNode c, DataFlow::Node oldArg |
      (
        c.getTarget().hasQualifiedName("bytes", "ReplaceAll")
        or
        c.getTarget().hasQualifiedName("bytes", "Replace") and
        c.getArgument(3).getNumericValue() < 0
      ) and
      DataFlow::localFlow(oldArg, c.getArgument(1)) and
      exists(oldArg.(DataFlow::TypeCastNode).getOperand().getStringValue().indexOf("\\")) and
      DataFlow::localFlow(c, nd)
    )
  }

  /**
   * Holds if `nd` is derived from a value where backslashes have been replaced,
   * for example by `strings.ReplaceAll(s, "\\", "\\\\")`.
   */
  private predicate backslashesReplaced(DataFlow::Node nd) {
    exists(StringOps::ReplaceAll r | exists(r.getReplacedString().indexOf("\\")) | nd = r)
    or
    exists(DataFlow::TypeCastNode cast |
      bytesBackslashesReplaced(cast.getOperand()) and
      cast.getType().getUnderlyingType() instanceof StringType and
      nd = cast
    )
    or
    exists(DataFlow::Node prev | backslashesReplaced(prev) |
      DataFlow::localFlowStep(prev, nd)
      or
      exists(StringOps::ReplaceAll mid |
        mid.getBaseString() = prev and
        not mid.getReplacementString(_).matches("%\\") and
        nd = mid
      )
    )
  }

  /**
   * Holds if `r` replaces double quotes with a backslash-escaped double quote
   * (`\"`) without replacing backslashes in the same call or beforehand. In
   * that case an existing backslash before the quote becomes `\\"`, which
   * closes the enclosing literal early.
   */
  private predicate isUnsafeDoubleQuoteBackslashEscape(StringOps::ReplaceAll r) {
    exists(string old |
      old = r.getReplacedString() and
      old.matches("%\"%") and
      exists(r.getReplacementString(old).indexOf("\\\""))
    ) and
    not exists(r.getReplacedString().indexOf("\\")) and
    not backslashesReplaced(r.getBaseString())
  }

  /**
   * An expression that is equivalent to `strings.ReplaceAll(s, old, new)`,
   * considered as a sanitizer for unsafe quoting.
   */
  class ReplaceSanitizer extends StringOps::ReplaceAll, Sanitizer {
    Quote quote;

    ReplaceSanitizer() {
      this.getReplacedString().matches("%" + quote + "%") and
      not (quote = "\"" and isUnsafeDoubleQuoteBackslashEscape(this))
    }

    override Quote getQuote() { result = quote }
  }
}
