---
category: minorAnalysis
---
* The `ConstCompareBarrier` guard no longer treats a value as validated on the false branch of a chained comparison such as `"Bob" == name != "Carol"`. The whole chain can be false because an earlier comparison failed, so the value is not restricted to the constant. This removes false negatives from the Python security queries that use this guard.
