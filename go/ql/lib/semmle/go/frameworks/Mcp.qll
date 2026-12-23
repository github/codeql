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

/** A function that is registered as a typed tool handler. */
private class TypedToolHandler extends FuncDef {
  TypedToolHandler() {
    exists(Function f, int arg, DataFlow::Node handler |
      typedToolHandlerArg(f, arg) and
      handler = f.getACall().getArgument(arg)
    |
      handler = this.(FuncDecl).getFunction().getARead() or
      handler = DataFlow::exprNode(this.(FuncLit))
    )
  }
}

/**
 * The decoded arguments of a tool call, which are chosen by the MCP client.
 */
private class TypedToolArguments extends SourceNode {
  TypedToolArguments() { this.asParameter() = any(TypedToolHandler h).getParameter(2) }

  override string getThreatModel() { result = "ai" }
}
