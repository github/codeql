private import codeql.actions.ast.internal.Yaml
private import codeql.Locations
private import codeql.actions.Helper
private import codeql.actions.config.Config
private import codeql.actions.DataFlow

bindingset[text]
int numberOfLines(string text) { result = max(int i | exists(text.splitAt("\n", i))) }

/**
 * Gets the length of each line in the StringValue .
 */
bindingset[text]
int lineLength(string text, int i) { result = text.splitAt("\n", i).length() + 1 }

/**
 * Gets the sum of the length of the lines up to the given index.
 */
bindingset[text]
int partialLineLengthSum(string text, int i) {
  i in [0 .. numberOfLines(text)] and
  result = sum(int j, int length | j in [0 .. i] and length = lineLength(text, j) | length)
}

string getADelimitedExpression(YamlString s, int offset) {
  // We use `regexpFind` to obtain *all* matches of `${{...}}`,
  // not just the last (greedy match) or first (reluctant match).
  result =
    s.getValue()
        .regexpFind("\\$\\{\\{(?:[^}]|}(?!}))*+\\}\\}", _, offset)
        .regexpCapture("(\\$\\{\\{(?:[^}]|}(?!}))*+\\}\\})", 1)
        .trim()
}

private predicate yamlNodeLocationInfo(YamlNode n, File f, int sl, int sc, int el, int ec) {
  exists(@location_default loc |
    yaml_locations(n, loc) and
    locations_default(loc, f, sl, sc, el, ec)
  )
}

/**
 * Holds if `target` is a preceding YAML anchor definition in the same document
 * matching alias `a`, starting at `(sl, sc)`.
 */
private predicate precedingAnchor(YamlAliasNode a, YamlValue target, int sl, int sc) {
  exists(int aliasSl, int aliasSc |
    target.getAnchor() = a.getTarget() and
    target.getDocument() = a.getDocument() and
    yamlNodeLocationInfo(target, _, sl, sc, _, _) and
    yamlNodeLocationInfo(a, _, aliasSl, aliasSc, _, _) and
    (
      sl < aliasSl
      or
      sl = aliasSl and sc < aliasSc
    )
  )
}

/**
 * Resolves a YAML node to its underlying value by following YAML aliases
 * to their most recent preceding anchor definition in the same document,
 * without depending on `TLocation`.
 */
private YamlValue resolveYamlNode(YamlNode n) {
  result = n
  or
  exists(YamlAliasNode a, int sl, int sc |
    a = n and
    precedingAnchor(a, result, sl, sc) and
    not exists(int laterSl, int laterSc |
      precedingAnchor(a, _, laterSl, laterSc) and
      (
        laterSl > sl
        or
        laterSl = sl and laterSc > sc
      )
    )
  )
}

/**
 * Holds if mapping `m` directly maps `keyNode` (with string value `key`)
 * to `entryNode` (which resolves to `resolvedValue`), excluding merge keys (`<<`).
 */
private predicate directMappingEntry(
  YamlMapping m, YamlScalar keyNode, string key, YamlNode entryNode, YamlValue resolvedValue
) {
  exists(int i |
    keyNode = resolveYamlNode(m.getKeyNode(i)) and
    not keyNode instanceof YamlMergeKey and
    key = keyNode.getValue() and
    entryNode = m.getValueNode(i) and
    resolvedValue = resolveYamlNode(entryNode)
  )
}

private predicate directMappingHasKey(YamlMapping m, string key) {
  directMappingEntry(m, _, key, _, _)
}

private predicate directMergeTargetAt(YamlMapping m, int keyIdx, int seqIdx, YamlMapping target) {
  exists(YamlValue v |
    resolveYamlNode(m.getKeyNode(keyIdx)) instanceof YamlMergeKey and
    v = resolveYamlNode(m.getValueNode(keyIdx)) and
    (
      target = v and seqIdx = 0
      or
      target = resolveYamlNode(v.(YamlSequence).getElementNode(seqIdx))
    )
  )
}

/**
 * Holds if mapping `m` merges `target` directly via a `<<` merge key
 * (either `<<: *target` or `<<: [..., *target, ...]`).
 */
private predicate directMergeTarget(YamlMapping m, YamlMapping target) {
  directMergeTargetAt(m, _, _, target)
}

private predicate mappingHasKey(YamlMapping m, string key) {
  directMappingHasKey(m, key)
  or
  exists(YamlMapping target | directMergeTarget+(m, target) and directMappingHasKey(target, key))
}

private predicate mergePathWithoutEarlierSibling(YamlMapping m, YamlMapping target, string key) {
  exists(int keyIdx, int seqIdx, YamlMapping next |
    directMergeTargetAt(m, keyIdx, seqIdx, next) and
    mappingHasKey(next, key) and
    not exists(int earlierKeyIdx, int earlierSeqIdx, YamlMapping earlierTarget |
      directMergeTargetAt(m, earlierKeyIdx, earlierSeqIdx, earlierTarget) and
      (
        earlierKeyIdx < keyIdx
        or
        earlierKeyIdx = keyIdx and earlierSeqIdx < seqIdx
      ) and
      mappingHasKey(earlierTarget, key)
    ) and
    (
      target = next and directMappingHasKey(next, key)
      or
      not directMappingHasKey(next, key) and
      mergePathWithoutEarlierSibling(next, target, key)
    )
  )
}

/**
 * Holds if mapping `m` maps `keyNode` (with string value `key`) to `entryNode`
 * (which resolves to `resolvedValue`), respecting YAML merge keys (`<<`) and
 * overriding keys defined directly or in earlier merge targets.
 */
private predicate mappingLookupEntry(
  YamlMapping m, YamlScalar keyNode, string key, YamlNode entryNode, YamlValue resolvedValue
) {
  directMappingEntry(m, keyNode, key, entryNode, resolvedValue)
  or
  not directMappingHasKey(m, key) and
  exists(YamlMapping target |
    mergePathWithoutEarlierSibling(m, target, key) and
    directMappingEntry(target, keyNode, key, entryNode, resolvedValue)
  )
}

private predicate mappingLookup(
  YamlMapping m, string key, YamlNode entryNode, YamlValue resolvedValue
) {
  mappingLookupEntry(m, _, key, entryNode, resolvedValue)
}

private YamlValue mappingLookupValue(YamlMapping m, string key) { mappingLookup(m, key, _, result) }

private predicate yamlChildValue(YamlCollection parent, YamlNode entryNode, YamlValue child) {
  mappingLookup(parent, _, entryNode, child)
  or
  entryNode = parent.(YamlSequence).getElementNode(_) and
  child = resolveYamlNode(entryNode)
}

/**
 * Holds if `sub` is a collection reachable from `root` through YAML mappings
 * (including merge keys), sequences, and aliases. Terminates on cyclic YAML
 * because `YamlCollection` is finite.
 */
private predicate yamlReachableCollection(YamlCollection root, YamlCollection sub) {
  sub = root
  or
  exists(YamlCollection mid |
    yamlReachableCollection(root, mid) and
    yamlChildValue(mid, _, sub)
  )
}

/**
 * Holds if `(entryNode, scalar)` is a leaf scalar inside collection `root`
 * (following aliases, merge keys, and nested collections).
 */
private predicate yamlSubtreeScalar(YamlCollection root, YamlNode entryNode, YamlScalar scalar) {
  exists(YamlCollection container |
    yamlReachableCollection(root, container) and
    yamlChildValue(container, entryNode, scalar)
  )
}

/**
 * Holds if `(entryNode, scalar)` is a leaf scalar belonging to `m` under key `key`.
 */
private predicate mappingKeyOwnedScalar(
  YamlMapping m, string key, YamlNode entryNode, YamlScalar scalar
) {
  mappingLookup(m, key, entryNode, scalar)
  or
  exists(YamlCollection col |
    mappingLookup(m, key, _, col) and
    yamlSubtreeScalar(col, entryNode, scalar)
  )
}

private YamlNode syntacticMappingKey(YamlScalar value) {
  exists(YamlMapping m, int i |
    (
      value = m.getValueNode(i)
      or
      m.getValueNode(i).(YamlSequence).getElementNode(_) = value
    ) and
    result = m.getKeyNode(i)
  )
}

bindingset[rawExpression, exprOffset]
private predicate literalBlockExprLocation(
  YamlString value, string rawExpression, int exprOffset, int sl, int sc, int el, int ec
) {
  exists(string text, int vsl, int ksc, int r |
    text = value.getValue() and
    yamlNodeLocationInfo(value, _, vsl, _, _, _) and
    yamlNodeLocationInfo(syntacticMappingKey(value), _, _, ksc, _, _) and
    (
      r > 0 and
      partialLineLengthSum(text, r - 1) < exprOffset and
      partialLineLengthSum(text, r) >= exprOffset and
      sl = vsl + r + 1 and
      el = sl and
      sc = ksc + exprOffset - partialLineLengthSum(text, r - 1) + 2 - 1 and
      ec = sc + rawExpression.length() - 1
      or
      r = 0 and
      partialLineLengthSum(text, r) >= exprOffset and
      sl = vsl + r + 1 and
      el = sl and
      sc = ksc + 2 + exprOffset and
      ec = sc + rawExpression.length() - 1
    )
  )
}

/**
 * Holds if `resolved` is a member of `YamlMappingLikeNode` `node` under key/element name `name`.
 */
private YamlValue yamlMappingLikeGet(YamlMappingLikeNode node, string name) {
  mappingLookup(node, name, _, result)
  or
  exists(YamlSequence seq, YamlValue elem |
    seq = node and
    elem = resolveYamlNode(seq.getElementNode(_)) and
    elem.toString() = name and
    result = elem
  )
  or
  exists(YamlScalar scalar |
    scalar = node and
    scalar.getValue() = name and
    result = scalar
  )
}

private newtype TRootNode =
  TWorkflowRoot(YamlMapping n) {
    n instanceof YamlDocument and
    mappingLookupValue(n, "jobs") instanceof YamlMapping
  } or
  TCompositeActionRoot(YamlMapping n) {
    n instanceof YamlDocument and
    exists(File f |
      yamlNodeLocationInfo(n, f, _, _, _, _) and
      f.getBaseName() = ["action.yml", "action.yaml"]
    ) and
    mappingLookupValue(mappingLookupValue(n, "runs"), "using").(YamlScalar).getValue() = "composite"
  }

