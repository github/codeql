---
category: minorAnalysis
---
* Added logging sink models for OpenTelemetry (`@opentelemetry/api-logs`, `@opentelemetry/api`, and `@opentelemetry/sdk-logs`), covering `Logger.emit` (`body` and `exception` for `js/log-injection`, plus structured `attributes` for `js/clear-text-logging`) and `DiagLogger` methods (`error`, `warn`, `info`, `debug`, and `verbose`).
* The `js/clear-text-logging` query now recognizes `log-injection` sink models from models-as-data extensions.
