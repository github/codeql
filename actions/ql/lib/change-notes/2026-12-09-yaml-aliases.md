---
category: minorAnalysis
---
* Added support for YAML anchors, aliases (`*anchor`), and merge keys (`<<:`) in GitHub Actions workflows and composite actions. Workflows and composite actions that reuse jobs, steps, environment variables, conditions, or other configuration via YAML aliases or merge keys are now analyzed with per-use control flow and data flow, and unreferenced anchor definitions are ignored. This may result in additional alerts where aliased configuration was previously skipped, and fewer false positives where guard conditions or environment variables differed across reuse sites.