private newtype TTopLevelNode =
  TOnTop(TRootNode parent, YamlNode entry, YamlMappingLikeNode resolved) {
    exists(YamlMapping w |
      parent = TWorkflowRoot(w) and
      mappingLookup(w, "on", entry, resolved)
    )
  } or
  TRunsTop(TRootNode parent, YamlNode entry, YamlMapping resolved) {
    exists(YamlMapping a |
      parent = TCompositeActionRoot(a) and
      mappingLookup(a, "runs", entry, resolved)
    )
  } or
  TJobTop(TRootNode parent, string jobId, YamlNode entry, YamlMapping resolved) {
    exists(YamlMapping w, YamlMapping jobs |
      parent = TWorkflowRoot(w) and
      mappingLookup(w, "jobs", _, jobs) and
      mappingLookup(jobs, jobId, entry, resolved)
    )
  }

private newtype TMidLevelNode =
  TStepMid(TTopLevelNode parent, int index, YamlNode entry, YamlMapping resolved) {
    exists(YamlMapping containerMapping, YamlSequence stepsSeq |
      (
        parent = TJobTop(_, _, _, containerMapping)
        or
        parent = TRunsTop(_, _, containerMapping)
      ) and
      mappingLookup(containerMapping, "steps", _, stepsSeq) and
      entry = stepsSeq.getElementNode(index) and
      resolved = resolveYamlNode(entry)
    )
  } or
  TEventMid(TTopLevelNode parent, YamlScalar event, YamlNode entry, YamlMappingLikeNode resolved) {
    exists(YamlNode onEntry, YamlMappingLikeNode onResolved |
      parent = TOnTop(_, onEntry, onResolved) and
      (
        mappingLookupEntry(onResolved, event, _, entry, resolved)
        or
        exists(int i |
          entry = onResolved.(YamlSequence).getElementNode(i) and
          resolved = resolveYamlNode(entry) and
          event = resolved
        )
        or
        onResolved instanceof YamlScalar and
        entry = onEntry and
        resolved = onResolved and
        event = onResolved
      )
    )
  }

private newtype TSectionOwner =
  TSectionOwnerRoot(TRootNode n) or
  TSectionOwnerTop(TTopLevelNode n) or
  TSectionOwnerMid(TMidLevelNode n)

private newtype TSectionNode =
  TEnvSection(TSectionOwner parent, YamlNode entry, YamlMapping resolved) {
    exists(YamlMapping m |
      (
        parent = TSectionOwnerRoot(TWorkflowRoot(m))
        or
        parent = TSectionOwnerTop(TJobTop(_, _, _, m))
        or
        parent = TSectionOwnerMid(TStepMid(_, _, _, m))
      ) and
      mappingLookup(m, "env", entry, resolved)
    )
  } or
  TIfSection(TSectionOwner parent, YamlNode entry, YamlValue resolved) {
    exists(YamlMapping m |
      (
        parent = TSectionOwnerTop(TJobTop(_, _, _, m))
        or
        parent = TSectionOwnerMid(TStepMid(_, _, _, m))
      ) and
      mappingLookup(m, "if", entry, resolved)
    )
  } or
  TEnvironmentSection(TTopLevelNode parent, YamlNode entry, YamlValue resolved) {
    exists(YamlMapping m |
      parent = TJobTop(_, _, _, m) and
      mappingLookup(m, "environment", entry, resolved)
    )
  } or
  TPermissionsSection(TSectionOwner parent, YamlNode entry, YamlMappingLikeNode resolved) {
    exists(YamlMapping m |
      (
        parent = TSectionOwnerRoot(TWorkflowRoot(m))
        or
        parent = TSectionOwnerTop(TJobTop(_, _, _, m))
      ) and
      mappingLookup(m, "permissions", entry, resolved)
    )
  } or
  TDefaultsSection(TSectionOwner parent, YamlNode entry, YamlMapping resolved) {
    exists(YamlMapping m |
      (
        parent = TSectionOwnerRoot(TWorkflowRoot(m))
        or
        parent = TSectionOwnerTop(TJobTop(_, _, _, m))
      ) and
      mappingLookup(m, "defaults", entry, resolved)
    )
  } or
  TStrategySection(TSectionOwner parent, YamlNode entry, YamlMapping resolved) {
    exists(YamlMapping m |
      (
        parent = TSectionOwnerRoot(TWorkflowRoot(m))
        or
        parent = TSectionOwnerTop(TJobTop(_, _, _, m))
      ) and
      mappingLookup(m, "strategy", entry, resolved)
    )
  } or
  TNeedsSection(TTopLevelNode parent, YamlNode entry, YamlMappingLikeNode resolved) {
    exists(YamlMapping m |
      parent = TJobTop(_, _, _, m) and
      mappingLookup(m, "needs", entry, resolved)
    )
  } or
  TInputsSection(TSectionOwner parent, YamlNode entry, YamlMapping resolved) {
    exists(YamlMapping m |
      (
        parent = TSectionOwnerRoot(TCompositeActionRoot(m))
        or
        parent = TSectionOwnerMid(TEventMid(_, _, _, m))
      ) and
      mappingLookup(m, "inputs", entry, resolved)
    )
  } or
  TOutputsSection(TSectionOwner parent, YamlNode entry, YamlMapping resolved) {
    exists(YamlMapping m |
      (
        parent = TSectionOwnerRoot(TCompositeActionRoot(m))
        or
        parent = TSectionOwnerTop(TJobTop(_, _, _, m))
        or
        parent = TSectionOwnerMid(TEventMid(_, _, _, m))
      ) and
      mappingLookup(m, "outputs", entry, resolved)
    )
  }

private newtype TInputItemNode =
  TInputItem(TSectionNode parent, YamlScalar nameKey, YamlNode entry, YamlValue resolved) {
    exists(YamlMapping inputsMap |
      parent = TInputsSection(_, _, inputsMap) and
      mappingLookupEntry(inputsMap, nameKey, _, entry, resolved)
    )
  }

private newtype TScalarOwner =
  TScalarOwnerRoot(TRootNode n) or
  TScalarOwnerTop(TTopLevelNode n) or
  TScalarOwnerMid(TMidLevelNode n) or
  TScalarOwnerSection(TSectionNode n) or
  TScalarOwnerInput(TInputItemNode n)

private predicate scalarOwnerOwnedScalar(TScalarOwner owner, YamlNode entry, YamlScalar resolved) {
  // Workflow: non-structural workflow keys
  exists(YamlMapping w, string k |
    owner = TScalarOwnerRoot(TWorkflowRoot(w)) and
    k = ["name", "run-name", "concurrency"] and
    mappingKeyOwnedScalar(w, k, entry, resolved)
  )
  or
  // CompositeAction: non-structural action.yml keys
  exists(YamlMapping a, string k |
    owner = TScalarOwnerRoot(TCompositeActionRoot(a)) and
    k = ["name", "author", "description", "branding"] and
    mappingKeyOwnedScalar(a, k, entry, resolved)
  )
  or
  // Runs: non-structural composite `runs` keys
  exists(YamlMapping runs |
    owner = TScalarOwnerTop(TRunsTop(_, _, runs)) and
    mappingKeyOwnedScalar(runs, "using", entry, resolved)
  )
  or
  // Job: non-structural job keys
  exists(YamlMapping job, string k |
    owner = TScalarOwnerTop(TJobTop(_, _, _, job)) and
    k =
      [
        "name", "runs-on", "concurrency", "timeout-minutes", "continue-on-error", "container",
        "services", "uses", "with", "secrets", "snapshot"
      ] and
    mappingKeyOwnedScalar(job, k, entry, resolved)
  )
  or
  // Step: non-structural step keys
  exists(YamlMapping step, string k |
    owner = TScalarOwnerMid(TStepMid(_, _, _, step)) and
    k =
      [
        "id", "name", "uses", "run", "working-directory", "shell", "with", "continue-on-error",
        "timeout-minutes"
      ] and
    mappingKeyOwnedScalar(step, k, entry, resolved)
  )
  or
  // Event: non-structural `on.<event>` keys
  exists(YamlMapping ev, string k |
    owner = TScalarOwnerMid(TEventMid(_, _, _, ev)) and
    k =
      [
        "types", "branches", "branches-ignore", "tags", "tags-ignore", "paths", "paths-ignore",
        "workflows", "secrets", "names", "versions"
      ] and
    mappingKeyOwnedScalar(ev, k, entry, resolved)
  )
  or
  // Env, Defaults, Strategy, Outputs: all mapping values
  exists(YamlMapping m |
    (
      owner = TScalarOwnerSection(TEnvSection(_, _, m))
      or
      owner = TScalarOwnerSection(TDefaultsSection(_, _, m))
      or
      owner = TScalarOwnerSection(TStrategySection(_, _, m))
      or
      owner = TScalarOwnerSection(TOutputsSection(_, _, m))
    ) and
    yamlSubtreeScalar(m, entry, resolved)
  )
  or
  // If, Environment, Permissions, Needs: scalar directly or nested collection
  exists(YamlNode secEntry, YamlValue secVal |
    (
      owner = TScalarOwnerSection(TIfSection(_, secEntry, secVal))
      or
      owner = TScalarOwnerSection(TEnvironmentSection(_, secEntry, secVal))
      or
      owner = TScalarOwnerSection(TPermissionsSection(_, secEntry, secVal))
      or
      owner = TScalarOwnerSection(TNeedsSection(_, secEntry, secVal))
    ) and
    (
      secVal instanceof YamlScalar and entry = secEntry and resolved = secVal
      or
      secVal instanceof YamlCollection and yamlSubtreeScalar(secVal, entry, resolved)
    )
  )
  or
  // Input item: properties inside the input definition mapping (e.g. `default`, `description`)
  exists(YamlValue inputVal |
    owner = TScalarOwnerInput(TInputItem(_, _, _, inputVal)) and
    inputVal instanceof YamlCollection and
    yamlSubtreeScalar(inputVal, entry, resolved)
  )
}

private newtype TScalarNode =
  TScalarNodeMk(TScalarOwner parent, YamlNode entry, YamlScalar resolved) {
    scalarOwnerOwnedScalar(parent, entry, resolved)
  }

private newtype TExpressionItemNode =
  TExpressionItem(TScalarNode parent, string raw, int exprOffset) {
    exists(YamlString value |
      parent = TScalarNodeMk(_, _, value) and
      raw = getADelimitedExpression(value, exprOffset)
    )
    or
    // `if`'s conditions do not need to be delimited with ${{}}
    exists(YamlString value |
      parent = TScalarNodeMk(TScalarOwnerSection(TIfSection(_, _, _)), _, value) and
      raw = value.getValue() and
      exprOffset = 1
    )
  }

