---
category: queryMetadata
---
* The internal `rust/diagnostics/*-consistency-counts` queries are now metric queries instead of diagnostic queries. Previously, their counts were interpreted as diagnostic severities, so they could appear as warnings or errors in SARIF output.
