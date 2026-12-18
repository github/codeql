## Overview

A provenance attestation records which repository and workflow built an artifact, so consumers can verify where it came from before they use it. This query flags workflow steps that publish an artifact when it doesn't detect the provenance required for that type of artifact in the workflows it analyzes.

The query is opt-in. It reports nothing unless a data extension for the `provenanceRequiredDataModel` extensible predicate lists the artifact types that must have provenance. The `codeql/require-provenance-attestation` model pack lists every supported type. Each type has a fixed provenance requirement:

- `container`: container images need a GitHub artifact attestation for build provenance. The query recognizes `docker push`, `docker image push`, `docker buildx build --push`, and `docker/build-push-action` when `push` is not literal `false` or `outputs` sets `push=true`. Pushes to registries on `localhost` or `127.0.0.1` are ignored.

Docker Buildx can attach its own provenance to an image in the registry, for example with `provenance: mode=max`. That provenance is not a GitHub artifact attestation, so it does not satisfy this query.

The query recognizes `actions/attest` and `actions/attest-build-provenance` when they generate build provenance or receive an explicit SLSA v1 provenance predicate. SBOM and other custom attestations don't count. `actions/attest` only generates provenance by default starting with v4. The query assumes refs without a recognizable major version (including commit SHAs) use the current action inputs and does not resolve expressions that select a mode or predicate type.

An attestation counts anywhere in the publishing workflow, in a local composite action it calls, in a local reusable workflow it calls, or in a `workflow_run` follow-up that names the publishing workflow and can run on `completed` (explicitly or with no `types` filter). The query follows local reusable-workflow calls and tracks `id-token: write` separately for each caller. An external or unresolved reusable-workflow call, in the publishing workflow or in a follow-up, that may receive this permission could create an attestation, so that invocation is not reported. Script files, publishing steps inside composite actions, remote composite actions, attestations in workflows triggered by other events such as `release`, and computed values are not analyzed. This static check cannot prove that an attestation ran or that its subject matches the published artifact.

## Recommendation

Use `actions/attest-build-provenance` or `actions/attest` to create a GitHub build provenance attestation for the published artifact in the publishing workflow or in a local reusable workflow it calls. For container images, attest the pushed image digest. The attesting job needs `id-token: write` and `attestations: write`; grant them only to that job.

## Example

### Incorrect Usage

```yaml
jobs:
  publish:
    runs-on: ubuntu-latest
    permissions:
      contents: read
      packages: write
    steps:
      - run: docker push ghcr.io/example/app:latest
```

### Correct Usage

```yaml
jobs:
  publish:
    runs-on: ubuntu-latest
    permissions:
      contents: read
      packages: write
      id-token: write
      attestations: write
    steps:
      - run: docker push ghcr.io/example/app:latest
      - id: digest
        run: echo "digest=$(docker inspect --format '{{index .RepoDigests 0}}' ghcr.io/example/app:latest | cut -d@ -f2)" >> "$GITHUB_OUTPUT"
      - uses: actions/attest-build-provenance@v4
        with:
          subject-name: ghcr.io/example/app
          subject-digest: ${{ steps.digest.outputs.digest }}
          push-to-registry: true
```

With `docker/build-push-action`, use the action's `digest` output:

```yaml
- id: push
  uses: docker/build-push-action@v6
  with:
    push: true
    tags: ghcr.io/example/app:latest
- uses: actions/attest-build-provenance@v4
  with:
    subject-name: ghcr.io/example/app
    subject-digest: ${{ steps.push.outputs.digest }}
    push-to-registry: true
```

## References

- GitHub Docs: [Using artifact attestations to establish provenance for builds](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations).
- GitHub Docs: [Customizing your advanced setup for code scanning: CodeQL model packs](https://docs.github.com/en/code-security/code-scanning/creating-an-advanced-setup-for-code-scanning/customizing-your-advanced-setup-for-code-scanning#codeql-model-packs).