private newtype TAstNode =
  TAstRoot(TRootNode n) or
  TAstTop(TTopLevelNode n) or
  TAstMid(TMidLevelNode n) or
  TAstSection(TSectionNode n) or
  TAstInput(TInputItemNode n) or
  TAstScalar(TScalarNode n) or
  TAstExpression(TExpressionItemNode n)

private AstNodeImpl sectionOwnerToAst(TSectionOwner owner) {
  exists(TRootNode r | owner = TSectionOwnerRoot(r) and result = TAstRoot(r))
  or
  exists(TTopLevelNode t | owner = TSectionOwnerTop(t) and result = TAstTop(t))
  or
  exists(TMidLevelNode m | owner = TSectionOwnerMid(m) and result = TAstMid(m))
}

private AstNodeImpl scalarOwnerToAst(TScalarOwner owner) {
  exists(TRootNode r | owner = TScalarOwnerRoot(r) and result = TAstRoot(r))
  or
  exists(TTopLevelNode t | owner = TScalarOwnerTop(t) and result = TAstTop(t))
  or
  exists(TMidLevelNode m | owner = TScalarOwnerMid(m) and result = TAstMid(m))
  or
  exists(TSectionNode s | owner = TScalarOwnerSection(s) and result = TAstSection(s))
  or
  exists(TInputItemNode i | owner = TScalarOwnerInput(i) and result = TAstInput(i))
}

abstract class AstNodeImpl extends TAstNode {
  AstNodeImpl getAChildNode() { result.getParentNode() = this }

  abstract AstNodeImpl getParentNode();

  abstract string getAPrimaryQlClass();

  abstract Location getLocation();

  abstract YamlNode getNode();

  abstract string toString();

  /**
   * Gets the enclosing Job.
   */
  JobImpl getEnclosingJob() {
    result.getAChildNode*() = this.getParentNode() or
    result = this.getEnclosingCompositeAction().getACallerJob()
  }

  /**
   * Gets and Event triggering this node.
   */
  EventImpl getATriggerEvent() {
    result = this.getEnclosingJob().getATriggerEvent()
    or
    not exists(this.getEnclosingJob()) and result = this.getEnclosingWorkflow().getATriggerEvent()
  }

  /**
   * Gets the enclosing Step.
   */
  StepImpl getEnclosingStep() {
    this instanceof StepImpl and
    result = this
    or
    this instanceof ScalarValueImpl and
    result.getAChildNode*() = this.getParentNode()
  }

  /**
   * Gets the enclosing workflow if any.
   */
  WorkflowImpl getEnclosingWorkflow() { this = result.getAChildNode*() }

  /**
   * Gets the enclosing composite action if any.
   */
  CompositeActionImpl getEnclosingCompositeAction() { this = result.getAChildNode*() }

  /**
   * Gets a environment variable expression by name in the scope of the current node.
   */
  ExpressionImpl getInScopeEnvVarExpr(string name) {
    exists(EnvImpl env |
      result = env.getEnvVarExpr(name) and
      env.getParentNode().getAChildNode*() = this
    )
  }

  ScalarValueImpl getInScopeDefaultValue(string name, string prop) {
    exists(DefaultsImpl dft |
      this.getEnclosingJob() = dft.getParentNode() and
      result = dft.getValue(name, prop)
    )
    or
    not exists(DefaultsImpl dft | this.getEnclosingJob() = dft.getParentNode()) and
    exists(DefaultsImpl dft |
      this.getEnclosingWorkflow() = dft.getParentNode() and
      result = dft.getValue(name, prop)
    )
  }
}

class ScalarValueImpl extends AstNodeImpl, TAstScalar {
  TScalarOwner owner;
  YamlNode entry;
  YamlScalar value;

  ScalarValueImpl() { this = TAstScalar(TScalarNodeMk(owner, entry, value)) }

  override string toString() { result = value.getValue() }

  override AstNodeImpl getParentNode() { result = scalarOwnerToAst(owner) }

  override string getAPrimaryQlClass() { result = "ScalarValueImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlScalar getNode() { result = value }

  /** Gets the syntactic YAML node (possibly an alias) for this scalar occurrence. */
  YamlNode getEntryNode() { result = entry }

  string getValue() { result = value.getValue() }
}

class ShellScriptImpl extends ScalarValueImpl {
  ShellScriptImpl() {
    exists(RunImpl r |
      this.getParentNode() = r and
      mappingLookup(r.getNode(), "run", entry, value)
    )
  }

  string getRawScript() { result = this.getValue().regexpReplaceAll("\\\\\\s*\n", "") }

  RunImpl getEnclosingRun() { result = this.getParentNode() }

  abstract string getStmt(int i);

  abstract string getAStmt();

  abstract string getCommand(int i);

  string getACommand() {
    if this.getEnclosingRun().getShell().startsWith("bash")
    then result = this.(BashShellScript).getACommand()
    else
      if this.getEnclosingRun().getShell().startsWith("pwsh")
      then result = this.(PowerShellScript).getACommand()
      else result = "NOT IMPLEMENTED"
  }

  abstract string getFileReadCommand(int i);

  abstract string getAFileReadCommand();

  abstract predicate getAssignment(int i, string name, string data);

  abstract predicate getAnAssignment(string name, string data);

  abstract predicate getAWriteToGitHubEnv(string name, string data);

  abstract predicate getAWriteToGitHubOutput(string name, string data);

  abstract predicate getAWriteToGitHubPath(string data);

  abstract predicate getAnEnvReachingGitHubOutputWrite(string var, string output_field);

  abstract predicate getACmdReachingGitHubOutputWrite(string cmd, string output_field);

  abstract predicate getAnEnvReachingGitHubEnvWrite(string var, string output_field);

  abstract predicate getACmdReachingGitHubEnvWrite(string cmd, string output_field);

  abstract predicate getAnEnvReachingGitHubPathWrite(string var);

  abstract predicate getACmdReachingGitHubPathWrite(string cmd);

  abstract predicate getAnEnvReachingArgumentInjectionSink(
    string var, string command, string argument
  );

  abstract predicate getACmdReachingArgumentInjectionSink(
    string cmd, string command, string argument
  );

  abstract predicate fileToGitHubEnv(string path);

  abstract predicate fileToGitHubOutput(string path);

  abstract predicate fileToGitHubPath(string path);
}

class ExpressionImpl extends AstNodeImpl, TAstExpression {
  TScalarNode parentScalar;
  YamlString value;
  string rawExpression;
  string fullExpression;
  int exprOffset;

  ExpressionImpl() {
    this = TAstExpression(TExpressionItem(parentScalar, rawExpression, exprOffset - 1)) and
    parentScalar = TScalarNodeMk(_, _, value) and
    if rawExpression.trim().regexpMatch("\\$\\{\\{.*\\}\\}")
    then
      fullExpression = rawExpression.trim().regexpCapture("\\$\\{\\{\\s*(.*)\\s*\\}\\}", 1).trim()
    else fullExpression = rawExpression.trim()
  }

  override string toString() { result = fullExpression }

  override ScalarValueImpl getParentNode() { result = TAstScalar(parentScalar) }

  override string getAPrimaryQlClass() { result = "ExpressionImpl" }

  override YamlNode getNode() { none() }

  string getExpression() { result = fullExpression }

  string getFullExpression() { result = fullExpression }

  string getRawExpression() { result = rawExpression }

  /** Gets the 1-based character offset of this expression within its enclosing scalar. */
  int getOffset() { result = exprOffset }

  /**
   * Gets the absolute coordinates of the expression.
   */
  predicate expressionLocation(int sl, int sc, int el, int ec) {
    exists(int lineDiff, string text, string style, int vsl, int vsc, int vel, int vec |
      text = value.getValue() and
      yamlNodeLocationInfo(value, _, vsl, vsc, vel, vec) and
      lineDiff = vel - vsl and
      style = value.getStyle()
    |
      // eg:
      //  - run: echo "hello"
      //  - run: 'echo "hello"'
      //  - run: "echo 'hello'"
      style = ["", "\"", "'"] and
      lineDiff = 0 and
      sl = vsl and
      el = sl and
      sc = vsc + exprOffset and
      ec = sc + rawExpression.length() - 1
      or
      // eg:
      //  - run: "echo 'hello'
      //      echo 'hello'"
      //  - run: "echo 'hello'
      //     echo 'hello'
      //     echo 'hello'"
      style = ["", "\"", "'"] and
      lineDiff > 0 and
      sl = vsl and
      el = vel and
      sc = vsc and
      ec = vec
      or
      // eg:
      //  - run: |
      //      echo "hello"
      //  - run: |
      //      echo "hello"
      //      echo "bye"
      style = "|" and
      (
        literalBlockExprLocation(value, rawExpression, exprOffset, sl, sc, el, ec)
        or
        not literalBlockExprLocation(value, rawExpression, exprOffset, _, _, _, _) and
        sl = vsl and
        el = vel and
        sc = vsc and
        ec = vec
      )
      or
      // eg:
      //  - run: >
      //      echo "hello"
      //  - run: >
      //      echo "hello"
      //      echo "hello"
      style = ">" and
      (
        exists(int ksc |
          yamlNodeLocationInfo(syntacticMappingKey(value), _, _, ksc, _, _) and
          vsl < vel and
          sl = vsl + 1 and
          el = vel and
          sc = ksc and
          ec = vec
        )
        or
        (not exists(syntacticMappingKey(value)) or vsl >= vel) and
        sl = vsl and
        el = vel and
        sc = vsc and
        ec = vec
      )
    )
  }

  override Location getLocation() {
    exists(Location loc |
      this.hasLocationInfo(loc.getFile().getAbsolutePath(), loc.getStartLine(),
        loc.getStartColumn(), loc.getEndLine(), loc.getEndColumn()) and
      result = loc
    )
  }

  predicate hasLocationInfo(string path, int sl, int sc, int el, int ec) {
    exists(File f |
      yamlNodeLocationInfo(value, f, _, _, _, _) and
      path = f.getAbsolutePath() and
      this.expressionLocation(sl, sc, el, ec)
    )
  }
}

class CompositeActionImpl extends AstNodeImpl, TAstRoot {
  YamlMapping n;

  CompositeActionImpl() { this = TAstRoot(TCompositeActionRoot(n)) }

  override string toString() { result = n.toString() }

  override AstNodeImpl getParentNode() { none() }

  override string getAPrimaryQlClass() { result = "CompositeActionImpl" }

  override Location getLocation() { result = n.getLocation() }

  override YamlMapping getNode() { result = n }

  RunsImpl getRuns() { result.getParentNode() = this }

  OutputsImpl getOutputs() { result.getParentNode() = this }

