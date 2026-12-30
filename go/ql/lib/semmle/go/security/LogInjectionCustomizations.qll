/**
 * Provides default sources, sinks, and sanitizers for reasoning about
 * log injection vulnerabilities, as well as extension points for adding your own.
 */

import go

/**
 * Provides extension points for customizing the data-flow tracking configuration for reasoning
 * about log injection.
 */
module LogInjection {
  /**
   * A data flow source for log injection vulnerabilities.
   */
  abstract class Source extends DataFlow::Node { }

  /**
   * A data flow sink for log injection vulnerabilities.
   */
  abstract class Sink extends DataFlow::Node { }

  /**
   * A sanitizer for log injection vulnerabilities.
   */
  abstract class Sanitizer extends DataFlow::Node { }

  /** A source of untrusted data, considered as a taint source for log injection. */
  private class ThreatModelFlowAsSource extends Source instanceof ActiveThreatModelSource { }

  /** An argument to a logging mechanism. */
  class LoggerSink extends Sink {
    LoggerSink() {
      exists(LoggerCall call |
        this = call.getAValueFormattedMessageComponent() and
        // exclude arguments to `call` which have a safe format argument, which
        // aren't caught by SafeFormatArgumentSanitizer as that sanitizes the
        // result of the call.
        not safeFormatArgument(this, call) and
        not zapContextArgument(this, call.(DataFlow::MethodCallNode))
      )
    }
  }

  /**
   * Holds if `arg` is a structured field argument to `call`, whose receiver is
   * a `*SugaredLogger` from `go.uber.org/zap`.
   *
   * Values passed to the `*w` methods after the message, or passed to `With`,
   * are written as JSON values by zap's encoders rather than as part of the
   * message, so they are not a log injection sink.
   */
  private predicate zapContextArgument(DataFlow::Node arg, DataFlow::MethodCallNode call) {
    exists(string name, int first, int i |
      call.getTarget().hasQualifiedName(package("go.uber.org/zap", ""), "SugaredLogger", name) and
      arg = call.getSyntacticArgument(i) and
      i >= first
    |
      name = ["DPanicw", "Debugw", "Errorw", "Fatalw", "Infow", "Panicw", "Warnw"] and first = 1
      or
      name = "With" and first = 0
    )
  }

  /**
   * A `zap.Field` value, which zap's encoders write as a JSON value rather than
   * as raw text, considered as a sanitizer for log injection.
   */
  private class ZapFieldSanitizer extends Sanitizer {
    ZapFieldSanitizer() {
      this.getType().hasQualifiedName(package("go.uber.org/zap", "zapcore"), "Field")
    }
  }

  /**
   * An expression that is equivalent to `strings.ReplaceAll(s, old, new)`,
   * where `old` is a newline character, considered as a sanitizer for log
   * injection.
   */
  class ReplaceSanitizer extends StringOps::ReplaceAll, Sanitizer {
    ReplaceSanitizer() { this.getReplacedString() = ["\r", "\n"] }
  }

  /**
   * Holds if `arg` is an argument to `call` that is formatted using the `%q`
   * directive. This formatting directive replaces newline characters with
   * escape sequences, so `arg` would not be a sink for log injection.
   */
  private predicate safeFormatArgument(
    DataFlow::Node arg, StringOps::Formatting::StringFormatCall call
  ) {
    exists(string safeDirective |
      // Mark "%q" formats as safe, but not "%#q", which would preserve newline characters.
      safeDirective.regexpMatch("%[^%#]*q")
    |
      arg = call.getOperand(_, safeDirective)
    )
  }

  /**
   * An argument that is formatted using the `%q` directive, considered as a sanitizer
   * for log injection.
   *
   * This formatting directive replaces newline characters with escape sequences.
   */
  private class SafeFormatArgumentSanitizer extends Sanitizer {
    SafeFormatArgumentSanitizer() {
      exists(StringOps::Formatting::StringFormatCall call | safeFormatArgument(_, call) |
        this = call.getAResult()
      )
    }
  }
}
