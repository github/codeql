---
name: csharp-stubs
description: 'Refreshing the generated .NET/NuGet stubs in `csharp/ql/test/resources/stubs` used by C# CodeQL tests (for example when moving to a new .NET version): updating generator pins, regenerating with `make_stubs_all.py`, fixing generated project references, updating test `options` files and flow-summary expectations, and structuring the PR. Use when regenerating, upgrading or repairing those stubs.'
---

# Refreshing the generated C# test stubs

The generator lives in [`csharp/scripts/stubs`](../../../csharp/scripts/stubs) (see its `README.md`). Output goes to
`[DIR]/output/stubs` and is copied into [`csharp/ql/test/resources/stubs`](../../../csharp/ql/test/resources/stubs).

## Traps

* **Never delete files directly in the stubs root.** Only the subdirectories are generated; root-level `.cs` files are
  hand-written.
* **Check generated references.** The generator uses the restored dependency versions from `project.assets.json` and
  adds framework references when a framework supersedes package assemblies. Other manual fixes may still be needed.
* **Keep the latest version per library.** If several versions are generated, keep the latest and retarget references.
* **Do not rely on `dotnet build` for validation.** Framework stubs can conflict with the SDK's real framework types.
  The C# extractor loads the stub projects as source; validate them with the affected CodeQL tests instead.

## Steps

1. **Check the generator.** When upgrading .NET or package versions, update the target framework and SDK in `helpers.py`
   (`net<N>.0`, `sdk_version`) and the pinned versions in `packages_with_versions` in `make_stubs_all.py` as needed.
   Make sure the matching .NET SDK is installed.
2. **Regenerate.** `python3 make_stubs_all.py <new-work-dir>` (from `csharp/scripts/stubs`), using a directory that
   does not yet exist. Keep the log.
3. **Replace generated stubs.** Delete every subdirectory of `csharp/ql/test/resources/stubs`, copy in the subdirectories
   of `[DIR]/output/stubs`, then deduplicate versions.
4. **Check project references.** Ensure that referenced stub projects exist and correct any broken references.
5. **Update tests.** Find affected `options` files with
   `grep -rl "resources/stubs" csharp/ql/test --include=options`. In each file, change every stub path from an old
   package version to the latest version retained in step 3. Then run the affected tests with `codeql test run`, and
   accept changed expectations only after reviewing them (typically
   `csharp/ql/test/library-tests/dataflow/library/FlowSummaries*.expected`).
6. **Update the README** in `csharp/scripts/stubs` if the procedure or required SDK changed.

## Commit structure

Use separate commits so reviewers can tell generated output from manual edits (mirrors github/codeql#21069):

1. Generator pins and instructions.
2. Raw generated stubs (exactly as produced).
3. Manual fixes to generated projects.
4. Test `options` updates.
5. Updated test expectations.