  ExpressionImpl getAnOutputExpr() { result = this.getOutputs().getAnOutputExpr() }

  ExpressionImpl getOutputExpr(string name) { result = this.getOutputs().getOutputExpr(name) }

  InputsImpl getInputs() { result.getParentNode() = this }

  InputImpl getAnInput() { result = this.getInputs().getAnInput() }

  InputImpl getInput(string name) { result = this.getInputs().getInput(name) }

  LocalJobImpl getACallerJob() { result = this.getACallerStep().getEnclosingJob() }

  UsesStepImpl getACallerStep() {
    exists(DataFlow::CallNode call |
      call.getCalleeNode() = this and
      result = call.getCfgNode().getAstNode()
    )
  }

  string getResolvedPath() {
    result =
      ["", "./"] +
        this.getLocation()
            .getFile()
            .getRelativePath()
            .replaceAll(getRepoRoot(), "")
            .replaceAll("/action.yml", "")
            .replaceAll("/action.yaml", "")
            .replaceAll(".github/actions/external/", "")
  }

  private predicate hasExplicitSecretAccess() {
    // the job accesses a secret other than GITHUB_TOKEN
    exists(SecretsExpressionImpl expr |
      expr.getEnclosingCompositeAction() = this and not expr.getFieldName() = "GITHUB_TOKEN"
    )
  }

  private predicate hasExplicitWritePermission() {
    // a calling job has an explicit write permission
    this.getACallerJob().getPermissions().getAPermission().endsWith("write")
  }

  /** Holds if the action is privileged. */
  predicate isPrivileged() {
    // there is a calling job that defines explicit write permissions
    this.hasExplicitWritePermission()
    or
    // the actions has an explicit secret accesses
    this.hasExplicitSecretAccess()
    or
    // there is a privileged caller job
    (
      this.getACallerJob().isPrivileged()
      or
      not this.getACallerJob().isPrivileged() and
      this.getACallerJob().getATriggerEvent().isPrivileged()
    )
  }

  override EventImpl getATriggerEvent() { result = this.getACallerJob().getATriggerEvent() }
}

class WorkflowImpl extends AstNodeImpl, TAstRoot {
  YamlMapping n;

  WorkflowImpl() { this = TAstRoot(TWorkflowRoot(n)) }

  override string toString() { result = n.toString() }

  override AstNodeImpl getParentNode() { none() }

  override string getAPrimaryQlClass() { result = "WorkflowImpl" }

  override Location getLocation() { result = n.getLocation() }

  override YamlMapping getNode() { result = n }

  /** Gets the `on` trigger events for this workflow. */
  OnImpl getOn() { result.getParentNode() = this }

  /** Gets the 'global' `env` mapping in this workflow. */
  EnvImpl getEnv() { result.getParentNode() = this }

  /** Gets the name of the workflow. */
  string getName() { result = mappingLookupValue(n, "name").(YamlString).getValue() }

  /** Gets the job within this workflow with the given job ID. */
  JobImpl getJob(string jobId) { result.getParentNode() = this and result.getId() = jobId }

  /** Gets a job within this workflow */
  JobImpl getAJob() { result.getParentNode() = this }

  /** Gets the permissions granted to this workflow. */
  PermissionsImpl getPermissions() { result.getParentNode() = this }

  /** Gets the trigger event that starts this workflow. */
  override EventImpl getATriggerEvent() { this.getOn().getAnEvent() = result }

  /** Gets the strategy for this workflow. */
  StrategyImpl getStrategy() { result.getParentNode() = this }
}

class ReusableWorkflowImpl extends WorkflowImpl {
  EventImpl workflowCallEvent;

  ReusableWorkflowImpl() {
    workflowCallEvent = this.getOn().getAnEvent() and
    workflowCallEvent.getName() = "workflow_call"
  }

  override EventImpl getATriggerEvent() {
    // The trigger event for a reusable workflow is the trigger event of the caller workflow
    this.getACaller().getEnclosingWorkflow().getOn().getAnEvent() = result
    or
    // or the trigger event of the workflow if it has any other than workflow_call
    this.getOn().getAnEvent() = result and not result.getName() = "workflow_call"
  }

  OutputsImpl getOutputs() { result.getParentNode() = workflowCallEvent }

  ExpressionImpl getAnOutputExpr() { result = this.getOutputs().getAnOutputExpr() }

  ExpressionImpl getOutputExpr(string name) { result = this.getOutputs().getOutputExpr(name) }

  InputsImpl getInputs() { result.getParentNode() = workflowCallEvent }

  InputImpl getAnInput() { result = this.getInputs().getAnInput() }

  InputImpl getInput(string name) { result = this.getInputs().getInput(name) }

  ExternalJobImpl getACaller() {
    exists(DataFlow::CallNode call |
      call.getCalleeNode() = this and
      result = call.getCfgNode().getAstNode()
    )
  }

  string getResolvedPath() {
    result =
      ["", "./"] +
        this.getLocation()
            .getFile()
            .getRelativePath()
            .replaceAll(getRepoRoot(), "")
            .replaceAll(".github/workflows/external/", "")
  }
}

class InputsImpl extends AstNodeImpl, TAstSection {
  TSectionOwner owner;
  YamlNode entry;
  YamlMapping n;

  InputsImpl() { this = TAstSection(TInputsSection(owner, entry, n)) }

  override string toString() { result = n.toString() }

  override AstNodeImpl getParentNode() { result = sectionOwnerToAst(owner) }

  override string getAPrimaryQlClass() { result = "InputsImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlMapping getNode() { result = n }

  InputImpl getAnInput() { result.getParentNode() = this }

  InputImpl getInput(string name) {
    result.getParentNode() = this and
    result.getNode().(YamlString).getValue() = name
  }
}

class DefaultsImpl extends AstNodeImpl, TAstSection {
  TSectionOwner owner;
  YamlNode entry;
  YamlMapping n;

  DefaultsImpl() { this = TAstSection(TDefaultsSection(owner, entry, n)) }

  override string toString() { result = n.toString() }

  override AstNodeImpl getParentNode() { result = sectionOwnerToAst(owner) }

  override string getAPrimaryQlClass() { result = "DefaultsImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlMapping getNode() { result = n }

  ScalarValueImpl getValue(string name, string prop) {
    result.getParentNode() = this and
    exists(YamlMapping sub |
      mappingLookup(n, name, _, sub) and
      mappingLookup(sub, prop, result.getEntryNode(), result.getNode())
    )
  }
}

class InputImpl extends AstNodeImpl, TAstInput {
  TSectionNode parentInputs;
  YamlScalar nameKey;
  YamlNode entry;
  YamlValue resolved;

  InputImpl() { this = TAstInput(TInputItem(parentInputs, nameKey, entry, resolved)) }

  override string toString() { result = nameKey.toString() }

  override InputsImpl getParentNode() { result = TAstSection(parentInputs) }

  override string getAPrimaryQlClass() { result = "InputImpl" }

  override Location getLocation() { result = nameKey.getLocation() }

  override YamlScalar getNode() { result = nameKey }
}

class OutputsImpl extends AstNodeImpl, TAstSection {
  TSectionOwner owner;
  YamlNode entry;
  YamlMapping n;

  OutputsImpl() { this = TAstSection(TOutputsSection(owner, entry, n)) }

  override string toString() { result = n.toString() }

  override AstNodeImpl getParentNode() { result = sectionOwnerToAst(owner) }

  override string getAPrimaryQlClass() { result = "OutputsImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlMapping getNode() { result = n }

  /** Gets an output expression. */
  ExpressionImpl getAnOutputExpr() { result = this.getOutputExpr(_) }

  /** Gets a specific output expression by name. */
  ExpressionImpl getOutputExpr(string name) {
    exists(ScalarValueImpl v |
      v.getParentNode() = this and
      result.getParentNode() = v and
      (
        exists(YamlMapping outMap |
          mappingLookup(n, name, _, outMap) and
          mappingLookup(outMap, "value", v.getEntryNode(), v.getNode())
        )
        or
        mappingLookup(n, name, v.getEntryNode(), v.getNode())
      )
    )
  }

  string getAnOutputName() { mappingLookupEntry(n, any(YamlString s), result, _, _) }
}

class PermissionsImpl extends AstNodeImpl, TAstSection {
  TSectionOwner owner;
  YamlNode entry;
  YamlMappingLikeNode n;

  PermissionsImpl() { this = TAstSection(TPermissionsSection(owner, entry, n)) }

  override string toString() { result = n.toString() }

  override AstNodeImpl getParentNode() { result = sectionOwnerToAst(owner) }

  override string getAPrimaryQlClass() { result = "PermissionsImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlMappingLikeNode getNode() { result = n }

  string getAScope() {
    result =
      [
        "actions", "attestations", "checks", "contents", "deployments", "discussions", "id-token",
        "issues", "packages", "pages", "pull-requests", "repository-projects", "security-events",
        "statuses"
      ]
  }

  string getAPermission() {
    exists(YamlMapping mapping, string scope |
      mapping = n and
      result = scope + ": " + mappingLookupValue(mapping, scope).(YamlScalar).getValue()
    )
    or
    exists(YamlScalar scalar |
      scalar = n and
      (
        scalar.getValue() = "write-all" and
        result = this.getAScope() + ":write"
        or
        scalar.getValue() = "read-all" and
        result = this.getAScope() + ":read"
      )
    )
  }

  bindingset[perm]
  string getPermission(string perm) {
    exists(string p |
      p = this.getAPermission() and p.matches(perm + ":%") and result = p.splitAt(":", 1).trim()
    )
  }
}

class StrategyImpl extends AstNodeImpl, TAstSection {
  TSectionOwner owner;
  YamlNode entry;
  YamlMapping n;

  StrategyImpl() { this = TAstSection(TStrategySection(owner, entry, n)) }

  override string toString() { result = n.toString() }

  override AstNodeImpl getParentNode() { result = sectionOwnerToAst(owner) }

  override string getAPrimaryQlClass() { result = "StrategyImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlMapping getNode() { result = n }

  YamlMapping getMatrix() { result = mappingLookupValue(n, "matrix") }

  /** Gets a specific matrix expression (YamlMapping) by name. */
  ExpressionImpl getMatrixVarExpr(string accessPath) {
    exists(MatrixAccessPathImpl p, ScalarValueImpl v |
      v.getParentNode() = this and
      p.toString() = accessPath and
      yamlMappingLikeGet(resolveMatrixAccessPath(this.getMatrix(), p), _) = v.getNode() and
      result.getParentNode() = v
    )
  }

  /** Gets an expression inside the matrix definition. */
  ExpressionImpl getAMatrixVarExpr() {
    exists(ScalarValueImpl v |
      v.getParentNode() = this and
      mappingKeyOwnedScalar(n, "matrix", v.getEntryNode(), v.getNode()) and
      result.getParentNode() = v
    )
  }
}

class NeedsImpl extends AstNodeImpl, TAstSection {
  TTopLevelNode parentJob;
  YamlNode entry;
  YamlMappingLikeNode n;

