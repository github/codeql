# Contributing to CodeQL

We welcome contributions to our CodeQL libraries and queries. Got an idea for a new check, or how to improve an existing query? Then please go ahead and open a pull request! Contributions to this project are [released](https://help.github.com/articles/github-terms-of-service/#6-contributions-under-repository-license) to the public under the [project's open source license](LICENSE).

There is lots of useful documentation to help you write queries, ranging from information about query file structure to tutorials for specific target languages. For more information on the documentation available, see [CodeQL queries](https://codeql.github.com/docs/writing-codeql-queries/codeql-queries) on [codeql.github.com](https://codeql.github.com).

Note that the CodeQL for Visual Studio Code documentation has been migrated to https://docs.github.com/en/code-security/codeql-for-vs-code/, but you can still contribute to it via a different repository. For more information, see [Contributing to GitHub Docs documentation](https://docs.github.com/en/contributing)."

## Change notes

Any nontrivial user-visible change to a query pack or library pack should have a change note. For details on how to add a change note for your change, see [this guide](docs/change-notes.md).

## Commit message conventions

Follow these requirements when writing commit messages:

- Use `<Area>: <action>`, for example `Python: Fix captured variable liveness`. Areas include `C++`, `JS`, `Rust`, `Shared`, etc. Omit the prefix when it adds little context.
- Use a short, imperative summary: "Add", "Fix", "Remove", "Update", or "Simplify", followed by the specific change.
- Use area prefixes rather than Conventional Commits prefixes such as `feat:` and `fix:`.

## Structuring pull requests with regression tests

When adding test cases to demonstrate a problem your PR solves, separate the tests from the implementation changes in the commit history. This lets reviewers see both the baseline behavior and the improvement attributable to each change.

1. **Add the tests first, in one or more separate commits.** Run the new tests against the baseline implementation, without the fix, and generate any expected output from those runs. These commits should pass while documenting the existing problem, not assume the behavior of the eventual fix.
2. **Make the implementation changes in subsequent commits.** In each commit, rerun the affected tests and regenerate expected output to reflect the improvement made by that commit. Keep these expectation updates together with the implementation change that causes them, rather than in a separate cleanup commit.

Use inline test expectations whenever possible. In the initial test commits, mark desired results that the baseline does not produce with `MISSING`, and unwanted results that the baseline does produce with `SPURIOUS`, using the test suite's expectation syntax. The fix commits should remove the corresponding markers as they address those problems. Do not remove markers for problems that remain unfixed.

For example, [PR #23010](https://github.com/github/codeql/pull/23010) first adds a flow test with:

```swift
sink(c2.getX())  // $ MISSING: hasValueFlow=t13.1
```

The subsequent fix commit implements the missing flow, removes `MISSING:`, and updates the generated expected output:

```swift
sink(c2.getX())  // $ hasValueFlow=t13.1
```

For a spurious result, use the same progression: record it with `SPURIOUS` in the baseline test commit, then remove that expectation when the fix eliminates the result, retaining any other expectations on the line.

Generate `.expected` files by running the tests; do not edit them by hand. For tests without inline expectations, the same commit structure applies: the test commits record the actual baseline output, and each implementation commit updates it to show that commit's effect. Before submitting, check that the commit history preserves this separation, including after any rebasing or squashing.

## Submitting a new experimental query

If you have an idea for a query that you would like to share with other CodeQL users, please open a pull request to add it to this repository. New queries start out in a `<language>/ql/src/experimental` directory, to which they can be merged when they meet the following requirements.

1. **Directory structure**

    There are ten language-specific query directories in this repository:

      * Actions: `actions/ql/src`
      * C/C++: `cpp/ql/src`
      * C#: `csharp/ql/src`
      * Go: `go/ql/src`
      * Java/Kotlin: `java/ql/src`
      * JavaScript: `javascript/ql/src`
      * Python: `python/ql/src`
      * Ruby: `ruby/ql/src`
      * Rust: `rust/ql/src`
      * Swift: `swift/ql/src`

    Each language-specific directory contains further subdirectories that group queries based on their `@tags` or purpose.
    - Experimental queries and libraries are stored in the `experimental` subdirectory within each language-specific directory in the [CodeQL repository](https://github.com/github/codeql). For example, experimental Java queries and libraries are stored in `java/ql/src/experimental` and any corresponding tests in `java/ql/test/experimental`.
    - Experimental queries need to include `experimental` in their `@tags`
    - The structure of an `experimental` subdirectory mirrors the structure of its parent directory.
    - Select or create an appropriate directory in `experimental` based on the existing directory structure of `experimental` or its parent directory.

2. **Query metadata**

    - The query `@id` must conform to all the requirements in the [guide on query metadata](docs/query-metadata-style-guide.md#query-id-id). In particular, it must not clash with any other queries in the repository, and it must start with the appropriate language-specific prefix.
    - The query must have a `@name` and `@description` to explain its purpose.
    - The query must have a `@kind` and `@problem.severity` as required by CodeQL tools.

    For details, see the [guide on query metadata](docs/query-metadata-style-guide.md).

    Make sure the `select` statement is compatible with the query `@kind`. See [About CodeQL queries](https://codeql.github.com/docs/writing-codeql-queries/about-codeql-queries/#select-clause) on codeql.github.com.

3. **Formatting**

    - The queries and libraries must be autoformatted, for example using the "Format Document" command in [CodeQL for Visual Studio Code](https://docs.github.com/en/code-security/codeql-for-vs-code/).

    If you prefer, you can either:
    1. install the [pre-commit framework](https://pre-commit.com/) and install the configured hooks on this repo via `pre-commit install`, or
    2. use this [pre-commit hook](misc/scripts/pre-commit) that automatically checks whether your files are correctly formatted.

    See the [pre-commit hook installation guide](docs/pre-commit-hook-setup.md) for instructions on the two approaches.

4. **Compilation**

    - Compilation of the query and any associated libraries and tests must be resilient to future development of the [supported](docs/supported-queries.md) libraries. This means that the functionality cannot use internal libraries, cannot depend on the output of `getAQlClass`, and cannot make use of regexp matching on `toString`.
    - The query and any associated libraries and tests must not cause any compiler warnings to be emitted (such as use of deprecated functionality or missing `override` annotations).

5. **Results**

    - The query must have at least one true positive result on some revision of a real project.

6. **Query help files and unit tests**

	- Query help (`.qhelp`) files and unit tests are optional (but strongly encouraged!) for queries in the `experimental` directories. For more information about contributing query help files and unit tests, see [Supported CodeQL queries and libraries](docs/supported-queries.md).

Experimental queries and libraries may not be actively maintained as the supported libraries evolve. They may also be changed in backwards-incompatible ways or may be removed entirely in the future without deprecation warnings.

After the experimental query is merged, we welcome pull requests to improve it. Before a query can be moved out of the `experimental` subdirectory, it must satisfy [the requirements for being a supported query](docs/supported-queries.md).

## Using your personal data

If you contribute to this project, we will record your name and email address (as provided by you with your contributions) as part of the code repositories, which are public. We might also use this information to contact you in relation to your contributions, as well as in the normal course of software development. We also store records of CLA agreements signed in the past, but no longer require contributors to sign a CLA. Under GDPR legislation, we do this on the basis of our legitimate interest in creating the CodeQL product.

Please do get in touch (privacy@github.com) if you have any questions about this or our data protection policies.
