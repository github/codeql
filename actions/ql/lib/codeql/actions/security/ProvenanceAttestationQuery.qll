/**
 * Provides classes and predicates for finding published artifacts without a recognized
 * provenance attestation.
 */

import actions
private import codeql.actions.config.Config as Config

// Artifact types
/**
 * Holds if published artifacts of type `artifactType` must have provenance. Artifact types are
 * opted in with the `provenanceRequiredDataModel` extensible predicate.
 */
private predicate requiresProvenance(string artifactType) {
  Config::provenanceRequiredDataModel(artifactType)
}

/** Gets a description of artifacts of type `artifactType`, such as `a container image`. */
string getArtifactTypeDescription(string artifactType) {
  artifactType = "container" and result = "a container image"
}

/** Gets a description of the provenance required for artifacts of type `artifactType`. */
string getRequiredProvenanceDescription(string artifactType) {
  artifactType = "container" and result = "GitHub artifact attestation for build provenance"
}

// Attestation steps
/** Holds if `step` supplies a nonempty value for `input`. */
private predicate hasAttestationInput(UsesStep step, string input) {
  step.getArgument(input).trim() != ""
}

/** Holds if `step` supplies an explicit SLSA v1 provenance predicate. */
private predicate hasSlsaProvenancePredicate(UsesStep step) {
  step.getArgument("predicate-type").trim() = "https://slsa.dev/provenance/v1" and
  hasAttestationInput(step, ["predicate", "predicate-path"]) and
  not (hasAttestationInput(step, "predicate") and hasAttestationInput(step, "predicate-path"))
}

/** Holds if `step` requests build provenance from a supported GitHub attestation action. */
private predicate isAttestationStep(UsesStep step) {
  exists(string action |
    action = step.getCallee().toLowerCase() and
    action in ["actions/attest", "actions/attest-build-provenance"] and
    // Before v4 only the wrapper generated provenance automatically, and it ignored mode inputs.
    if step.getMajorVersion() < 4
    then action = "actions/attest-build-provenance" or hasSlsaProvenancePredicate(step)
    else (
      not (action = "actions/attest" and hasAttestationInput(step, "sbom-path")) and
      (
        not hasAttestationInput(step, ["predicate-type", "predicate", "predicate-path"]) or
        hasSlsaProvenancePredicate(step)
      )
    )
  )
}

// OIDC permissions
/** Holds if `permissions` does not rule out `id-token: write`. */
private predicate mayGrantIdTokenWrite(Permissions permissions) {
  not permissions.getPermission("id-token") = ["read", "none"] and
  exists(permissions.getPermission("id-token"))
}

/** The OIDC permission a workflow can inherit for this invocation. */
private newtype TInvocationOidc =
  Standalone() or
  CalledWithOidc() or
  CalledWithoutOidc()

/** Holds if `job` may receive `id-token: write` in the invocation with `oidc`. */
private predicate mayReceiveIdTokenWrite(Job job, TInvocationOidc oidc) {
  oidc != CalledWithoutOidc() and
  (
    mayGrantIdTokenWrite(job.getPermissions())
    or
    not exists(job.getPermissions()) and
    (
      mayGrantIdTokenWrite(job.getEnclosingWorkflow().getPermissions())
      or
      not exists(job.getEnclosingWorkflow().getPermissions()) and oidc = CalledWithOidc()
    )
  )
}

/** Gets the OIDC permission passed by `call` from a workflow invoked with `oidc`. */
private TInvocationOidc getCalleeOidc(ExternalJob call, TInvocationOidc oidc) {
  if mayReceiveIdTokenWrite(call, oidc)
  then result = CalledWithOidc()
  else result = CalledWithoutOidc()
}

// Publishers
/** Holds if `text` contains an image or URL on a registry on the runner, such as `localhost:5000/app`. */
bindingset[text]
private predicate mentionsLocalRegistry(string text) {
  text.regexpMatch("(?is)(?:.*[\\s,=\"'/])?(?:localhost|127\\.0\\.0\\.1)[:/].*")
}

/**
 * Holds if `command` in `step` pushes an image with `docker push` or `docker image push`.
 * Pushes to a registry on the runner are ignored.
 */
private predicate isDockerPushCommand(Run step, string command) {
  command = step.getScript().getACommand() and
  command.regexpMatch("(?i)^\\s*docker\\s+(?:image\\s+)?push\\b.*") and
  not mentionsLocalRegistry(command)
}

/**
 * Holds if `command` in `step` builds and pushes an image with `docker buildx build --push`.
 * Pushes to a registry on the runner are ignored.
 */
private predicate isBuildxPushCommand(Run step, string command) {
  command = step.getScript().getACommand() and
  command.regexpMatch("(?i)^\\s*docker\\s+buildx\\s+build\\b.*\\s--push(?:=true)?(?:\\s|$).*") and
  not mentionsLocalRegistry(command)
}

/**
 * Holds if `step` uses `docker/build-push-action` to push an image, because `push` is set to a
 * value other than literal `false` or `outputs` sets `push=true`. Pushes to a registry on the
 * runner are ignored.
 */
