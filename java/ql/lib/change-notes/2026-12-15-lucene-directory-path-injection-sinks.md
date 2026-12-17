---
category: minorAnalysis
---
* Added `path-injection` sink models for Apache Lucene's `FSDirectory.open`, `MMapDirectory` and `NIOFSDirectory` constructors. The `java/path-injection` query now reports user-controlled paths that are used to open (and thereby create) a Lucene index directory.
