/**
 * Provides classes for modeling the typed tool handlers of the MCP server SDKs
 * `github.com/modelcontextprotocol/go-sdk` and `github.com/mark3labs/mcp-go`.
 *
 * The other sources of these packages are modeled with data extensions.
 */
overlay[local?]
module;

import go

/** Gets the package path of the official SDK. */
private string goSdkPkg() { result = package("github.com/modelcontextprotocol/go-sdk", "mcp") }

/** Gets the package path of `mcp-go`. */
private string mcpGoPkg() { result = package("github.com/mark3labs/mcp-go", "mcp") }

/**
 * Holds if argument `arg` of a call to `f` is a tool handler whose third parameter holds the
 * decoded arguments.
 */
private predicate typedToolHandlerArg(Function f, int arg) {
  f.hasQualifiedName(goSdkPkg(), "AddTool") and arg = 2
  or
  f.hasQualifiedName(mcpGoPkg(), ["NewTypedToolHandler", "NewStructuredToolHandler"]) and arg = 0
}

/**
 * Gets a node that may hold a function that is registered as a typed tool handler.
 */
private DataFlow::Node typedToolHandlerNode() {
  exists(Function f, int arg |
    typedToolHandlerArg(f, arg) and
    result = f.getACall().getArgument(arg)
  )
  or
  // the handler is stored in a local variable
  result = typedToolHandlerNode().getAPredecessor()
  or
  // the handler is returned by another function
  exists(DataFlow::CallNode call, int i, DataFlow::ResultNode res |
    call.getResult(i) = typedToolHandlerNode() and
    res.getRoot() = call.getACallee() and
    res.getIndex() = i and
    result = res
  )
}

/** A function that is registered as a typed tool handler. */
private class TypedToolHandler extends FuncDef {
  TypedToolHandler() {
    typedToolHandlerNode() = this.(FuncDecl).getFunction().getARead() or
    typedToolHandlerNode() = DataFlow::exprNode(this.(FuncLit))
  }
}

/**
 * The decoded arguments of a tool call, which are chosen by the MCP client.
 */
private class TypedToolArguments extends SourceNode {
  TypedToolArguments() { this.asParameter() = any(TypedToolHandler h).getParameter(2) }

  override string getThreatModel() { result = "ai" }
}
