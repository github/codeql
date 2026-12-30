/**
 * Provides classes for working with GitHub Actions lockfiles.
 */

private import actions
private import codeql.actions.ast.internal.Yaml
private import codeql.util.FilePath

bindingset[caller]
private string localCompositeCallerPath(UsesStep caller) {
  exists(string reference |
    reference = caller.getCallee()
    or
    reference = caller.getCalleeNode().getValue()
  |
    (
      reference.startsWith("$/") or
      reference.startsWith("./") or
      reference.startsWith(".\\")
    ) and
    // Both prefixes are anchors, so an additional leading slash is not an absolute path.
    result =
      reference
          .suffix(2)
          .regexpReplaceAll("/{2,}", "/")
          .regexpReplaceAll("^/+", "")
          .regexpReplaceAll("/+$", "")
  )
}

bindingset[path]
private predicate hasDotSegment(string path) { path.splitAt("/") = [".", ".."] }

bindingset[path]
private predicate hasParentSegment(string path) { path.splitAt("/") = ["..", ".."] }

private class DotSegmentLocalCompositePath extends NormalizableFilepath {
  DotSegmentLocalCompositePath() {
    exists(UsesStep caller |
      isRepositoryActionStep(caller) and this = localCompositeCallerPath(caller)
    |
      hasDotSegment(this)
    )
  }
}

bindingset[caller]
private string normalizedLocalCompositeCallerPath(UsesStep caller) {
  exists(string path | path = localCompositeCallerPath(caller) |
    if path = ""
    then result = "."
    else
      if hasDotSegment(path)
      then result = path.(DotSegmentLocalCompositePath).getNormalizedPath()
      else result = path
  )
}

private string compositeActionPath(CompositeAction action) {
  result = actionDirectory(action.getLocation().getFile().getRelativePath())
}

private predicate callsLocalComposite(UsesStep caller, CompositeAction action) {
  isRepositoryActionStep(caller) and
  caller.getCallee().startsWith("$/") and
  not exists(caller.getVersion()) and
  normalizedLocalCompositeCallerPath(caller) = compositeActionPath(action)
}

private predicate isRepositoryActionStep(UsesStep caller) {
  exists(caller.getEnclosingCompositeAction())
  or
  exists(string path |
    path = caller.getEnclosingWorkflow().getLocation().getFile().getRelativePath()
  |
    // Repository-rooted references in imported workflows refer to their source repository.
    not caller.getCallee().startsWith("$/")
    or
    not path.startsWith(".github/reusable_workflows/") and
    not path.startsWith(".github/workflows/external/")
  )
}

bindingset[path]
private string actionDirectory(string path) {
  if path = ["action.yml", "action.yaml"]
  then result = "."
  else result = path.regexpReplaceAll("/action\\.(yml|yaml)$", "")
}

private predicate isLocalActionMetadata(YamlDocument metadata) {
  (
    metadata.getFile().getRelativePath().endsWith("/action.yml") or
    metadata.getFile().getRelativePath().endsWith("/action.yaml") or
    metadata.getFile().getRelativePath() = ["action.yml", "action.yaml"]
  ) and
  exists(YamlScalar using |
    metadata.(YamlMapping).lookup("runs").(YamlMapping).lookup("using") = using
  )
}

bindingset[path]
private predicate localActionMetadata(string path) {
  exists(YamlDocument metadata |
    isLocalActionMetadata(metadata) and
    path.toLowerCase() = actionDirectory(metadata.getFile().getRelativePath()).toLowerCase()
  )
}

private predicate localActionMetadataMayMatch(UsesStep caller) {
  exists(string path | path = normalizedLocalCompositeCallerPath(caller) |
    localActionMetadata(path)
    or
    exists(YamlDocument metadata, string actionPath |
      isLocalActionMetadata(metadata) and
      actionPath = actionDirectory(metadata.getFile().getRelativePath()) and
      path.toLowerCase().endsWith("/" + actionPath.toLowerCase())
    )
  )
}

private predicate localCompositePathMayTarget(UsesStep caller, CompositeAction action) {
  exists(string path | path = normalizedLocalCompositeCallerPath(caller) |
    // A caller may run on a case-insensitive filesystem; this is only a may-match.
    (
      path.toLowerCase() = compositeActionPath(action).toLowerCase()
      or
      caller.getCallee().startsWith("./") and
      path.toLowerCase().endsWith("/" + compositeActionPath(action).toLowerCase())
    )
  )
}

private predicate hasWorkspaceRedirectBefore(UsesStep caller) {
  exists(Step previous, StepsContainer container, int i, int j |
    previous.getContainer() = container and
    caller.getContainer() = container and
    container.getStep(i) = previous and
    container.getStep(j) = caller and
    i < j and
    (
      // Shell steps may replace or redirect paths in the workspace.
      previous instanceof Run
      or
      exists(UsesStep checkout |
        checkout = previous and
        checkout.getCallee().toLowerCase() = "actions/checkout" and
        exists(checkout.getArgument(["path", "repository"]))
      )
    )
  )
}

private predicate hasUnmatchedWorkspaceRelativeCaller() {
  exists(UsesStep caller |
    isRepositoryActionStep(caller) and
    caller.getCallee().startsWith("./") and
    (
      hasWorkspaceRedirectBefore(caller) or
      not localActionMetadataMayMatch(caller)
    )
  )
}

