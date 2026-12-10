---
category: minorAnalysis
---
* Module declarations inside literal-path `include!` expansions are now resolved relative to the included file, including nested includes and dependencies extracted in library mode.
* Files expanded by `include!` are recorded and included in the source archive, even when they are not separately indexed.