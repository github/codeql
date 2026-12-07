---
category: fix
---
* `Step.getNextStep()` now skips workflow `steps` entries that are not modeled as steps, such as YAML aliases. Previously, path queries could report a result whose path graph did not reach the sink, causing the result to be dropped from SARIF output with the error "got end node that does not appear in graph".
