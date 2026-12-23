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
	sink(input.Query)                          // $ MISSING: hasTaintFlow="selection of Query"
	sink(req.Extra.Header.Get("X-Repository")) // $ MISSING: hasTaintFlow="call to Get"
	sink(req.Params.Name)                      // the server looks up the handler by this name
	return nil, nil
}

func sdkPrompt(ctx context.Context, req *mcp.GetPromptRequest) (*mcp.GetPromptResult, error) {
	sink(req.Params.Arguments["topic"]) // $ MISSING: hasTaintFlow="index expression"
	return nil, nil
}

func sdkResource(ctx context.Context, req *mcp.ReadResourceRequest) (*mcp.ReadResourceResult, error) {
	sink(req.Params.URI) // $ MISSING: hasTaintFlow="selection of URI"
	return nil, nil
}

func sdkComplete(ctx context.Context, req *mcp.CompleteRequest) (*mcp.CompleteResult, error) {
	sink(req.Params.Argument.Value)            // $ MISSING: hasTaintFlow="selection of Value"
	sink(req.Params.Context.Arguments["repo"]) // $ MISSING: hasTaintFlow="index expression"
	return nil, nil
}

func typedSearch(ctx context.Context, req *mcp.CallToolRequest, input searchInput) (*mcp.CallToolResult, any, error) {
	sink(input.Query) // $ MISSING: hasTaintFlow="selection of Query"
	return nil, nil, nil
}

type searcher struct{}

func (s *searcher) search(ctx context.Context, req *mcp.CallToolRequest, input searchInput) (*mcp.CallToolResult, any, error) {
	sink(input.Query) // $ MISSING: hasTaintFlow="selection of Query"
	return nil, nil, nil
}

func goSdkServer() {
	s := mcp.NewServer(&mcp.Implementation{Name: "test"}, &mcp.ServerOptions{CompletionHandler: sdkComplete})
	s.AddTool(&mcp.Tool{Name: "raw"}, rawTool)
	s.AddPrompt(&mcp.Prompt{Name: "prompt"}, sdkPrompt)
	s.AddResource(&mcp.Resource{URI: "repo://"}, sdkResource)
	mcp.AddTool(s, &mcp.Tool{Name: "typed"}, typedSearch)
	mcp.AddTool(s, &mcp.Tool{Name: "method"}, (&searcher{}).search)
	mcp.AddTool(s, &mcp.Tool{Name: "literal"}, func(ctx context.Context, req *mcp.CallToolRequest, input searchInput) (*mcp.CallToolResult, any, error) {
		sink(input.Query) // $ MISSING: hasTaintFlow="selection of Query"
		return nil, nil, nil
	})
	mcp.AddTool(s, &mcp.Tool{Name: "map"}, func(ctx context.Context, req *mcp.CallToolRequest, input map[string]any) (*mcp.CallToolResult, any, error) {
		sink(input["query"].(string)) // $ MISSING: hasTaintFlow="type assertion"
		return nil, nil, nil
	})
}
