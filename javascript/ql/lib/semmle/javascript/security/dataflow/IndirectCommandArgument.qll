/**
 * Provides predicates for reasoning about indirect command arguments.
 */

import javascript

/**
 * Holds if `shell arg <cmd>` runs `<cmd>` as a shell command.
 *
 * That is, either `shell` is a Unix shell (`sh` or similar) and
 * `arg` is `"-c"`, or `shell` is `cmd.exe` and `arg` is `"/c"`.
 */
private predicate shellCmd(Expr shell, string arg) {
  exists(string s | s = shell.getStringValue() |
    s = ["sh", "bash", "/bin/sh", "/bin/bash"] and
    arg = "-c"
  )
  or
  exists(string s | s = shell.getStringValue().toLowerCase() |
    s = ["cmd", "cmd.exe"] and
    arg = ["/c", "/C"]
  )
}

/**
 * Gets a data-flow node whose value ends up being interpreted as the command argument in `sys`
 * after a flow summarized by `t`.
 */
private DataFlow::Node commandArgument(SystemCommandExecution sys, DataFlow::TypeBackTracker t) {
  t.start() and
  result = sys.getACommandArgument()
  or
  exists(DataFlow::TypeBackTracker t2 | t2 = t.smallstep(result, commandArgument(sys, t2)))
}

/**
 * Gets a data-flow node whose value ends up being interpreted as the command argument in `sys`.
 */
private DataFlow::Node commandArgument(SystemCommandExecution sys) {
  result = commandArgument(sys, DataFlow::TypeBackTracker::end())
}

/**
 * Gets a data-flow node whose value ends up being interpreted as the argument list in `sys`
 * after a flow summarized by `t`.
 */
private DataFlow::SourceNode argumentList(SystemCommandExecution sys, DataFlow::TypeBackTracker t) {
  t.start() and
  result = sys.getArgumentList().getALocalSource()
  or
  exists(DataFlow::TypeBackTracker t2, DataFlow::SourceNode pred | pred = argumentList(sys, t2) |
    result = pred.backtrack(t2, t)
    or
    t = t2.continue() and
    TaintTracking::arrayStep(any(DataFlow::Node n | result.flowsTo(n)), pred)
  )
}

/**
 * Gets a data-flow node whose value ends up being interpreted as the argument list in `sys`.
 */
private DataFlow::SourceNode argumentList(SystemCommandExecution sys) {
  result = argumentList(sys, DataFlow::TypeBackTracker::end())
}

/** Gets an argument list without following array transformations that can change positions. */
private DataFlow::SourceNode positionalArgumentList(
  SystemCommandExecution sys, DataFlow::TypeBackTracker t
) {
  t.start() and
  result = sys.getArgumentList().getALocalSource()
  or
  exists(DataFlow::TypeBackTracker t2 | result = positionalArgumentList(sys, t2).backtrack(t2, t))
}

/**
 * Gets a data-flow node whose value ends up being interpreted as an element of the argument list
 * `args` after a flow summarised by `t`.
 */
private DataFlow::Node argumentListElement(DataFlow::SourceNode args, DataFlow::TypeBackTracker t) {
  t.start() and
  args = argumentList(_) and
  result = args.getAPropertyWrite().getRhs()
  or
  exists(DataFlow::TypeBackTracker t2 | t2 = t.smallstep(result, argumentListElement(args, t2)))
}

/**
 * Gets a data-flow node whose value ends up being interpreted as an element of the argument list
 * `args`.
 */
private DataFlow::Node argumentListElement(DataFlow::SourceNode args) {
  result = argumentListElement(args, DataFlow::TypeBackTracker::end())
}

/** Holds if the first `n` elements are recognized `env` options. */
private predicate envOptions(DataFlow::ArrayCreationNode args, int n) {
  n = 0 and args.getSize() >= 0
  or
  envOptions(args, n - 1) and
  args.getElement(n - 1).getALocalSource().getStringValue() = ["-i", "--ignore-environment"]
  or
  envOptions(args, n - 1) and
  args.getElement(n - 1).getALocalSource().getStringValue().regexpMatch("--unset=.+")
  or
  envOptions(args, n - 2) and
  args.getElement(n - 2).getALocalSource().getStringValue() = ["-u", "--unset"] and
  exists(args.getElement(n - 1)) and
  not args.getElement(n - 1).asExpr() instanceof SpreadElement
}