  NeedsImpl() { this = TAstSection(TNeedsSection(parentJob, entry, n)) }

  override string toString() { result = n.toString() }

  override JobImpl getParentNode() { result = TAstTop(parentJob) }

  override string getAPrimaryQlClass() { result = "NeedsImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlMappingLikeNode getNode() { result = n }

  /** Gets a job that needs to be run before the job defining these needs. */
  JobImpl getANeededJob() {
    exists(ScalarValueImpl s |
      s.getParentNode() = this and
      result.getId() = s.getValue() and
      result.getWorkflow() = this.getParentNode().getWorkflow()
    )
  }
}

class OnImpl extends AstNodeImpl, TAstTop {
  TRootNode parentWorkflow;
  YamlNode entry;
  YamlMappingLikeNode n;

  OnImpl() { this = TAstTop(TOnTop(parentWorkflow, entry, n)) }

  override string toString() { result = n.toString() }

  override WorkflowImpl getParentNode() { result = TAstRoot(parentWorkflow) }

  override string getAPrimaryQlClass() { result = "OnImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlMappingLikeNode getNode() { result = n }

  /** Gets an event that triggers the workflow. */
  EventImpl getAnEvent() { result.getParentNode() = this }
}

class EventImpl extends AstNodeImpl, TAstMid {
  TTopLevelNode parentOn;
  YamlScalar e;
  YamlNode entry;
  YamlMappingLikeNode n;

  EventImpl() { this = TAstMid(TEventMid(parentOn, e, entry, n)) }

  override string toString() { result = e.getValue() }

  override OnImpl getParentNode() { result = TAstTop(parentOn) }

  override string getAPrimaryQlClass() { result = "EventImpl" }

  override Location getLocation() {
    if e = n then result = entry.getLocation() else result = e.getLocation()
  }

  override YamlScalar getNode() { result = e }

  /** Gets the name of the event that triggers the workflow. */
  string getName() { result = e.getValue() }

  /** Gets the Yaml Node associated with the event if any */
  YamlMappingLikeNode getValueNode() { result = n }

  /** Gets an activity type */
  string getAnActivityType() {
    result = yamlMappingLikeGet(mappingLookupValue(n, "types"), _).(YamlScalar).getValue()
  }

  /** Gets a string value for any property (eg: branches, branches-ignore, etc.) */
  string getAPropertyValue(string prop) {
    result = yamlMappingLikeGet(mappingLookupValue(n, prop), _).(YamlScalar).getValue()
  }

  /** Holds if the event has a property with the given name */
  predicate hasProperty(string prop) { exists(this.getAPropertyValue(prop)) }

  /** Holds if the event can be triggered by an external actor. */
  predicate isExternallyTriggerable() {
    // the job is triggered by an event that can be triggered externally
    // except for workflow_run which requires additional checks
    externallyTriggerableEventsDataModel(this.getName()) and
    not this.getName() = "workflow_run"
    or
    this.getName() = "workflow_run" and
    // workflow_run cannot be externally triggered if the triggering workflow runs in the context of the default branch
    // An attacker can change the triggering workflow from any event to `pull_request` to trigger the workflow
    // in that case, the triggering workflow will run in the context of the PR head branch
    not exists(this.getAPropertyValue("branches"))
    or
    // the event is `workflow_call` and there is a caller workflow that can be triggered externally
    this.getName() = "workflow_call" and
    (
      // there are hints that this workflow is meant to be called by external triggers
      exists(ExpressionImpl expr, string external_trigger |
        expr.getEnclosingWorkflow() = this.getEnclosingWorkflow() and
        expr.getExpression().matches("%github.event" + external_trigger + "%") and
        externallyTriggerableEventsDataModel(external_trigger)
      )
      or
      this.getEnclosingWorkflow()
          .(ReusableWorkflowImpl)
          .getACaller()
          .getATriggerEvent()
          .isExternallyTriggerable()
    )
  }

  predicate isPrivileged() {
    // the Job is triggered by an event other than `pull_request`, or `workflow_call`
    not this.getName() = "pull_request" and
    not this.getName() = "workflow_call"
    or
    // Reusable Workflow with a privileged caller or we cant find a caller
    this.getName() = "workflow_call" and
    (
      this.getEnclosingWorkflow().(ReusableWorkflowImpl).getACaller().isPrivileged() or
      not exists(this.getEnclosingWorkflow().(ReusableWorkflowImpl).getACaller())
    )
  }
}

class JobImpl extends AstNodeImpl, TAstTop {
  YamlNode entry;
  YamlMapping n;
  string jobId;
  WorkflowImpl workflow;

  JobImpl() {
    exists(TRootNode parentWorkflow |
      this = TAstTop(TJobTop(parentWorkflow, jobId, entry, n)) and
      workflow = TAstRoot(parentWorkflow)
    )
  }

  override string toString() { result = "Job: " + jobId }

  override WorkflowImpl getParentNode() { result = workflow }

  override string getAPrimaryQlClass() { result = "JobImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlMapping getNode() { result = n }

  /** Gets the ID of this job, as a string. */
  string getId() { result = jobId }

  /** Gets the workflow this job belongs to. */
  WorkflowImpl getWorkflow() { result = workflow }

  EnvImpl getEnv() { result.getParentNode() = this }

  /** Gets a needed job. */
  JobImpl getANeededJob() {
    exists(NeedsImpl needs |
      needs.getParentNode() = this and
      result = needs.getANeededJob()
    )
  }

  /** Gets the declaration of the outputs for the job. */
  OutputsImpl getOutputs() { result.getParentNode() = this }

  /** Gets a Job output expression. */
  ExpressionImpl getAnOutputExpr() { result = this.getOutputs().getAnOutputExpr() }

  /** Gets a Job output expression given its name. */
  ExpressionImpl getOutputExpr(string name) { result = this.getOutputs().getOutputExpr(name) }

  /** Gets the condition that must be satisfied for this job to run. */
  IfImpl getIf() { result.getParentNode() = this }

  /** Gets the deployment environment to run the job on. */
  EnvironmentImpl getEnvironment() { result.getParentNode() = this }

  /** Gets the permissions for this job. */
  PermissionsImpl getPermissions() { result.getParentNode() = this }

  /** Gets the strategy for this job. */
  StrategyImpl getStrategy() { result.getParentNode() = this }

  /** Gets the trigger event that starts this workflow. */
  override EventImpl getATriggerEvent() {
    if this.getEnclosingWorkflow() instanceof ReusableWorkflowImpl
    then
      result = this.getEnclosingWorkflow().(ReusableWorkflowImpl).getACaller().getATriggerEvent()
      or
      result = this.getEnclosingWorkflow().getATriggerEvent() and
      not result.getName() = "workflow_call"
    else result = this.getEnclosingWorkflow().getATriggerEvent()
  }

  /** Gets the runs-on field of the job. */
  string getARunsOnLabel() {
    exists(ScalarValueImpl lbl, YamlValue runson |
      lbl.getParentNode() = this and
      mappingLookup(n, "runs-on", _, runson) and
      (
        lbl.getNode() = runson
        or
        lbl.getNode() = resolveYamlNode(runson.(YamlSequence).getElementNode(_))
        or
        exists(YamlValue labels |
          mappingLookup(runson, "labels", _, labels) and
          (
            lbl.getNode() = labels
            or
            lbl.getNode() = resolveYamlNode(labels.(YamlSequence).getElementNode(_))
          )
        )
      )
    |
      (
        not exists(MatrixExpressionImpl e | e.getParentNode() = lbl) and
        result =
          lbl.getValue()
              .trim()
              .regexpReplaceAll("^('|\")", "")
              .regexpReplaceAll("('|\")$", "")
              .trim()
        or
        exists(MatrixExpressionImpl e |
          e.getParentNode() = lbl and
          result = e.getLiteralValues()
        )
      )
    )
  }

  private predicate hasExplicitSecretAccess() {
    // the job accesses a secret other than GITHUB_TOKEN
    exists(SecretsExpressionImpl expr |
      (expr.getEnclosingJob() = this or not exists(expr.getEnclosingJob())) and
      expr.getEnclosingWorkflow() = this.getEnclosingWorkflow() and
      not expr.getFieldName() = "GITHUB_TOKEN"
    )
  }

  private predicate hasExplicitNonePermission() {
    exists(this.getPermissions()) and not exists(this.getPermissions().getAPermission())
  }

  private predicate hasExplicitReadPermission() {
    // the job has not an explicit write permission
    exists(this.getPermissions().getAPermission()) and
    not this.getPermissions().getAPermission().endsWith("write")
  }

  private predicate hasExplicitWritePermission() {
    // the job has an explicit write permission
    this.getPermissions().getAPermission().endsWith("write")
  }

  private predicate hasImplicitNonePermission() {
    not exists(this.getPermissions()) and
    exists(this.getEnclosingWorkflow().getPermissions()) and
    not exists(this.getEnclosingWorkflow().getPermissions().getAPermission())
    or
    not exists(this.getPermissions()) and
    not exists(this.getEnclosingWorkflow().getPermissions()) and
    exists(this.getEnclosingWorkflow().(ReusableWorkflowImpl).getACaller().getPermissions()) and
    not exists(
      this.getEnclosingWorkflow()
          .(ReusableWorkflowImpl)
          .getACaller()
          .getPermissions()
          .getAPermission()
    )
  }

  private predicate hasImplicitReadPermission() {
    // the job has not an explicit write permission
    not exists(this.getPermissions()) and
    exists(this.getEnclosingWorkflow().getPermissions().getAPermission()) and
    not this.getEnclosingWorkflow().getPermissions().getAPermission().endsWith("write")
    or
    not exists(this.getPermissions()) and
    not exists(this.getEnclosingWorkflow().getPermissions()) and
    this.getEnclosingWorkflow()
        .(ReusableWorkflowImpl)
        .getACaller()
        .getPermissions()
        .getAPermission()
        .endsWith("read")
  }

  private predicate hasImplicitWritePermission() {
    // the job has an explicit write permission
    not exists(this.getPermissions()) and
    this.getEnclosingWorkflow().getPermissions().getAPermission().endsWith("write")
    or
    not exists(this.getPermissions()) and
    not exists(this.getEnclosingWorkflow().getPermissions()) and
    this.getEnclosingWorkflow()
        .(ReusableWorkflowImpl)
        .getACaller()
        .getPermissions()
        .getAPermission()
        .endsWith("write")
  }

  private predicate hasRuntimeData() {
    exists(string path, string trigger, string name, string secrets_source, string perms |
      workflowDataModel(path, trigger, name, secrets_source, perms, _) and
      path.trim() = this.getLocation().getFile().getRelativePath() and
      name.trim().matches(this.getId() + "%")
    )
  }

  private predicate hasRuntimeWritePermissions() {
    // the effective runtime permissions have write access
    exists(string path, string trigger, string name, string secrets_source, string perms |
      workflowDataModel(path, trigger, name, secrets_source, perms, _) and
      path.trim() = this.getLocation().getFile().getRelativePath() and
      name.trim().matches(this.getId() + "%") and
      // We cannot trust the permissions for pull_request events since they depend on the
      // provenance of the head branch (local vs fork)
      not trigger.trim() = "pull_request" and
      perms.toLowerCase().contains("write")
    )
  }

  /** Holds if the job is privileged. */
  predicate isPrivileged() {
    // the job has privileged runtime permissions
    this.hasRuntimeWritePermissions()
    or
    // the job has an explicit secret accesses
    this.hasExplicitSecretAccess()
    or
    // the job has an explicit write permission
    this.hasExplicitWritePermission()
    or
    // the job has no explicit permissions but the workflow has write permissions
    not exists(this.getPermissions()) and
    this.hasImplicitWritePermission()
  }

  /** Holds if the action is privileged and externally triggerable. */
  predicate isPrivilegedExternallyTriggerable(EventImpl event) {
    this.getATriggerEvent() = event and
    // job is triggereable by an external user
    event.isExternallyTriggerable() and
    // no matter if `pull_request` is granted write permissions or access to secrets
    // when the job is triggered by a `pull_request` event from a fork, they will get revoked
    not event.getName() = "pull_request" and
    (
      // job is privileged (write access or access to secrets)
      this.isPrivileged()
      or
      // the trigger event is __normally__ privileged
      event.isPrivileged() and
      // and we have no runtime data to prove otherwise
      not this.hasRuntimeData() and
      // and the job is not explicitly non-privileged
      not (
        (
          this.hasExplicitNonePermission() or
          this.hasImplicitNonePermission() or
          this.hasExplicitReadPermission() or
          this.hasImplicitReadPermission()
        ) and
        not this.hasExplicitSecretAccess()
      )
    )
  }
}

abstract class StepsContainerImpl extends AstNodeImpl {
  /** Gets any steps that are defined within this container. */
  StepImpl getAStep() { result.getParentNode() = this }

