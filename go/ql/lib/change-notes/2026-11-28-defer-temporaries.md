---
category: minorAnalysis
---
* Data flow now evaluates the callee, receiver, and arguments of `defer` calls at the `defer` statement rather than when the deferred call runs at function exit, preserves unnamed `return` values across deferred calls, and detects deferred sinks in `go/xml/xpath-injection`. This may result in additional alerts and fewer false positives.
