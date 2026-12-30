// This is a simple stub for github.com/modelcontextprotocol/go-sdk/mcp, strictly for use in testing.

// See the LICENSE file for information about the licensing of the original library.

// Package mcp is a stub of github.com/modelcontextprotocol/go-sdk/mcp.
package mcp

import (
	context "context"
	json "encoding/json"
	http "net/http"
)

type Params interface {
	isParams()
}

type ServerRequest[P Params] struct {
	Params P
	Extra  *RequestExtra
}

type RequestExtra struct {
	Header http.Header
}

type (
	CallToolRequest     = ServerRequest[*CallToolParamsRaw]
	CompleteRequest     = ServerRequest[*CompleteParams]
	GetPromptRequest    = ServerRequest[*GetPromptParams]
	ReadResourceRequest = ServerRequest[*ReadResourceParams]
)

type CallToolParamsRaw struct {
	Name      string
	Arguments json.RawMessage
}

func (x *CallToolParamsRaw) isParams() {}

type CompleteParams struct {
	Argument CompleteParamsArgument
	Context  *CompleteContext
	Ref      *CompleteReference
}

func (x *CompleteParams) isParams() {}

type CompleteParamsArgument struct {
	Name  string
	Value string
}

type CompleteReference struct {
	Type string
	Name string
	URI  string
}

type CompleteContext struct {
	Arguments map[string]string
}

type GetPromptParams struct {
	Arguments map[string]string
	Name      string
}

func (x *GetPromptParams) isParams() {}

type ReadResourceParams struct {
	URI string
}

func (x *ReadResourceParams) isParams() {}

type Tool struct {
	Name string
}

type Prompt struct {
	Name string
}

type Resource struct {
	URI string
}

type ResourceTemplate struct {
	URITemplate string
}

type CallToolResult struct{}

type CompleteResult struct{}

type GetPromptResult struct{}

type ReadResourceResult struct{}

type ToolHandler func(context.Context, *CallToolRequest) (*CallToolResult, error)

type ToolHandlerFor[In, Out any] func(_ context.Context, request *CallToolRequest, input In) (result *CallToolResult, output Out, _ error)

type PromptHandler func(context.Context, *GetPromptRequest) (*GetPromptResult, error)

type ResourceHandler func(context.Context, *ReadResourceRequest) (*ReadResourceResult, error)

type Implementation struct {
	Name string
}

type ServerOptions struct {
	CompletionHandler func(context.Context, *CompleteRequest) (*CompleteResult, error)
}

type Server struct{}

func NewServer(impl *Implementation, options *ServerOptions) *Server { return nil }

func AddTool[In, Out any](s *Server, t *Tool, h ToolHandlerFor[In, Out]) {}

func (s *Server) AddTool(t *Tool, h ToolHandler) {}

func (s *Server) AddPrompt(p *Prompt, h PromptHandler) {}

func (s *Server) AddResource(r *Resource, h ResourceHandler) {}

func (s *Server) AddResourceTemplate(t *ResourceTemplate, h ResourceHandler) {}