/** Holds if `element` is an environment assignment, possibly with a dynamic value. */
private predicate isEnvAssignment(DataFlow::Node element) {
  exists(DataFlow::Node value | value = [element, element.getALocalSource()] |
    value.getStringValue().regexpMatch("[A-Za-z_][A-Za-z0-9_]*=.*")
    or
    StringConcatenation::getFirstOperand(value)
        .getStringValue()
        .regexpMatch("[A-Za-z_][A-Za-z0-9_]*=")
  )
}

/** Holds if the first `n` elements are recognized `env` options, delimiter, and assignments. */
private predicate envPrefix(DataFlow::ArrayCreationNode args, int n) {
  envOptions(args, n)
  or
  envOptions(args, n - 1) and
  args.getElement(n - 1).getALocalSource().getStringValue() = ["--", "-"]
  or
  envPrefix(args, n - 1) and
  isEnvAssignment(args.getElement(n - 1))
}

/** Holds if the first `n` elements are recognized `nice` options. */
private predicate nicePrefix(DataFlow::ArrayCreationNode args, int n) {
  n = 0 and args.getSize() >= 0
  or
  nicePrefix(args, n - 1) and
  args.getElement(n - 1)
      .getALocalSource()
      .getStringValue()
      .regexpMatch("(-[0-9]+|-n[+-]?[0-9]+|--adjustment=[+-]?[0-9]+)")
  or
  nicePrefix(args, n - 2) and
  args.getElement(n - 2).getALocalSource().getStringValue() = ["-n", "--adjustment"] and
  exists(args.getElement(n - 1)) and
  not args.getElement(n - 1).asExpr() instanceof SpreadElement
}

/** Holds if the first `n` elements after a shell are supported shell options. */
private predicate shellOptions(DataFlow::ArrayCreationNode args, int shellIndex, int n) {
  n = 0 and
  exists(args.getElement(shellIndex))
  or
  shellOptions(args, shellIndex, n - 1) and
  args.getElement(shellIndex + n).getALocalSource().getStringValue() =
    ["-a", "-b", "-C", "-e", "-f", "-h", "-k", "-l", "-m", "-n", "-p", "-t", "-u", "-v", "-x"]
}

/** Holds if a launcher runs the shell at index `i` in its argument array. */
private predicate launcherShell(DataFlow::Node launcher, DataFlow::ArrayCreationNode args, int i) {
  launcher.getStringValue() = ["env", "/usr/bin/env", "/bin/env"] and envPrefix(args, i)
  or
  launcher.getStringValue() = ["nice", "/usr/bin/nice", "/bin/nice"] and
  (
    nicePrefix(args, i)
    or
    nicePrefix(args, i - 1) and
    args.getElement(i - 1).getALocalSource().getStringValue() = "--"
  )
}

/** Holds if `node` may change the positional elements of `args`. */
private predicate modifiesArray(DataFlow::SourceNode args, ControlFlowNode node) {
  exists(DataFlow::PropWrite write |
    write = args.getAPropertyWrite() and
    node = write.getWriteNode() and
    (
      not exists(write.getPropertyName())
      or
      write.getPropertyName().regexpMatch("([0-9]+|length)")
    )
  )
  or
  exists(DeleteExpr del, DataFlow::PropRef ref |
    del.getOperand().flow() = ref and
    args.flowsTo(ref.getBase()) and
    node = del and
    (
      not exists(ref.getPropertyName())
      or
      ref.getPropertyName().regexpMatch("[0-9]+")
    )
  )
  or
  node =
    args.getAMethodCall([
        "copyWithin", "fill", "pop", "push", "reverse", "shift", "sort", "splice", "unshift"
      ]).asExpr()
}

/** Holds if `use` is a command execution or a call to a wrapper around one. */
private predicate argumentListUse(DataFlow::SourceNode args, ControlFlowNode use) {
  exists(SystemCommandExecution sys |
    use = sys.asExpr() and
    args = positionalArgumentList(sys, DataFlow::TypeBackTracker::end()) and
    (
      args instanceof DataFlow::ParameterNode
      or
      exists(int i | launcherShell(commandArgument(sys), args.(DataFlow::ArrayCreationNode), i))
    )
    or
    exists(DataFlow::InvokeNode call |
      call.getACallee() = sys.asExpr().getContainer() and
      args = call.getAnArgument().getALocalSource() and
      use = [sys.asExpr(), call.asExpr()]
    )
  )
}

