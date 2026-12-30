---
category: minorAnalysis
---
* The Rust extractor no longer extracts dependency files that are not part of any crate's module tree (for example tests, examples, or modules disabled for the current target). This makes extraction faster and the resulting databases smaller.
