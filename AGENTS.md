# Repository instructions

When writing commit messages, follow the requirements in the [Commit message conventions section of CONTRIBUTING.md](CONTRIBUTING.md#commit-message-conventions).

When adding regression tests to demonstrate a problem solved by a PR, follow [Structuring pull requests with regression tests in CONTRIBUTING.md](CONTRIBUTING.md#structuring-pull-requests-with-regression-tests): commit tests and baseline-generated expectations first, then commit implementation changes with their expectation updates. Use inline expectations whenever possible, with `MISSING` or `SPURIOUS` markers in the baseline test commits that the fix commits remove as the problems are resolved.
