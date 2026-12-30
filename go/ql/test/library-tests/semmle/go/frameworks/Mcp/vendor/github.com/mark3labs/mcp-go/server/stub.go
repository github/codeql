// This is a simple stub for github.com/mark3labs/mcp-go/server, strictly for use in testing.

// See the LICENSE file for information about the licensing of the original library.

// Package server is a stub of github.com/mark3labs/mcp-go/server.
package server

import (
	context "context"

	mcp "github.com/mark3labs/mcp-go/mcp"
)

type ToolHandlerFunc func(ctx context.Context, request mcp.CallToolRequest) (*mcp.CallToolResult, error)

type PromptHandlerFunc func(ctx context.Context, request mcp.GetPromptRequest) (*mcp.GetPromptResult, error)

type ResourceHandlerFunc func(ctx context.Context, request mcp.ReadResourceRequest) ([]mcp.ResourceContents, error)

type PromptCompletionProvider interface {
	CompletePromptArgument(ctx context.Context, promptName string, argument mcp.CompleteArgument, context mcp.CompleteContext) (*mcp.Completion, error)
}

type ResourceCompletionProvider interface {
	CompleteResourceArgument(ctx context.Context, uri string, argument mcp.CompleteArgument, context mcp.CompleteContext) (*mcp.Completion, error)
}

type ServerOption func(*MCPServer)

func WithPromptCompletionProvider(provider PromptCompletionProvider) ServerOption { return nil }

func WithResourceCompletionProvider(provider ResourceCompletionProvider) ServerOption { return nil }

type MCPServer struct{}

func NewMCPServer(name, version string, opts ...ServerOption) *MCPServer { return nil }

func (s *MCPServer) AddTool(tool mcp.Tool, handler ToolHandlerFunc) {}

func (s *MCPServer) AddPrompt(prompt mcp.Prompt, handler PromptHandlerFunc) {}

func (s *MCPServer) AddResource(resource mcp.Resource, handler ResourceHandlerFunc) {}
