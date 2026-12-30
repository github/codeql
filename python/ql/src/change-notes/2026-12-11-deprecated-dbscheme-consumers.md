---
category: deprecated
---
* Deprecated the `external.VCS` module, including its commit and history predicates, and the `ExternalDefect` and `ExternalMetric` classes in `external.ExternalArtifact`. These APIs rely on deprecated Python database relations.
* Deprecated the 12 queries that use `external.VCS`: `py/commit-display-strings`,
  `py/commit-source-links`, `py/historical-churn`, `py/historical-lines-added`,
  `py/historical-lines-deleted`, `py/historical-number-of-authors`,
  `py/historical-number-of-co-commits`, `py/historical-number-of-commits`,
  `py/historical-number-of-re-commits`, `py/historical-number-of-recent-authors`,
  `py/historical-number-of-recent-changed-files`, and `py/historical-number-of-recent-commits`.