  /** Gets the step at the given index within this container. */
  StepImpl getStep(int i) { result.getParentNode() = this and result.getIndex() = i }

  /** Gets the first step within this container, if any. */
  StepImpl getFirstStep() { result = this.getStep(min(int i | exists(this.getStep(i)) | i)) }

  /** Gets the last step within this container, if any. */
  StepImpl getLastStep() { result = this.getStep(max(int i | exists(this.getStep(i)) | i)) }

  /** Gets the step immediately following `step` within this container, if any. */
  StepImpl getStepAfter(StepImpl step) {
    step.getParentNode() = this and
    exists(int nextIdx |
      nextIdx = min(int j | exists(this.getStep(j)) and j > step.getIndex() | j) and
      result = this.getStep(nextIdx)
    )
  }
}

class RunsImpl extends StepsContainerImpl, TAstTop {
  TRootNode parentAction;
  YamlNode entry;
  YamlMapping n;

  RunsImpl() { this = TAstTop(TRunsTop(parentAction, entry, n)) }

  override string toString() { result = n.toString() }

  override CompositeActionImpl getParentNode() { result = TAstRoot(parentAction) }

  override string getAPrimaryQlClass() { result = "RunsImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlMapping getNode() { result = n }

  /** Gets the action that this `runs` mapping is in. */
  CompositeActionImpl getAction() { result = this.getParentNode() }
}

class LocalJobImpl extends JobImpl, StepsContainerImpl {
  LocalJobImpl() { mappingLookup(n, "steps", _, _) }
}

class StepImpl extends AstNodeImpl, TAstMid {
  TTopLevelNode parentContainer;
  int stepIndex;
  YamlNode entry;
  YamlMapping n;

  StepImpl() { this = TAstMid(TStepMid(parentContainer, stepIndex, entry, n)) }

  override string toString() { result = n.toString() }

  override StepsContainerImpl getParentNode() { result = TAstTop(parentContainer) }

  override string getAPrimaryQlClass() { result = "StepImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlMapping getNode() { result = n }

  /** Gets the 0-based index of this step in its container's `steps` sequence. */
  int getIndex() { result = stepIndex }

  override JobImpl getEnclosingJob() {
    // if a step is within a composite action, we should follow the caller job
    result = this.getEnclosingCompositeAction().getACallerJob() or
    result = super.getEnclosingJob()
  }

  override EventImpl getATriggerEvent() { result = this.getEnclosingJob().getATriggerEvent() }

  EnvImpl getEnv() { result.getParentNode() = this }

  /** Gets the ID of this step, if any. */
  string getId() { result = mappingLookupValue(n, "id").(YamlString).getValue() }

  /** Gets the value of the `if` field in this step, if any. */
  IfImpl getIf() { result.getParentNode() = this }

  /** Gets the Runs or LocalJob that this step is in. */
  StepsContainerImpl getContainer() { result = this.getParentNode() }

  StepImpl getNextStep() {
    // if step is a uses step calling a local composite action, we should follow the called step
    this instanceof UsesStepImpl and
    exists(CompositeActionImpl a |
      a.getACallerStep() = this and
      result = a.getRuns().getFirstStep()
    )
    or
    // if step is the last step in a composite action, we should follow the next step in the caller
    exists(RunsImpl runs, StepsContainerImpl caller_container, StepImpl caller |
      this.getContainer() = runs and
      runs.getLastStep() = this and
      runs.getEnclosingCompositeAction().getACallerStep() = caller and
      caller.getContainer() = caller_container and
      result = caller_container.getStepAfter(caller)
    )
    or
    // next step in the same job/runs
    result = this.getContainer().getStepAfter(this)
  }

  /** Gets a step that follows this step. */
  StepImpl getAFollowingStep() {
    (
      // next steps in the same job/runs
      this.getContainer() = result.getContainer() and
      stepIndex < result.getIndex()
      or
      // next steps of the caller (in a composite action step)
      result = this.getEnclosingCompositeAction().getACallerStep().getAFollowingStep()
      or
      // if any of the next steps is a call to a local composite actions, we should follow it
      exists(StepImpl nextStep, CompositeActionImpl a |
        this.getContainer() = nextStep.getContainer() and
        nextStep = a.getACallerStep() and
        stepIndex < nextStep.getIndex() and
        result = a.getRuns().getAStep()
      )
    )
  }
}

class EnvironmentImpl extends AstNodeImpl, TAstSection {
  TTopLevelNode parentJob;
  YamlNode entry;
  YamlValue n;

  EnvironmentImpl() { this = TAstSection(TEnvironmentSection(parentJob, entry, n)) }

  override string toString() { result = n.toString() }

  override JobImpl getParentNode() { result = TAstTop(parentJob) }

  override string getAPrimaryQlClass() { result = "EnvironmentImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlScalar getNode() { result = n }

  /** Gets the environment name. */
  string getName() { result = n.(YamlScalar).getValue() }

  /** Gets the environmen name. */
  ExpressionImpl getNameExpr() {
    exists(ScalarValueImpl v |
      v.getParentNode() = this and
      v.getNode() = n and
      result.getParentNode() = v
    )
  }
}

class IfImpl extends AstNodeImpl, TAstSection {
  TSectionOwner owner;
  YamlNode entry;
  YamlValue n;

  IfImpl() { this = TAstSection(TIfSection(owner, entry, n)) }

  override string toString() { result = n.toString() }

  override AstNodeImpl getParentNode() { result = sectionOwnerToAst(owner) }

  override string getAPrimaryQlClass() { result = "IfImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlScalar getNode() { result = n }

  /** Gets the condition that must be satisfied for this job to run. */
  string getCondition() { result = n.(YamlScalar).getValue() }

  /** Gets the condition that must be satisfied for this job to run. */
  ExpressionImpl getConditionExpr() {
    exists(ScalarValueImpl v |
      v.getParentNode() = this and
      v.getNode() = n and
      result.getParentNode() = v
    )
  }

  /** Get condition scalar style. */
  string getConditionStyle() { result = n.(YamlScalar).getStyle() }
}

class EnvImpl extends AstNodeImpl, TAstSection {
  TSectionOwner owner;
  YamlNode entry;
  YamlMapping n;

  EnvImpl() { this = TAstSection(TEnvSection(owner, entry, n)) }

  override string toString() { result = n.toString() }

  override AstNodeImpl getParentNode() { result = sectionOwnerToAst(owner) }

  override string getAPrimaryQlClass() { result = "EnvImpl" }

  override Location getLocation() { result = entry.getLocation() }

  override YamlMapping getNode() { result = n }

  /** Gets an environment variable value given its name. */
  ScalarValueImpl getEnvVarValue(string name) {
    result.getParentNode() = this and
    mappingLookup(n, name, result.getEntryNode(), result.getNode())
  }

  /** Gets an environment variable value. */
  ScalarValueImpl getAnEnvVarValue() {
    result.getParentNode() = this and
    mappingLookup(n, _, result.getEntryNode(), result.getNode())
  }

  /** Gets an environment variable expressin given its name. */
  ExpressionImpl getEnvVarExpr(string name) { result.getParentNode() = this.getEnvVarValue(name) }

  /** Gets an environment variable expression. */
  ExpressionImpl getAnEnvVarExpr() { result.getParentNode() = this.getAnEnvVarValue() }
}

abstract class UsesImpl extends AstNodeImpl {
  abstract string getCallee();

  abstract ScalarValueImpl getCalleeNode();

  abstract string getVersion();

  int getMajorVersion() {
    result = this.getVersion().regexpReplaceAll("^v", "").regexpReplaceAll("\\..*", "").toInt()
  }

  private ScalarValueImpl getArgumentScalar(string key) {
    result.getParentNode() = this and
    exists(YamlMapping withMap |
      mappingLookup(this.getNode(), "with", _, withMap) and
      mappingLookup(withMap, key, result.getEntryNode(), result.getNode())
    )
  }

