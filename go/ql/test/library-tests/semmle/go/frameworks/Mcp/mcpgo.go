package main

import (
	"context"

	"github.com/mark3labs/mcp-go/mcp"
	"github.com/mark3labs/mcp-go/server"
)

type cloneArgs struct {
	URL  string
	Path string
}

func readFile(ctx context.Context, request mcp.CallToolRequest) (*mcp.CallToolResult, error) {
	sink(request.GetString("path", "")) // $ hasTaintFlow="call to GetString"
	required, err := request.RequireString("path")
	if err != nil {
		return nil, err
	}
	sink(required)                                 // $ hasTaintFlow="required"
	sink(request.GetStringSlice("paths", nil)[0])  // $ hasTaintFlow="index expression"
	paths, _ := request.RequireStringSlice("path") // the error is not relevant here
	sink(paths[0])                                 // $ hasTaintFlow="index expression"
	sink(request.GetArguments()["path"].(string))  // $ hasTaintFlow="type assertion"
	sink(request.GetRawArguments())                // $ hasTaintFlow="call to GetRawArguments"
	sink(request.Params.Arguments)                 // $ hasTaintFlow="selection of Arguments"
	sink(request.Params.RawArguments)              // $ hasTaintFlow="selection of RawArguments"

	sink(request.GetInt("n", 0)) // $ hasTaintFlow="call to GetInt"
	n, _ := request.RequireInt("n")
	sink(n)                                  // $ hasTaintFlow="n"
	sink(request.GetIntSlice("n", nil)[0])   // $ hasTaintFlow="index expression"
	ns, _ := request.RequireIntSlice("n")    // the error is not relevant here
	sink(ns[0])                              // $ hasTaintFlow="index expression"
	sink(request.GetFloat("n", 0))           // $ hasTaintFlow="call to GetFloat"
	f, _ := request.RequireFloat("n")        // the error is not relevant here
	sink(f)                                  // $ hasTaintFlow="f"
	sink(request.GetFloatSlice("f", nil)[0]) // $ hasTaintFlow="index expression"
	fs, _ := request.RequireFloatSlice("f")  // the error is not relevant here
	sink(fs[0])                              // $ hasTaintFlow="index expression"

	sink(mcp.ParseString(request, "path", ""))                // $ hasTaintFlow="call to ParseString"
	sink(mcp.ParseArgument(request, "path", ""))              // $ hasTaintFlow="call to ParseArgument"
	sink(mcp.ParseStringMap(request, "m", nil)["k"].(string)) // $ hasTaintFlow="type assertion"
	sink(mcp.ParseInt(request, "n", 0))                       // $ hasTaintFlow="call to ParseInt"

	var bound cloneArgs
	if err := request.BindArguments(&bound); err != nil {
		return nil, err
	}
	sink(bound.Path) // $ hasTaintFlow="selection of Path"

	sink(request.Header.Get("X-Repository")) // $ hasTaintFlow="call to Get"

	sink(request.Params.Name) // the server looks up the handler by this name
	return nil, nil
}

func prompt(ctx context.Context, request mcp.GetPromptRequest) (*mcp.GetPromptResult, error) {
	sink(request.Params.Arguments["topic"])  // $ hasTaintFlow="index expression"
	sink(request.Header.Get("X-Repository")) // $ hasTaintFlow="call to Get"
	return nil, nil
}

func resource(ctx context.Context, request mcp.ReadResourceRequest) ([]mcp.ResourceContents, error) {
	sink(request.Params.URI)                      // $ hasTaintFlow="selection of URI"
	sink(request.Params.Arguments["id"].(string)) // $ hasTaintFlow="type assertion"
	sink(request.Header.Get("X-Repository"))      // $ hasTaintFlow="call to Get"
	return nil, nil
}

type completer struct{}

func (c *completer) CompletePromptArgument(ctx context.Context, promptName string, argument mcp.CompleteArgument, previous mcp.CompleteContext) (*mcp.Completion, error) {
	sink(promptName)                 // $ MISSING: hasTaintFlow="promptName"
	sink(argument.Name)              // $ MISSING: hasTaintFlow="selection of Name"
	sink(argument.Value)             // $ hasTaintFlow="selection of Value"
	sink(previous.Arguments["repo"]) // $ hasTaintFlow="index expression"
	return nil, nil
}