bindingset[caller]
private predicate hasUnresolvedLocalCompositePath(UsesStep caller) {
  isRepositoryActionStep(caller) and
  exists(string path, string normalized |
    path = localCompositeCallerPath(caller) and
    normalized = normalizedLocalCompositeCallerPath(caller)
  |
    (
      caller.getCalleeNode().getValue().indexOf("\\") >= 0 or
      path.indexOf("${{") >= 0 or
      normalized = ".." or
      normalized.startsWith("../")
    )
  )
}

private predicate hasUncoveredLocalCaller(CompositeAction action) {
  exists(UsesStep caller |
    isRepositoryActionStep(caller) and
    localCompositePathMayTarget(caller, action) and
    (
      caller.getCallee().startsWith("./")
      or
      caller.getCallee().startsWith("$/") and
      (
        hasParentSegment(caller.getCalleeNode().getValue()) or
        caller.getCalleeNode().getValue().indexOf("//") >= 0 or
        exists(caller.getVersion()) or
        not normalizedLocalCompositeCallerPath(caller) = compositeActionPath(action)
      )
    )
  )
}

private predicate isRepositoryRootAction(CompositeAction action) {
  action.getLocation().getFile().getRelativePath() = ["action.yml", "action.yaml"]
}

private predicate isPublishedCompositeAction(CompositeAction action) {
  isRepositoryRootAction(action)
  or
  exists(string path |
    path = action.getLocation().getFile().getRelativePath() and
    (
      path.endsWith("/action.yml") or
      path.endsWith("/action.yaml")
    ) and
    not path.startsWith(".github/actions/")
  )
}

private predicate compositeCaller(CompositeAction action, CompositeAction caller) {
  exists(UsesStep step |
    step.getEnclosingCompositeAction() = caller and
    callsLocalComposite(step, action)
  )
}

/** A `.github/workflows/actions.lock` file. */
class ActionsLock extends YamlDocument, YamlMapping {
  ActionsLock() { this.getFile().getRelativePath() = ".github/workflows/actions.lock" }

  pragma[nomagic]
  private predicate pins0(string workflowPath, string pinnedNwo, string ref) {
    exists(YamlSequence workflowPins, YamlScalar pinNode, YamlMapping dependency, string pin |
      this.lookup("workflows").(YamlMapping).lookup(workflowPath) = workflowPins and
      workflowPins.getElement(_) = pinNode and
      pin = pinNode.getValue() and
      pinnedNwo = pin.regexpCapture("^([^/@:]+/[^/@:]+)@([^:]+)$", 1) and
      ref = pin.regexpCapture("^([^/@:]+/[^/@:]+)@([^:]+)$", 2) and
      this.lookup("dependencies").(YamlMapping).lookup(pin) = dependency and
      dependency.lookup("ref").(YamlScalar).getValue() = ref and
      dependency
          .lookup("commit")
          .(YamlScalar)
          .getValue()
          .regexpMatch("^(sha1-[A-Fa-f0-9]{40}|sha256-[A-Fa-f0-9]{64})$")
    )
  }

  private predicate pinsInWorkflow(UsesStep uses, string ref, string workflowPath) {
    exists(string pinnedNwo, string nwo |
      this.pins0(workflowPath, pinnedNwo, ref) and
      nwo = uses.getCallee()
    |
      nwo.toLowerCase() = pinnedNwo.toLowerCase()
      or
      nwo.toLowerCase().prefix(pinnedNwo.length() + 1) = pinnedNwo.toLowerCase() + "/"
    )
  }

  /**
   * Holds if this lockfile pins the use at `uses` to `ref` with a full commit digest.
   * Repository pins also cover sub-actions such as `actions/cache/save`. For a use in a
   * local composite action, every known calling workflow must pin the dependency. Only
   * repository-rooted `$/` callers are covered; workspace-relative callers and external
   * consumers of published composite actions are not represented by the lockfile. Ambiguous
   * local paths may also prevent pinning.
   */
  predicate pins(UsesStep uses, string ref) {
    this.pinsInWorkflow(uses, ref,
      uses.getEnclosingWorkflow().getLocation().getFile().getRelativePath())
    or
    exists(CompositeAction action |
      action = uses.getEnclosingCompositeAction() and
      exists(CompositeAction ancestor, UsesStep caller, Workflow workflow |
        compositeCaller*(action, ancestor) and
        callsLocalComposite(caller, ancestor) and
        workflow = caller.getEnclosingWorkflow() and
        this.pinsInWorkflow(uses, ref, workflow.getLocation().getFile().getRelativePath())
      ) and
      not exists(CompositeAction ancestor |
        compositeCaller*(action, ancestor) and
        not exists(CompositeAction root, UsesStep caller, Workflow workflow |
          compositeCaller*(ancestor, root) and
          callsLocalComposite(caller, root) and
          workflow = caller.getEnclosingWorkflow()
        )
      ) and
      not exists(CompositeAction ancestor |
        compositeCaller*(action, ancestor) and
        (isPublishedCompositeAction(ancestor) or hasUncoveredLocalCaller(ancestor))
      ) and
      not exists(CompositeAction ancestor, UsesStep caller |
        compositeCaller*(action, ancestor) and
        callsLocalComposite(caller, ancestor) and
        (
          exists(Workflow workflow |
            workflow = caller.getEnclosingWorkflow() and
            not this.pinsInWorkflow(uses, ref, workflow.getLocation().getFile().getRelativePath())
          )
          or
          not exists(caller.getEnclosingWorkflow()) and
          not exists(caller.getEnclosingCompositeAction())
        )
      )
    ) and
    not hasUnmatchedWorkspaceRelativeCaller() and
    forall(UsesStep caller | isRepositoryActionStep(caller) |
      not hasUnresolvedLocalCompositePath(caller)
    )
  }
}
