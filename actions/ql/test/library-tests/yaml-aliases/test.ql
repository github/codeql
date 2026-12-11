import codeql.actions.Ast
import codeql.actions.Cfg as Cfg
import codeql.actions.security.ControlChecks

/** Must be empty: every AST node has at most one direct parent. */
query predicate multipleParents(AstNode n, int parents) {
  parents = count(n.getParentNode()) and
  parents > 1
}

/** Must be empty: no cycles in the CFG. */
query predicate cfgCycles(Cfg::Node n) { n.getASuccessor+() = n }

/** Must be empty: every AST node (including expressions in nested-sequence block scalars) has a location. */
query predicate missingLocations(AstNode n) { not exists(n.getLocation()) }

/** Must be empty: unused helper/anchor keys, forward references, `strategy.matrix.include[].steps`, and `if:` keys inside `strategy.matrix` must not produce steps or unexpected expressions. */
query predicate unexpectedNodes(AstNode n) {
  n.(Run).getScript().getValue().matches(["%not a real step%", "%forward-ref-should-not-resolve%"])
  or
  exists(Expression e |
    e = n and
    (
      e.getParentNode().getParentNode() instanceof Workflow and
      e.getRawExpression().matches("%pull_request.title%")
      or
      e.getExpression().matches("secrets.UNUSED_%")
      or
      e.getParentNode().getParentNode() instanceof Strategy and
      not e.getRawExpression().matches("%${{%")
    )
  )
}

query predicate jobSteps(string file, string jobId, int idx, Step s, string summary) {
  exists(LocalJob j |
    file = j.getLocation().getFile().getBaseName() and
    jobId = j.getId() and
    s = j.getStep(idx) and
    (
      summary = "run:" + s.(Run).getScript().getValue().trim()
      or
      summary = "uses:" + s.(UsesStep).getCallee()
    )
  )
}

query predicate stepTransitions(string file, Step s, Step next) {
  file = s.getLocation().getFile().getBaseName() and
  next = s.getNextStep()
}

query predicate jobEnvResolution(string jobId, Expression refExpr, Expression targetExpr) {
  exists(LocalJob j, EnvExpression e |
    j.getLocation().getFile().getBaseName() = "step-aliases.yml" and
    jobId = j.getId() and
    e.getEnclosingJob() = j and
    refExpr = e and
    targetExpr = e.getTarget()
  )
}

query predicate jobGuardProtection(string jobId, Run step, string protected) {
  exists(LocalJob j, Event ev |
    j.getLocation().getFile().getBaseName() = "step-aliases.yml" and
    jobId = j.getId() and
    step = j.getAStep() and
    ev = j.getATriggerEvent() and
    if exists(ControlCheck c | c.protects(step, ev, "code-injection"))
    then protected = "protected"
    else protected = "unprotected"
  )
}

query predicate mergePrecedence(string jobId, string runsOn, string ifCond, string envName) {
  exists(LocalJob j |
    j.getLocation().getFile().getBaseName() = "steps-and-jobs-aliases.yml" and
    jobId = j.getId() and
    jobId = "merged-job" and
    runsOn = j.getARunsOnLabel() and
    ifCond = j.getIf().getCondition() and
    envName = j.getEnvironment().getName()
  )
}

query predicate nestedBlockExprLocations(int stepIdx, Expression e) {
  exists(LocalJob j, Run r |
    j.getLocation().getFile().getBaseName() = "edge-cases.yml" and
    r = j.getStep(stepIdx) and
    stepIdx >= 8 and
    e = r.getAnScriptExpr()
  )
}

query predicate reusedAnchorResolution(int stepIdx, string script, string ifCond) {
  exists(LocalJob j, Run r |
    j.getLocation().getFile().getBaseName() = "anchor-reuse.yml" and
    r = j.getStep(stepIdx) and
    script = r.getScript().getValue().trim() and
    (if exists(r.getIf()) then ifCond = r.getIf().getCondition() else ifCond = "<none>")
  )
}

query predicate jobMatrixResolution(
  string jobId, Expression refExpr, Expression targetExpr, string targetJobId, string inStrategyCfg
) {
  exists(LocalJob j, MatrixExpression e |
    j.getLocation().getFile().getBaseName() = "matrix-aliases.yml" and
    jobId = j.getId() and
    e.getEnclosingJob() = j and
    refExpr = e and
    targetExpr = e.getTarget() and
    targetJobId = targetExpr.getEnclosingJob().getId() and
    if
      targetExpr = j.getStrategy().getAMatrixVarExpr() and
      exists(Cfg::Node n | n.getAstNode() = targetExpr)
    then inStrategyCfg = "yes"
    else inStrategyCfg = "no"
  )
}
