private import unified
private import AllDataFlow
private import codeql.unified.internal.LocalNameBinding
private import codeql.unified.internal.ExprPositions

predicate step(BuilderNode node1, Step step, BuilderNode node2) {
  any(DataFlowPlugin p).step(node1, step, node2)
  or
  exists(Expr expr1, Expr expr2, boolean mustFlow |
    any(DataFlowPlugin p).exprStep(expr1, expr2, mustFlow)
  |
    node1.isResultValue(expr1) and
    (if mustFlow = true then step.valueMustFlow() else step.value()) and
    node2.isResultValue(expr2)
    or
    node1.isPostUpdate(expr2) and
    step.value() and
    node2.isPostUpdate(expr1)
  )
  or
  exists(Callable callable |
    node1.asParameterEx().isImplicitReceiverParameter(callable) and
    step.value() and
    node2.isLocalVariableWrite(callable, getImplicitReceiverVariable(callable))
  )
  or
  exists(FunctionExpr fe, LocalVariable var, int pos |
    var.isImplicitFunctionExprParameter(fe, pos) and
    node1.asParameterEx().isImplicitFunctionExprParameter(fe, pos) and
    step.value() and
    node2.isLocalVariableWrite(fe, var)
  )
  or
  exists(DataFlowCall call, Expr receiverExpr |
    receiverExpr = call.getCallExpr().getCallee().(MemberAccessExpr).getBase()
  |
    node1.isResultValue(receiverExpr) and
    step.value() and
    node2.isReceiverArgumentEx(call)
    or
    node1.isReceiverPostUpdateEx(call) and
    step.value() and
    node2.isPostUpdate(receiverExpr)
  )
  or
  exists(CallExpr call |
    node1.isResultValue(call.getCallee()) and
    step.value() and
    node2.isCalleeArgument(call)
    or
    node1.isCalleePostUpdate(call) and
    step.value() and
    node2.isPostUpdate(call.getCallee())
  )
  or
  exists(DataFlowCall call, UnqualifiedMemberAccess callee |
    callee = call.getCallExpr().getCallee()
  |
    node1.isLocalVariableRead(callee, callee.getImplicitQualifierVariable()) and
    step.value() and
    node2.isReceiverArgumentEx(call)
    or
    node1.isReceiverPostUpdateEx(call) and
    step.value() and
    node2.isLocalVariablePostUpdate(callee, callee.getImplicitQualifierVariable())
  )
  or
  exists(VariableDeclaration decl |
    node1.isResultValue(decl.getValue()) and
    step.value() and
    node2.isIncomingValue(decl.getPattern())
  )
  or
  exists(AssignExpr assign |
    node1.isResultValue(assign.getValue()) and
    step.value() and
    node2.isIncomingValue(assign.getTarget())
  )
  or
  // For compound assignments, the result of the expression represents the result of the operator.
  // Make it flow to the target of the assignment.
  exists(CompoundAssignExpr assign |
    node1.isResultValue(assign) and
    step.value() and
    node2.isIncomingValue(assign.getTarget())
  )
  or
  exists(LocalVariableAccess access |
    node1.isLocalVariableRead(access, access.getLocalVariable()) and
    step.value() and
    node2.isResultValue(access)
    or
    node1.isIncomingValue(access) and
    step.value() and
    node2.isLocalVariableWrite(access, access.getLocalVariable())
    or
    node1.isPostUpdate(access) and
    step.value() and
    node2.isLocalVariablePostUpdate(access, access.getLocalVariable())
  )
  or
  exists(UnqualifiedMemberAccess access | access.isInstanceAccess() |
    node1.isLocalVariableRead(access, access.getImplicitQualifierVariable()) and
    step.read(ContentSet::member(access)) and
    node2.isResultValue(access)
    or
    (node1.isIncomingValue(access) or node1.isPostUpdate(access)) and
    step.store(ContentSet::member(access)) and
    node2.isLocalVariablePostUpdate(access, access.getImplicitQualifierVariable())
    or
    // Pass the receiver along to the getter/setter invoked by this expression
    exists(DataFlowCall call | access = [call.asGetterCall(), call.asSetterCall()] |
      node1.isLocalVariableRead(access, access.getImplicitQualifierVariable()) and
      step.value() and
      node2.isReceiverArgumentEx(call)
      or
      node1.isReceiverPostUpdateEx(call) and
      step.value() and
      node2.isLocalVariablePostUpdate(access, access.getImplicitQualifierVariable())
    )
  )
  or
  exists(StringInterpolationExpr expr |
    node1.isResultValue(expr.getAnElement()) and
    step.taint() and
    node2.isResultValue(expr)
  )
  or
  exists(TupleExpr expr, int i |
    node1.isResultValue(expr.getElement(i).getValue()) and
    step.storeName(i.toString()) and
    node2.isResultValue(expr)
    or
    node1.isIncomingValue(expr) and
    step.readName(i.toString()) and
    node2.isIncomingValue(expr.getElement(i).getValue())
  )
  or
  exists(MemberAccessExpr expr |
    node1.isResultValue(expr.getBase()) and
    step.read(ContentSet::member(expr)) and
    node2.isResultValue(expr)
    or
    (node1.isIncomingValue(expr) or node1.isPostUpdate(expr)) and
    step.store(ContentSet::member(expr)) and
    node2.isPostUpdate(expr.getBase())
    or
    // Pass the receiver along to the getter/setter invoked by this expression
    exists(DataFlowCall call | expr = [call.asGetterCall(), call.asSetterCall()] |
      node1.isResultValue(expr.getBase()) and
      step.value() and
      node2.isReceiverArgumentEx(call)
      or
      node1.isReceiverPostUpdateEx(call) and
      step.value() and
      node2.isPostUpdate(expr.getBase())
    )
  )
  or
  // Calls and constructor-patterns targeting an enum-case constructor.
  exists(CallExpr call, Argument arg, string field |
    field = getEnumCaseParameterFieldFromArgument(call, arg)
  |
    node1.isResultValue(arg.getValue()) and
    step.storeName(field) and
    node2.isResultValue(call)
    or
    node1.isIncomingValue(call) and
    step.readName(field) and
    node2.isIncomingValue(arg.getValue())
  )
  or
  // For local getters/setters, pass the callable into the callee argument.
  // Capture SSA depends on this.
  exists(ComputedLocalVariable local, AccessorDeclaration accessor, DataFlowCall call |
    accessor = local.getAnAccessor() and
    node1.isCallable(accessor) and
    step.callGraph() and
    (
      call.asGetterCall() = local.getAnAccess() and accessor instanceof GetterDeclaration
      or
      call.asSetterCall() = local.getAnAccess() and accessor instanceof SetterDeclaration
    ) and
    node2.isImplicitArgument(call, any(ArgumentPosition pos | pos.isCallee()), false)
  )
  or
  exists(SwitchExpr expr |
    node1.isResultValue(expr.getValue()) and
    step.value() and
    node2.isIncomingValue(expr.getACase().getPattern())
  )
  or
  exists(PatternGuardExpr expr |
    node1.isResultValue(expr.getValue()) and
    step.value() and
    node2.isIncomingValue(expr.getPattern())
  )
  or
  exists(ExprPattern expr |
    node1.isIncomingValue(expr) and
    step.value() and
    node2.isIncomingValue(expr.getExpr())
  )
  or
  exists(ArrayLiteral expr |
    node1.isResultValue(expr.getAnElement()) and
    step.store(ContentSet::arrayElement()) and
    node2.isResultValue(expr)
  )
  or
  exists(ForEachStmt stmt |
    node1.isResultValue(stmt.getIterable()) and
    step.readArrayElement() and
    node2.isIncomingValue(stmt.getPattern())
  )
  or
  exists(FunctionExpr expr |
    node1.isCallable(expr) and
    step.value() and
    node2.isResultValue(expr)
  )
  or
  exists(FunctionDeclaration fun |
    node1.isCallable(fun) and
    step.value() and
    node2.isIncomingValue(fun.getNameNode())
  )
  or
  exists(Callable callable, Expr expr |
    isReturnedExpr(callable, expr) and
    node1.isResultValue(expr) and
    step.value() and
    node2.isReturnNode(callable)
  )
  or
  exists(IfExpr expr |
    node1.isResultValue(expr.getABranch()) and
    step.value() and
    node2.isResultValue(expr)
  )
  or
  exists(Parameter p |
    p = node1.asParameterEx().asParameter() and
    node2.isIncomingValue(p.getPattern()) and
    if exists(p.getDefault()) then step.value() else step.valueMustFlow()
  )
}

