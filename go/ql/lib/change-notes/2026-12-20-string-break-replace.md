---
category: minorAnalysis
---

* The `go/unsafe-quoting` query now treats strings whose quotes were escaped by `strings.Replace`, `strings.ReplaceAll`, or `strings.Replacer` without escaping existing backslashes as a source of unsafe quoting.
