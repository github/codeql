---
category: minorAnalysis
---
* Workflow and composite action steps that are YAML aliases (for example `- *my-step`) are now modeled as steps. Previously, such steps were missing from the AST and control flow, which could cause missing results.
