---
category: minorAnalysis
---
* Repository owner checks in `if:` conditions on `pull_request_target` and `workflow_run` workflows now recognize the `owner.login` property (`github.event.pull_request.head.repo.owner.login` and `github.event.workflow_run.head_repository.owner.login`) instead of the nonexistent `owner.name` property, and `github.event.workflow_run.head_repository` checks are no longer treated as protective on `pull_request_target` events where `github.event.workflow_run` is not populated. Together, these changes may reduce false positive alerts when `owner.login` is checked and uncover additional alerts where ineffective checks previously suppressed results.
