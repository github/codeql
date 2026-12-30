---
category: minorAnalysis
---
* Improved promoted method resolution on struct types, particularly when embedding interfaces or pointer types. This may find more true positive alerts and reduce false positive alerts when data flows through promoted method calls or anonymous structs implement interfaces.