func (c *completer) CompleteResourceArgument(ctx context.Context, uri string, argument mcp.CompleteArgument, previous mcp.CompleteContext) (*mcp.Completion, error) {
	sink(uri) // $ MISSING: hasTaintFlow="uri"
	return nil, nil
}

func numbers(ctx context.Context, request mcp.CallToolRequest) (*mcp.CallToolResult, error) {
	sink(mcp.ParseFloat32(request, "n", 0)) // $ MISSING: hasTaintFlow="call to ParseFloat32"
	sink(mcp.ParseFloat64(request, "n", 0)) // $ MISSING: hasTaintFlow="call to ParseFloat64"
	sink(mcp.ParseInt8(request, "n", 0))    // $ MISSING: hasTaintFlow="call to ParseInt8"
	sink(mcp.ParseInt16(request, "n", 0))   // $ MISSING: hasTaintFlow="call to ParseInt16"
	sink(mcp.ParseInt32(request, "n", 0))   // $ MISSING: hasTaintFlow="call to ParseInt32"
	sink(mcp.ParseInt64(request, "n", 0))   // $ MISSING: hasTaintFlow="call to ParseInt64"
	sink(mcp.ParseUInt(request, "n", 0))    // $ MISSING: hasTaintFlow="call to ParseUInt"
	sink(mcp.ParseUInt8(request, "n", 0))   // $ MISSING: hasTaintFlow="call to ParseUInt8"
	sink(mcp.ParseUInt16(request, "n", 0))  // $ MISSING: hasTaintFlow="call to ParseUInt16"
	sink(mcp.ParseUInt32(request, "n", 0))  // $ MISSING: hasTaintFlow="call to ParseUInt32"
	sink(mcp.ParseUInt64(request, "n", 0))  // $ MISSING: hasTaintFlow="call to ParseUInt64"
	return nil, nil
}

func typedClone(ctx context.Context, request mcp.CallToolRequest, args cloneArgs) (*mcp.CallToolResult, error) {
	sink(args.URL) // $ hasTaintFlow="selection of URL"
	return nil, nil
}

func clonedLater(ctx context.Context, request mcp.CallToolRequest, args cloneArgs) (*mcp.CallToolResult, error) {
	sink(args.URL) // $ MISSING: hasTaintFlow="selection of URL"
	return nil, nil
}

func makeHandler(prefix string) mcp.TypedToolHandlerFunc[cloneArgs] {
	return func(ctx context.Context, request mcp.CallToolRequest, args cloneArgs) (*mcp.CallToolResult, error) {
		sink(args.URL) // $ MISSING: hasTaintFlow="selection of URL"
		return nil, nil
	}
}

// Has the signature of a typed handler but is never registered as one.
func notRegistered(ctx context.Context, request mcp.CallToolRequest, args cloneArgs) (*mcp.CallToolResult, error) {
	sink(args.URL)
	return nil, nil
}

func mcpGoServer() {
	s := server.NewMCPServer("test", "1.0.0", server.WithPromptCompletionProvider(&completer{}), server.WithResourceCompletionProvider(&completer{}))
	s.AddTool(mcp.Tool{Name: "numbers"}, numbers)
	handler := clonedLater
	s.AddTool(mcp.Tool{Name: "variable"}, mcp.NewTypedToolHandler(handler))
	s.AddTool(mcp.Tool{Name: "factory"}, mcp.NewTypedToolHandler(makeHandler("x")))
	s.AddTool(mcp.Tool{Name: "read"}, readFile)
	s.AddPrompt(mcp.Prompt{Name: "prompt"}, prompt)
	s.AddResource(mcp.Resource{URI: "repo://"}, resource)
	s.AddTool(mcp.Tool{Name: "clone"}, mcp.NewTypedToolHandler(typedClone))
	s.AddTool(mcp.Tool{Name: "clone2"}, mcp.NewTypedToolHandler(func(ctx context.Context, request mcp.CallToolRequest, args cloneArgs) (*mcp.CallToolResult, error) {
		sink(args.Path) // $ hasTaintFlow="selection of Path"
		return nil, nil
	}))
	s.AddTool(mcp.Tool{Name: "clone3"}, mcp.NewStructuredToolHandler(func(ctx context.Context, request mcp.CallToolRequest, args cloneArgs) (string, error) {
		sink(args.Path) // $ hasTaintFlow="selection of Path"
		return "", nil
	}))
}
