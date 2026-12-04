---
category: minorAnalysis
---
* Data flow now tracks mutations of nested values accessed through struct fields, slice or map elements, pointers, and channels (for example, passing `&x.f` to a mutating function or calling a mutating method on `x.f.g`), and no longer propagates flow back to a caller's pointer argument when a function only reads through it. This may result in additional alerts and fewer false positives.
