package main

import (
	"context"
	"encoding/json"

	"github.com/modelcontextprotocol/go-sdk/mcp"
)

type searchInput struct {
	Query string
}

func rawTool(ctx context.Context, req *mcp.CallToolRequest) (*mcp.CallToolResult, error) {
	var input searchInput
	if err := json.Unmarshal(req.Params.Arguments, &input); err != nil {
		return nil, err
	}
	sink(input.Query)                          // $ hasTaintFlow="selection of Query"
	sink(req.Extra.Header.Get("X-Repository")) // $ hasTaintFlow="call to Get"
	sink(req.Params.Name)                      // the server looks up the handler by this name
	return nil, nil
}

func sdkPrompt(ctx context.Context, req *mcp.GetPromptRequest) (*mcp.GetPromptResult, error) {
	sink(req.Params.Arguments["topic"]) // $ hasTaintFlow="index expression"
	return nil, nil
}

func sdkResource(ctx context.Context, req *mcp.ReadResourceRequest) (*mcp.ReadResourceResult, error) {
	sink(req.Params.URI) // $ hasTaintFlow="selection of URI"
	return nil, nil
}

func sdkComplete(ctx context.Context, req *mcp.CompleteRequest) (*mcp.CompleteResult, error) {
	sink(req.Params.Argument.Name)             // $ MISSING: hasTaintFlow="selection of Name"
	sink(req.Params.Ref.Name)                  // $ MISSING: hasTaintFlow="selection of Name"
	sink(req.Params.Ref.URI)                   // $ MISSING: hasTaintFlow="selection of URI"
	sink(req.Params.Argument.Value)            // $ hasTaintFlow="selection of Value"
	sink(req.Params.Context.Arguments["repo"]) // $ hasTaintFlow="index expression"
	return nil, nil
}

func typedSearch(ctx context.Context, req *mcp.CallToolRequest, input searchInput) (*mcp.CallToolResult, any, error) {
	sink(input.Query) // $ hasTaintFlow="selection of Query"
	return nil, nil, nil
}

func searchedLater(ctx context.Context, req *mcp.CallToolRequest, input searchInput) (*mcp.CallToolResult, any, error) {
	sink(input.Query) // $ MISSING: hasTaintFlow="selection of Query"
	return nil, nil, nil
}

func wrap(next mcp.ToolHandlerFor[searchInput, any]) mcp.ToolHandlerFor[searchInput, any] {
	return func(ctx context.Context, req *mcp.CallToolRequest, input searchInput) (*mcp.CallToolResult, any, error) {
		sink(input.Query) // $ MISSING: hasTaintFlow="selection of Query"
		return next(ctx, req, input)
	}
}

// Has the signature of a typed handler but is never registered as one.
func notATool(ctx context.Context, req *mcp.CallToolRequest, input searchInput) (*mcp.CallToolResult, any, error) {
	sink(input.Query)
	return nil, nil, nil
}

type searcher struct{}

func (s *searcher) search(ctx context.Context, req *mcp.CallToolRequest, input searchInput) (*mcp.CallToolResult, any, error) {
	sink(input.Query) // $ hasTaintFlow="selection of Query"
	return nil, nil, nil
}

func goSdkServer() {
	s := mcp.NewServer(&mcp.Implementation{Name: "test"}, &mcp.ServerOptions{CompletionHandler: sdkComplete})
	s.AddTool(&mcp.Tool{Name: "raw"}, rawTool)
	s.AddPrompt(&mcp.Prompt{Name: "prompt"}, sdkPrompt)
	s.AddResource(&mcp.Resource{URI: "repo://"}, sdkResource)
	mcp.AddTool(s, &mcp.Tool{Name: "typed"}, typedSearch)
	handler := searchedLater
	mcp.AddTool(s, &mcp.Tool{Name: "variable"}, handler)
	mcp.AddTool(s, &mcp.Tool{Name: "wrapped"}, wrap(nil))
	mcp.AddTool(s, &mcp.Tool{Name: "method"}, (&searcher{}).search)
	mcp.AddTool(s, &mcp.Tool{Name: "literal"}, func(ctx context.Context, req *mcp.CallToolRequest, input searchInput) (*mcp.CallToolResult, any, error) {
		sink(input.Query) // $ hasTaintFlow="selection of Query"
		return nil, nil, nil
	})
	mcp.AddTool(s, &mcp.Tool{Name: "map"}, func(ctx context.Context, req *mcp.CallToolRequest, input map[string]any) (*mcp.CallToolResult, any, error) {
		sink(input["query"].(string)) // $ hasTaintFlow="type assertion"
		return nil, nil, nil
	})
}
