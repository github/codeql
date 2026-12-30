---
category: breaking
---
* `EntryBasicBlock` and `dominatingEdge` are no longer exported directly by the
  shared control flow graph. Use `ControlFlow::EntryBasicBlock` and
  `ControlFlow::dominatingEdge` instead.