/** Holds if `node` should be included in the debug view. */
private signature predicate relevantNodeSig(AstNode node);

module DebugGraph<relevantNodeSig/1 relevantNode> {
  private Node adjacent1(Node n) {
    step(n, _, result)
    or
    localSsaStep(n, result, _)
    or
    captureSsaLocalFlowStep(n, result)
    or
    captureSsaReadStep(n, _, result)
    or
    captureSsaStoreStep(n, _, result)
    or
    result = n.getPostUpdateNode()
  }

  private Node adjacent(Node n) {
    result = adjacent1(n)
    or
    n = adjacent1(result)
  }

  private predicate relevantDataFlowNode(Node node) {
    relevantNode(node.getWrappedAstNode())
    or
    not exists(node.getWrappedAstNode()) and
    relevantDataFlowNode(adjacent(node))
  }

  private string getANodeAnnotation(Node n) {
    result =
      " [capture-clear: " +
        strictconcat(ContentSet c | captureSsaClearsContent(n, c) | c.toString(), ",") + "]"
  }

  query predicate nodes(Node node, string key, string value) {
    relevantDataFlowNode(node) and
    key = "semmle.label" and
    value = node.toString() + concat(getANodeAnnotation(node))
  }

  private predicate isBypassedStoreReadStep(Step s) {
    exists(ContentSet contents |
      s.read(contents)
      or
      s.store(contents)
    |
      bypassContentSet(contents)
    )
  }

  query predicate edges(Node node1, Node node2, string key, string value) {
    key = "semmle.label" and
    relevantDataFlowNode(node1) and
    relevantDataFlowNode(node2) and
    (
      exists(Step step |
        step(node1, step, node2) and
        if isBypassedStoreReadStep(step)
        then value = "value [bypassed " + step.toString() + "]"
        else value = step.toString()
      )
      or
      exists(boolean isUseStep |
        localSsaStep(node1, node2, isUseStep) and
        if isUseStep = true then value = "use-use" else value = "def-use"
      )
      or
      node2 = node1.getPostUpdateNode() and
      value = "post-update"
      or
      captureSsaLocalFlowStep(node1, node2) and
      value = "value"
      or
      exists(ContentSet contents |
        captureSsaReadStep(node1, contents, node2) and
        value = "read[" + contents.toString() + "]"
        or
        captureSsaStoreStep(node1, contents, node2) and
        value = "store[" + contents.toString() + "]"
      )
    )
  }
}
