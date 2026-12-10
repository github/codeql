---
category: minorAnalysis
---
* Expressions inside `strategy.matrix` definitions are now properly included in control-flow and data-flow analysis, enabling data flow from matrix definitions to `${{ matrix.* }}` references. This may result in additional alerts where untrusted data flows through matrix variables.