  /** Gets the argument expression for the given key. */
  string getArgument(string key) { result = this.getArgumentScalar(key).getValue() }

  /** Gets the argument expression for the given key (if it exists). */
  ExpressionImpl getArgumentExpr(string key) {
    result.getParentNode() = this.getArgumentScalar(key)
  }
}

/** A Uses step represents a call to an action that is defined in a GitHub repository. */
class UsesStepImpl extends StepImpl, UsesImpl {
  YamlNode usesEntry;
  YamlScalar u;

  UsesStepImpl() { mappingLookup(this.getNode(), "uses", usesEntry, u) }

  /** Gets the owner and name of the repository where the Action comes from, e.g. `actions/checkout` in `actions/checkout@v2`. */
  override string getCallee() {
    if u.getValue().indexOf("@") > 0
    then result = u.getValue().prefix(u.getValue().indexOf("@"))
    else result = u.getValue()
  }

  override ScalarValueImpl getCalleeNode() {
    result.getParentNode() = this and
    result.getEntryNode() = usesEntry and
    result.getNode() = u
  }

  /** Gets the version reference used when checking out the Action, e.g. `v2` in `actions/checkout@v2`. */
  override string getVersion() { result = u.getValue().suffix(u.getValue().indexOf("@") + 1) }

  override string toString() {
    if exists(this.getId()) then result = "Uses Step: " + this.getId() else result = "Uses Step"
  }
}

/**
 * Gets a regular expression that parses an `owner/repo@version` reference within a `uses` field in an Actions job step.
 * local repo: octo-org/this-repo/.github/workflows/workflow-1.yml@172239021f7ba04fe7327647b213799853a9eb89
 * local repo: ./.github/workflows/workflow-2.yml
 * remote repo: octo-org/another-repo/.github/workflows/workflow.yml@v1
 */
private string repoUsesParser() { result = "([^/]+)/([^/]+)/([^@]+)@(.+)" }

private string pathUsesParser() { result = "\\./(.+)" }

class ExternalJobImpl extends JobImpl, UsesImpl {
  YamlNode usesEntry;
  YamlScalar u;

  ExternalJobImpl() { mappingLookup(n, "uses", usesEntry, u) }

  override string getCallee() {
    if u.getValue().startsWith("./")
    then result = u.getValue().regexpCapture(pathUsesParser(), 1)
    else
      result =
        u.getValue().regexpCapture(repoUsesParser(), 1) + "/" +
          u.getValue().regexpCapture(repoUsesParser(), 2) + "/" +
          u.getValue().regexpCapture(repoUsesParser(), 3)
  }

  override ScalarValueImpl getCalleeNode() {
    result.getParentNode() = this and
    result.getEntryNode() = usesEntry and
    result.getNode() = u
  }

  /** Gets the version reference used when checking out the Action, e.g. `v2` in `actions/checkout@v2`. */
  override string getVersion() {
    exists(YamlString name |
      name = u and
      not name.getValue().matches("\\.%") and
      result = name.getValue().regexpCapture(repoUsesParser(), 4)
    )
  }
}

class RunImpl extends StepImpl {
  ScalarValueImpl scriptScalar;

  RunImpl() {
    exists(YamlNode scriptEntry, YamlScalar script |
      mappingLookup(this.getNode(), "run", scriptEntry, script) and
      scriptScalar.getParentNode() = this and
      scriptScalar.getEntryNode() = scriptEntry and
      scriptScalar.getNode() = script
    )
  }

  override string toString() {
    if exists(this.getId()) then result = "Run Step: " + this.getId() else result = "Run Step"
  }

  /** Gets the working directory for this `run` mapping. */
  string getWorkingDirectory() {
    if exists(mappingLookupValue(n, "working-directory").(YamlString).getValue())
    then
      result =
        mappingLookupValue(n, "working-directory")
            .(YamlString)
            .getValue()
            .regexpReplaceAll("^\\./", "GITHUB_WORKSPACE/")
    else result = "GITHUB_WORKSPACE/"
  }

  /** Gets the shell for this `run` mapping. */
  string getShell() {
    if exists(mappingLookupValue(n, "shell"))
    then result = mappingLookupValue(n, "shell").(YamlString).getValue()
    else
      if exists(this.getInScopeDefaultValue("run", "shell"))
      then result = this.getInScopeDefaultValue("run", "shell").getValue()
      else
        if this.getEnclosingJob().getARunsOnLabel().matches(["ubuntu%", "macos%"])
        then result = "bash"
        else
          if this.getEnclosingJob().getARunsOnLabel().startsWith("windows")
          then result = "pwsh"
          else result = "bash"
  }

  ShellScriptImpl getScript() { result = scriptScalar }

  ExpressionImpl getAnScriptExpr() { result.getParentNode() = scriptScalar }
}

/**
 * Holds if `${{ e }}` is a GitHub Actions expression evaluated within this YAML string.
 * See https://docs.github.com/en/free-pro-team@latest/actions/reference/context-and-expression-syntax-for-github-actions.
 * Only finds simple expressions like `${{ github.event.comment.body }}`, where the expression contains only alphanumeric characters, underscores, dots, or dashes.
 * Does not identify more complicated expressions like `${{ fromJSON(env.time) }}`, or ${{ format('{{Hello {0}!}}', github.event.head_commit.author.name) }}
 */
bindingset[s]
string getASimpleReferenceExpression(string s, int offset) {
  // If the expression is ${{ inputs.foo == "foo" }} we should not consider it as a simple reference
  // check that expression matches a simple reference or several simple references ORed with ||
  s.regexpMatch("([A-Za-z0-9'\\\"_\\[\\]\\*\\(\\)\\.\\-]+)(\\s*\\|\\|\\s*[A-Za-z0-9'\\\"_\\[\\]\\*\\(\\)\\.\\-]+)*") and
  // We use `regexpFind` to obtain *all* matches of `${{...}}`,
  // not just the last (greedy match) or first (reluctant match).
  result =
    s.trim()
        .regexpFind("[A-Za-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]+", _, offset)
        .regexpCapture("([A-Za-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]+)", _)
}

bindingset[s]
string getAFromJsonReferenceExpression(string s, int offset) {
  // We use `regexpFind` to obtain *all* matches of `${{...}}`,
  // not just the last (greedy match) or first (reluctant match).
  result =
    s.trim()
        .regexpFind("(?i)fromjson\\([a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]+\\)[a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]*",
          _, offset)
        .regexpCapture("(?i)fromjson\\(([a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]+)\\)[a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]*",
          1)
}

bindingset[s]
string getAToJsonReferenceExpression(string s, int offset) {
  // We use `regexpFind` to obtain *all* matches of `${{...}}`,
  // not just the last (greedy match) or first (reluctant match).
  result =
    s.trim()
        .regexpFind("(?i)tojson\\(\\s*[a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]+\\)[a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]*",
          _, offset)
        .regexpCapture("(?i)tojson\\(\\s*([a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]+)\\)[a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]*",
          1)
}

bindingset[s]
string getAJsonReferenceExpression(string s, int offset) {
  // We use `regexpFind` to obtain *all* matches of `${{...}}`,
  // not just the last (greedy match) or first (reluctant match).
  result =
    s.trim()
        .regexpFind("(?i)(from|to)json\\([a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]+\\)[a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]*",
          _, offset)
        .regexpCapture("(?i)(from|to)json\\(([a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]+)\\)[a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]*",
          2)
}

bindingset[s]
string getAJsonReferenceAccessPath(string s, int offset) {
  // We use `regexpFind` to obtain *all* matches of `${{...}}`,
  // not just the last (greedy match) or first (reluctant match).
  result =
    s.trim()
        .regexpFind("(?i)(from|to)json\\([a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]+\\)[a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]*",
          _, offset)
        .regexpCapture("(?i)(from|to)json\\(([a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]+)\\)([a-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]*)",
          3)
}

/**
 * A ${{}} expression accessing a sigcle context variable such as steps, needs, jobs, env, inputs, or matrix.
 * https://docs.github.com/en/actions/learn-github-actions/contexts#context-availability
 */
class SimpleReferenceExpressionImpl extends ExpressionImpl {
  SimpleReferenceExpressionImpl() {
    exists(getASimpleReferenceExpression(this.getFullExpression(), _))
    or
    exists(getAJsonReferenceExpression(this.getFullExpression(), _))
  }

  override string getExpression() {
    (
      result = getASimpleReferenceExpression(this.getFullExpression(), _)
      or
      exists(getAJsonReferenceExpression(this.getFullExpression(), _)) and
      result = this.getFullExpression()
    )
  }

  abstract string getFieldName();

  abstract AstNodeImpl getTarget();

  override string toString() { result = this.getFullExpression() }
}

class JsonReferenceExpressionImpl extends ExpressionImpl {
  string innerExpression;
  string accessPath;

  JsonReferenceExpressionImpl() {
    innerExpression = getAJsonReferenceExpression(this.getExpression(), _) and
    accessPath = getAJsonReferenceAccessPath(this.getExpression(), _)
  }

  string getInnerExpression() { result = innerExpression }

  string getAccessPath() { result = accessPath }
}

private string stepsCtxRegex() {
  result = wrapRegexp("steps\\.([A-Za-z0-9_-]+)\\.outputs\\.([A-Za-z0-9_-]+)")
}

private string needsCtxRegex() {
  result = wrapRegexp("needs\\.([A-Za-z0-9_-]+)\\.outputs\\.([A-Za-z0-9_-]+)")
}

private string jobsCtxRegex() {
  result = wrapRegexp("jobs\\.([A-Za-z0-9_-]+)\\.outputs\\.([A-Za-z0-9_-]+)")
}

private string envCtxRegex() { result = wrapRegexp("env\\.([A-Za-z0-9_-]+)") }

private string matrixCtxRegex() { result = wrapRegexp("matrix\\.(.+)") }

private string inputsCtxRegex() {
  result = wrapRegexp(["inputs\\.([A-Za-z0-9_-]+)", "github\\.event\\.inputs\\.([A-Za-z0-9_-]+)"])
}

private string secretsCtxRegex() { result = wrapRegexp("secrets\\.([A-Za-z0-9_-]+)") }

private string githubCtxRegex() {
  result = wrapRegexp("github\\.([A-Za-z0-9'\"_\\[\\]\\*\\(\\)\\.\\-]+)")
}

/**
 * Holds for an expression accesing the `github` context.
 * e.g. `${{ github.head_ref }}`
 */
class GitHubExpressionImpl extends SimpleReferenceExpressionImpl {
  GitHubExpressionImpl() {
    exists(string expr |
      (
        exists(getAJsonReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression()).regexpCapture("(?i)fromjson\\((.*)\\).*", 1)
        or
        exists(getASimpleReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression())
      ) and
      expr.regexpMatch(githubCtxRegex())
    )
  }