private predicate isBuildPushActionPush(UsesStep step) {
  step.getCallee().toLowerCase() = "docker/build-push-action" and
  (
    exists(string push | push = step.getArgument("push").trim().toLowerCase() |
      not push = ["", "false"]
    )
    or
    step.getArgument("outputs").regexpMatch("(?is).*\\bpush\\s*=\\s*true\\b.*")
  ) and
  not mentionsLocalRegistry(step.getArgument(["tags", "outputs"]))
}

/** Gets the type of an artifact published by `step`. */
private string getAPublishedArtifactType(Step step) {
  (
    isDockerPushCommand(step, _) or
    isBuildxPushCommand(step, _) or
    isBuildPushActionPush(step)
  ) and
  result = "container"
}

// Workflow traversal
/** Gets a local reusable-workflow call to `callee`, if any. */
private ExternalJob getALocalCall(Workflow callee) {
  result = callee.(ReusableWorkflow).getACaller() and
  result.getCalleeNode().getValue().startsWith("./")
}

/** Holds if local composite action `action`, or one it calls, has an attestation step. */
private predicate compositeActionHasAttestation(CompositeAction action) {
  exists(UsesStep step |
    step.getEnclosingCompositeAction() = action and
    isAttestationStep(step)
  )
  or
  exists(CompositeAction inner |
    inner.getACallerStep().getEnclosingCompositeAction() = action and
    compositeActionHasAttestation(inner)
  )
}

/**
 * Holds if `workflow` can be triggered by `workflow_run` when `publisher` completes, so it can
 * attest artifacts that `publisher` produced.
 */
private predicate isFollowUpWorkflowOf(Workflow workflow, Workflow publisher) {
  exists(Event event |
    event = workflow.getOn().getAnEvent() and
    event.getName() = "workflow_run" and
    event.getAPropertyValue("workflows") = publisher.getName() and
    (
      not event.hasProperty("types")
      or
      event.getAnActivityType() = "completed"
    )
  )
}

/**
 * Holds if `workflow`, invoked with `oidc`, may create a GitHub build provenance attestation.
 * This includes attestation steps in the workflow, in local composite actions it calls, in local
 * reusable workflows it calls and in `workflow_run` follow-up workflows, and external or
 * unresolved reusable-workflow calls that may receive `id-token: write`.
 */
private predicate workflowMayAttest(Workflow workflow, TInvocationOidc oidc) {
  (
    exists(UsesStep attest |
      attest.getEnclosingWorkflow() = workflow and
      not exists(attest.getEnclosingCompositeAction()) and
      isAttestationStep(attest)
    )
    or
    exists(CompositeAction action |
      action.getACallerStep().getEnclosingWorkflow() = workflow and
      compositeActionHasAttestation(action)
    )
    or
    exists(Workflow followUp |
      isFollowUpWorkflowOf(followUp, workflow) and
      workflowMayAttest(followUp, Standalone())
    )
  )
  or
  exists(ExternalJob call | call.getEnclosingWorkflow() = workflow |
    // Attestations require `id-token: write`.
    not call = getALocalCall(_) and
    mayReceiveIdTokenWrite(call, oidc)
    or
    exists(Workflow callee |
      call = getALocalCall(callee) and
      workflowMayAttest(callee, getCalleeOidc(call, oidc))
    )
  )
}

/** Holds if `workflow` can be triggered independently of a reusable-workflow call. */
private predicate hasStandaloneTrigger(Workflow workflow) {
  not workflow instanceof ReusableWorkflow
  or
  exists(Event event |
    event = workflow.getOn().getAnEvent() and
    event.getName() != "workflow_call"
  )
}

/**
 * Holds if `workflow` can run in an invocation with `oidc` that has no attestation in its
 * invocation tree, either on its own or along a chain of local reusable-workflow calls.
 */
private predicate hasUnattestedInvocation(Workflow workflow, TInvocationOidc oidc) {
  not workflowMayAttest(workflow, oidc) and
  (
    oidc = Standalone() and hasStandaloneTrigger(workflow)
    or
    exists(ExternalJob call, TInvocationOidc callerOidc |
      call = getALocalCall(workflow) and
      hasUnattestedInvocation(call.getEnclosingWorkflow(), callerOidc) and
      oidc = getCalleeOidc(call, callerOidc)
    )
  )
}

/** A workflow step that publishes an artifact recognized by this library. */
class PublishStep extends Step {
  PublishStep() {
    not exists(this.getEnclosingCompositeAction()) and
    exists(getAPublishedArtifactType(this))
  }

  /** Gets the type of an artifact published by this step, such as `container`. */
  string getAnArtifactType() { result = getAPublishedArtifactType(this) }

  /**
   * Gets the type of an artifact published by this step that requires provenance, when some
   * invocation of the enclosing workflow has no recognized provenance for it.
   */
  string getAnUnattestedArtifactType() {
    result = this.getAnArtifactType() and
    requiresProvenance(result) and
    hasUnattestedInvocation(this.getEnclosingWorkflow(), _)
  }
}