/** Holds if `args` can reach `use` from `node` without changing positions. */
private predicate positionalArrayReaches(
  DataFlow::SourceNode args, ControlFlowNode node, ControlFlowNode use
) {
  argumentListUse(args, use) and
  args.getFile() = use.getFile() and
  (
    node = use
    or
    not modifiesArray(args, node) and
    positionalArrayReaches(args, node.getASuccessor(), use)
  )
}

/** Holds if `sys` invokes `launcher` with the positional array `args`. */
private predicate launcherCall(
  SystemCommandExecution sys, DataFlow::Node launcher, DataFlow::ArrayCreationNode args
) {
  args = positionalArgumentList(sys, DataFlow::TypeBackTracker::end()) and
  launcher = commandArgument(sys) and
  not exists(VarAccess access |
    access = sys.getACommandArgument().asExpr() and access.getVariable().isParameter()
  ) and
  not sys.getACommandArgument().getALocalSource() instanceof DataFlow::ParameterNode and
  positionalArrayReaches(args, args.asExpr().getASuccessor(), sys.asExpr())
  or
  exists(Function wrapper, DataFlow::InvokeNode call, DataFlow::ParameterNode parameter, int i |
    wrapper = sys.asExpr().getContainer() and
    call.getACallee() = wrapper and
    parameter = sys.getArgumentList().getALocalSource() and
    parameter.getParameter() = wrapper.getParameter(i) and
    args = call.getArgument(i).getALocalSource() and
    positionalArrayReaches(args, args.asExpr().getASuccessor(), call.asExpr()) and
    positionalArrayReaches(args, wrapper.getStart(), sys.asExpr()) and
    positionalArrayReaches(parameter, wrapper.getStart(), sys.asExpr()) and
    (
      launcher = sys.getACommandArgument().getALocalSource()
      or
      exists(int j |
        sys.getACommandArgument().getALocalSource() =
          DataFlow::parameterNode(wrapper.getParameter(j)) and
        launcher = call.getArgument(j).getALocalSource()
      )
    )
  )
}

/**
 * Holds if `source` contributes to the arguments of an indirect command execution `sys`.
 *
 * An indirect command execution is a system execution command that starts with `sh -c`, `cmd.exe /c`, or similar,
 * optionally through an `env` or `nice` launcher.
 *
 * For example, `getCommand()` is `source`, and the call to `childProcess.spawn` is `sys` in the following example:
 *
 * ```
 * let cmd = getCommand();
 * let sh = "sh";
 * let args = ["-c", cmd];
 * childProcess.spawn(sh, args, cb);
 * ```
 * or
 * ```
 * let cmd = getCommand();
 * childProcess.spawn("cmd.exe", ["/c"].concat(cmd), cb);
 * ```
 */
predicate isIndirectCommandArgument(DataFlow::Node source, SystemCommandExecution sys) {
  exists(DataFlow::ArrayCreationNode args, DataFlow::Node shell, string dashC |
    shellCmd(shell.asExpr(), dashC) and
    shell = commandArgument(sys) and
    args = argumentList(sys) and
    argumentListElement(args).mayHaveStringValue(dashC) and
    exists(DataFlow::SourceNode argsSource | argsSource = argumentList(sys) |
      if exists(argsSource.getAPropertyWrite())
      then source = argsSource.getAPropertyWrite().getRhs()
      else source = argsSource
    )
  )
  or
  exists(DataFlow::ArrayCreationNode args, DataFlow::Node launcher, int i, string dashC |
    launcherCall(sys, launcher, args) and
    launcherShell(launcher, args, i) and
    shellCmd(args.getElement(i).getALocalSource().asExpr(), dashC) and
    exists(int optionCount, int cIndex |
      shellOptions(args, i, optionCount) and
      cIndex = i + optionCount + 1 and
      args.getElement(cIndex).getALocalSource().getStringValue() = dashC and
      source = args.getElement(cIndex + 1)
    ) and
    not source.asExpr() instanceof SpreadElement
  )
}
