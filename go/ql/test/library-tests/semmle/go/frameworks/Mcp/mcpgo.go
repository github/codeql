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
	sink(request.GetString("path", "")) // $ MISSING: hasTaintFlow="call to GetString"
	required, err := request.RequireString("path")
	if err != nil {
		return nil, err
	}
	sink(required)                                 // $ MISSING: hasTaintFlow="required"
	sink(request.GetStringSlice("paths", nil)[0])  // $ MISSING: hasTaintFlow="index expression"
	paths, _ := request.RequireStringSlice("path") // the error is not relevant here
	sink(paths[0])                                 // $ MISSING: hasTaintFlow="index expression"
	sink(request.GetArguments()["path"].(string))  // $ MISSING: hasTaintFlow="type assertion"
	sink(request.GetRawArguments())                // $ MISSING: hasTaintFlow="call to GetRawArguments"
	sink(request.Params.Arguments)                 // $ MISSING: hasTaintFlow="selection of Arguments"
	sink(request.Params.RawArguments)              // $ MISSING: hasTaintFlow="selection of RawArguments"

	sink(request.GetInt("n", 0)) // $ MISSING: hasTaintFlow="call to GetInt"
	n, _ := request.RequireInt("n")
	sink(n)                                  // $ MISSING: hasTaintFlow="n"
	sink(request.GetIntSlice("n", nil)[0])   // $ MISSING: hasTaintFlow="index expression"
	ns, _ := request.RequireIntSlice("n")    // the error is not relevant here
	sink(ns[0])                              // $ MISSING: hasTaintFlow="index expression"
	sink(request.GetFloat("n", 0))           // $ MISSING: hasTaintFlow="call to GetFloat"
	f, _ := request.RequireFloat("n")        // the error is not relevant here
	sink(f)                                  // $ MISSING: hasTaintFlow="f"
	sink(request.GetFloatSlice("f", nil)[0]) // $ MISSING: hasTaintFlow="index expression"
	fs, _ := request.RequireFloatSlice("f")  // the error is not relevant here
	sink(fs[0])                              // $ MISSING: hasTaintFlow="index expression"

	sink(mcp.ParseString(request, "path", ""))                // $ MISSING: hasTaintFlow="call to ParseString"
	sink(mcp.ParseArgument(request, "path", ""))              // $ MISSING: hasTaintFlow="call to ParseArgument"
	sink(mcp.ParseStringMap(request, "m", nil)["k"].(string)) // $ MISSING: hasTaintFlow="type assertion"
	sink(mcp.ParseInt(request, "n", 0))                       // $ MISSING: hasTaintFlow="call to ParseInt"

	var bound cloneArgs
	if err := request.BindArguments(&bound); err != nil {
		return nil, err
	}
	sink(bound.Path) // $ MISSING: hasTaintFlow="selection of Path"

	sink(request.Header.Get("X-Repository")) // $ MISSING: hasTaintFlow="call to Get"

	sink(request.Params.Name) // the server looks up the handler by this name
	return nil, nil
}

func prompt(ctx context.Context, request mcp.GetPromptRequest) (*mcp.GetPromptResult, error) {
	sink(request.Params.Arguments["topic"])  // $ MISSING: hasTaintFlow="index expression"
	sink(request.Header.Get("X-Repository")) // $ MISSING: hasTaintFlow="call to Get"
	return nil, nil
}

func resource(ctx context.Context, request mcp.ReadResourceRequest) ([]mcp.ResourceContents, error) {
	sink(request.Params.URI)                      // $ MISSING: hasTaintFlow="selection of URI"
	sink(request.Params.Arguments["id"].(string)) // $ MISSING: hasTaintFlow="type assertion"
	sink(request.Header.Get("X-Repository"))      // $ MISSING: hasTaintFlow="call to Get"
	return nil, nil
}

func complete(argument mcp.CompleteArgument, previous mcp.CompleteContext) {
	sink(argument.Value)             // $ MISSING: hasTaintFlow="selection of Value"
	sink(previous.Arguments["repo"]) // $ MISSING: hasTaintFlow="index expression"
}

func typedClone(ctx context.Context, request mcp.CallToolRequest, args cloneArgs) (*mcp.CallToolResult, error) {
	sink(args.URL) // $ MISSING: hasTaintFlow="selection of URL"
	return nil, nil
}

// Has the signature of a typed handler but is never registered as one.
func notRegistered(ctx context.Context, request mcp.CallToolRequest, args cloneArgs) (*mcp.CallToolResult, error) {
	sink(args.URL)
	return nil, nil
}

func mcpGoServer() {
	s := server.NewMCPServer("test", "1.0.0")
	s.AddTool(mcp.Tool{Name: "read"}, readFile)
	s.AddPrompt(mcp.Prompt{Name: "prompt"}, prompt)
	s.AddResource(mcp.Resource{URI: "repo://"}, resource)
	s.AddTool(mcp.Tool{Name: "clone"}, mcp.NewTypedToolHandler(typedClone))
	s.AddTool(mcp.Tool{Name: "clone2"}, mcp.NewTypedToolHandler(func(ctx context.Context, request mcp.CallToolRequest, args cloneArgs) (*mcp.CallToolResult, error) {
		sink(args.Path) // $ MISSING: hasTaintFlow="selection of Path"
		return nil, nil
	}))
	s.AddTool(mcp.Tool{Name: "clone3"}, mcp.NewStructuredToolHandler(func(ctx context.Context, request mcp.CallToolRequest, args cloneArgs) (string, error) {
		sink(args.Path) // $ MISSING: hasTaintFlow="selection of Path"
		return "", nil
	}))
}
