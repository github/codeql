---
category: newQuery
---
* Added a new query, `actions/missing-provenance-attestation`, to detect workflows that push container images with `docker push`, `docker buildx build --push`, or `docker/build-push-action` without a recognized GitHub artifact attestation for build provenance. The query is opt-in: it reports nothing unless the `codeql/require-provenance-attestation` model pack, or another data extension for the `provenanceRequiredDataModel` extensible predicate, lists the artifact types that must have provenance.