  override string getFieldName() {
    exists(string expr |
      (
        exists(getAJsonReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression()).regexpCapture("(?i)fromjson\\((.*)\\).*", 1)
        or
        exists(getASimpleReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression())
      ) and
      result = expr.regexpCapture(githubCtxRegex(), 1)
    )
  }

  override AstNodeImpl getTarget() { none() }
}

/**
 * Holds for an expression accesing the `secrets` context.
 * e.g. `${{ secrets.FOO }}`
 */
class SecretsExpressionImpl extends SimpleReferenceExpressionImpl {
  string fieldName;

  SecretsExpressionImpl() {
    exists(string expr |
      (
        exists(getAJsonReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression()).regexpCapture("(?i)fromjson\\((.*)\\).*", 1)
        or
        exists(getASimpleReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression())
      ) and
      expr.regexpMatch(secretsCtxRegex()) and
      fieldName = expr.regexpCapture(secretsCtxRegex(), 1)
    )
  }

  override string getFieldName() { result = fieldName }

  override AstNodeImpl getTarget() { none() }
}

/**
 * Holds for an expression accesing the `steps` context.
 * https://docs.github.com/en/actions/learn-github-actions/contexts#context-availability
 * e.g. `${{ steps.changed-files.outputs.all_changed_files }}`
 */
class StepsExpressionImpl extends SimpleReferenceExpressionImpl {
  string stepId;
  string fieldName;

  StepsExpressionImpl() {
    exists(string expr |
      (
        exists(getAJsonReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression()).regexpCapture("(?i)(from|to)json\\((.*)\\).*", 2)
        or
        exists(getASimpleReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression())
      ) and
      expr.regexpMatch(stepsCtxRegex()) and
      stepId = expr.regexpCapture(stepsCtxRegex(), 1) and
      fieldName = expr.regexpCapture(stepsCtxRegex(), 2)
    )
  }

  override string getFieldName() { result = fieldName }

  override AstNodeImpl getTarget() {
    (
      this.getEnclosingJob() = result.getEnclosingJob()
      or
      exists(CompositeActionImpl a |
        a.getAChildNode*() = this and
        a.getAChildNode*() = result
      )
    ) and
    result.(StepImpl).getId() = stepId
  }

  string getStepId() { result = stepId }
}

bindingset[a, b]
pragma[inline_late]
private predicate sameFile(AstNodeImpl a, AstNodeImpl b) {
  exists(File f |
    a.getLocation().getFile() = pragma[only_bind_into](f) and
    b.getLocation().getFile() = pragma[only_bind_into](f)
  )
}

/**
 * Holds for an expression accesing the `needs` context.
 * https://docs.github.com/en/actions/learn-github-actions/contexts#context-availability
 * e.g. `${{ needs.job1.outputs.foo}}`
 */
class NeedsExpressionImpl extends SimpleReferenceExpressionImpl {
  JobImpl neededJob;
  string fieldName;

  NeedsExpressionImpl() {
    exists(string expr |
      (
        exists(getAJsonReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression()).regexpCapture("(?i)(from|to)json\\((.*)\\).*", 2)
        or
        exists(getASimpleReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression())
      ) and
      expr.regexpMatch(needsCtxRegex()) and
      fieldName = expr.regexpCapture(needsCtxRegex(), 2) and
      neededJob.getId() = expr.regexpCapture(needsCtxRegex(), 1) and
      sameFile(neededJob, this)
    )
  }

  string getNeededJobId() { result = neededJob.getId() }

  override string getFieldName() { result = fieldName }

  override AstNodeImpl getTarget() {
    (
      this.getEnclosingJob().getANeededJob() = neededJob or
      this.getEnclosingJob() = neededJob
    ) and
    (
      // regular jobs
      neededJob.getOutputs() = result
      or
      // reusable workflow calling jobs
      neededJob.(ExternalJobImpl) = result
    )
  }
}

/**
 * Holds for an expression accesing the `jobs` context.
 * https://docs.github.com/en/actions/learn-github-actions/contexts#context-availability
 * e.g. `${{ jobs.job1.outputs.foo}}` (within reusable workflows)
 */
class JobsExpressionImpl extends SimpleReferenceExpressionImpl {
  string jobId;
  string fieldName;

  JobsExpressionImpl() {
    exists(string expr |
      (
        exists(getAJsonReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression()).regexpCapture("(?i)(from|to)json\\((.*)\\).*", 2)
        or
        exists(getASimpleReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression())
      ) and
      expr.regexpMatch(jobsCtxRegex()) and
      jobId = expr.regexpCapture(jobsCtxRegex(), 1) and
      fieldName = expr.regexpCapture(jobsCtxRegex(), 2)
    )
  }

  override string getFieldName() { result = fieldName }

  override AstNodeImpl getTarget() {
    exists(JobImpl job |
      job.getId() = jobId and
      sameFile(job, this) and
      job.getOutputs() = result
    )
  }
}

/**
 * Holds for an expression the `inputs` context.
 * https://docs.github.com/en/actions/learn-github-actions/contexts#context-availability
 * e.g. `${{ inputs.foo }}`
 */
class InputsExpressionImpl extends SimpleReferenceExpressionImpl {
  string fieldName;

  InputsExpressionImpl() {
    normalizeExpr(this.getExpression()).regexpMatch(inputsCtxRegex()) and
    fieldName = normalizeExpr(this.getExpression()).regexpCapture(inputsCtxRegex(), 1)
  }

  override string getFieldName() { result = fieldName }

  override AstNodeImpl getTarget() {
    sameFile(result, this) and
    (
      exists(ReusableWorkflowImpl w | w.getInput(fieldName) = result)
      or
      exists(CompositeActionImpl a | a.getInput(fieldName) = result)
    )
  }
}

/**
 * Holds for an expression accesing the `env` context.
 * https://docs.github.com/en/actions/learn-github-actions/contexts#context-availability
 * e.g. `${{ env.foo }}`
 */
class EnvExpressionImpl extends SimpleReferenceExpressionImpl {
  string fieldName;

  EnvExpressionImpl() {
    exists(string expr |
      (
        exists(getAJsonReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression()).regexpCapture("(?i)(from|to)json\\((.*)\\).*", 2)
        or
        exists(getASimpleReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression())
      ) and
      expr.regexpMatch(envCtxRegex()) and
      fieldName = expr.regexpCapture(envCtxRegex(), 1)
    )
  }

  override string getFieldName() { result = fieldName }

  override AstNodeImpl getTarget() {
    exists(AstNodeImpl s |
      s.getInScopeEnvVarExpr(fieldName) = result and
      s.getAChildNode*() = this
    )
    or
    // Some Run steps may store taint in the enclosing job so we need to check the enclosing job
    result = this.getEnclosingJob()
  }
}

/**
 * Holds for an expression accesing the `matrix` context.
 * https://docs.github.com/en/actions/learn-github-actions/contexts#context-availability
 * e.g. `${{ matrix.foo }}`
 */
class MatrixExpressionImpl extends SimpleReferenceExpressionImpl {
  string fieldAccess;

  MatrixExpressionImpl() {
    exists(string expr |
      (
        exists(getAJsonReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression()).regexpCapture("(?i)(from|to)json\\((.*)\\).*", 2)
        or
        exists(getASimpleReferenceExpression(this.getExpression(), _)) and
        expr = normalizeExpr(this.getExpression())
      ) and
      expr.regexpMatch(matrixCtxRegex()) and
      fieldAccess = expr.regexpCapture(matrixCtxRegex(), 1)
    )
  }

  override string getFieldName() { result = fieldAccess }

  override AstNodeImpl getTarget() {
    result = this.getEnclosingWorkflow().getStrategy().getMatrixVarExpr(fieldAccess) or
    result = this.getEnclosingJob().getStrategy().getMatrixVarExpr(fieldAccess)
  }

  string getLiteralValues() {
    exists(StrategyImpl s, MatrixAccessPathImpl p, ScalarValueImpl v |
      (s = this.getEnclosingJob().getStrategy() or s = this.getEnclosingWorkflow().getStrategy()) and
      v.getParentNode() = s and
      p.toString() = fieldAccess and
      yamlMappingLikeGet(resolveMatrixAccessPath(s.getMatrix(), p), _) = v.getNode() and
      // Exclude values containing matrix expressions to avoid recursion
      not exists(MatrixExpressionImpl e | e.getParentNode() = v) and
      result = v.getValue()
    )
  }
}

bindingset[accessPath]
string explodeAccessPath(string accessPath) {
  result = accessPath or
  result = accessPath.suffix(accessPath.indexOf(".") + 1) or
  result = accessPath.prefix(accessPath.indexOf("."))
}

private newtype TAccessPath =
  TMatrixAccessPathNode(string accessPath) {
    exists(MatrixExpressionImpl e | accessPath = explodeAccessPath(e.getFieldName()))
  }

class MatrixAccessPathImpl extends TMatrixAccessPathNode {
  string accessPath;

  MatrixAccessPathImpl() { this = TMatrixAccessPathNode(accessPath) }

  string toString() { result = accessPath }
}

private YamlMappingLikeNode resolveMatrixAccessPath(
  // TODO: support `include` and `exclude` keys
  // https://docs.github.com/en/actions/using-jobs/using-a-matrix-for-your-jobs#expanding-or-adding-matrix-configurations
  YamlMappingLikeNode root, MatrixAccessPathImpl accessPath
) {
  // access path contains no dots. eg: "os"
  result = yamlMappingLikeGet(root, accessPath.toString())
  or
  // access path contains dots. eg: "plaform.os"
  exists(MatrixAccessPathImpl first, MatrixAccessPathImpl rest, YamlMappingLikeNode newRoot |
    first.toString() = accessPath.toString().splitAt(".", 0) and
    rest.toString() = accessPath.toString().suffix(first.toString().length() + 1) and
    newRoot = yamlMappingLikeGet(root, first.toString()) and
    if newRoot instanceof YamlSequence
    then
      result =
        resolveMatrixAccessPath(resolveYamlNode(newRoot.(YamlSequence).getElementNode(_)), rest)
    else result = resolveMatrixAccessPath(newRoot, rest)
  )
}

class Comment = YamlComment;
