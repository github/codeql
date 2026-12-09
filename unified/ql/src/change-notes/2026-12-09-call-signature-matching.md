---
category: minorAnalysis
---
* SQL injection heuristics now use type inference's argument-to-parameter mapping. Calls are no longer treated as SQL sinks merely because a different overload has a parameter named `sql`.
