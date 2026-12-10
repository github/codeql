---
category: minorAnalysis
---
* Workflow and composite action steps that are YAML aliases (for example `- *my-step`) are now included in the step ordering of the job or composite action that uses them. Previously, such steps were missing, which could cause missing results. The content of an aliased step is not modeled.
