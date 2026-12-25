---
category: minorAnalysis
---
* Fixed interface implementation matching so that unexported interface methods must come from the same package as the interface method. Previously, any type with a same-named unexported method in another package was treated as implementing the interface, which could cause spurious call targets and data flow. This may reduce false positive alerts.
