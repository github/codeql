---
category: feature
---
* `XPathInjection::Sink` and `XPathInjection::Sanitizer` now extend `DataFlow::Node` rather than `DataFlow::ExprNode`, allowing custom sinks and sanitizers to match non-expression data-flow nodes.
