/**
 * @name Artifact published without a provenance attestation
 * @description Publishing an artifact without a provenance attestation prevents consumers from
 *              verifying which repository and workflow built it.
 * @kind problem
 * @problem.severity warning
 * @security-severity 3.0
 * @precision medium
 * @id actions/missing-provenance-attestation
 * @tags actions
 *       security
 *       external/cwe/cwe-345
 */

import actions
import codeql.actions.security.ProvenanceAttestationQuery

from PublishStep publish, string artifactType
where artifactType = publish.getAnUnattestedArtifactType()
select publish,
  "This step publishes " + getArtifactTypeDescription(artifactType) + ", but no " +
    getRequiredProvenanceDescription(artifactType) +
    " was detected for this workflow invocation. An attestation lets consumers verify which repository and workflow built it."
