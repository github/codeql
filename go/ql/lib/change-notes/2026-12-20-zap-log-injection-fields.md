---
category: minorAnalysis
---

* The `go/log-injection` query no longer treats values passed to `go.uber.org/zap` loggers as a `zap.Field` or as a structured key-value pair (including via `With`) as part of the log message, since zap's encoders write them as JSON. This reduces false positives.
