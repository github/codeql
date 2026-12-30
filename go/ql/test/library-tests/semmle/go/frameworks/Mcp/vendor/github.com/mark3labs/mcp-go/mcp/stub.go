// This is a simple stub for github.com/mark3labs/mcp-go/mcp, strictly for use in testing.

// See the LICENSE file for information about the licensing of the original library.

// Package mcp is a stub of github.com/mark3labs/mcp-go/mcp.
package mcp

import (
	context "context"
	json "encoding/json"
	http "net/http"
)

type Request struct {
	Method string
}

type CallToolRequest struct {
	Request
	Header http.Header
	Params CallToolParams
}

type CallToolParams struct {
	Name         string
	Arguments    any
	RawArguments json.RawMessage
}

func (r CallToolRequest) GetArguments() map[string]any { return nil }

func (r CallToolRequest) GetRawArguments() any { return nil }

func (r CallToolRequest) BindArguments(target any) error { return nil }

func (r CallToolRequest) GetString(key string, defaultValue string) string { return "" }

func (r CallToolRequest) RequireString(key string) (string, error) { return "", nil }

func (r CallToolRequest) GetStringSlice(key string, defaultValue []string) []string { return nil }

func (r CallToolRequest) RequireStringSlice(key string) ([]string, error) { return nil, nil }

func (r CallToolRequest) GetInt(key string, defaultValue int) int { return 0 }

func (r CallToolRequest) RequireInt(key string) (int, error) { return 0, nil }

func (r CallToolRequest) GetIntSlice(key string, defaultValue []int) []int { return nil }

func (r CallToolRequest) RequireIntSlice(key string) ([]int, error) { return nil, nil }

func (r CallToolRequest) GetFloat(key string, defaultValue float64) float64 { return 0 }

func (r CallToolRequest) RequireFloat(key string) (float64, error) { return 0, nil }

func (r CallToolRequest) GetFloatSlice(key string, defaultValue []float64) []float64 { return nil }

func (r CallToolRequest) RequireFloatSlice(key string) ([]float64, error) { return nil, nil }

func ParseArgument(request CallToolRequest, key string, defaultVal any) any { return nil }

func ParseString(request CallToolRequest, key string, defaultValue string) string { return "" }

func ParseStringMap(request CallToolRequest, key string, defaultValue map[string]any) map[string]any {
	return nil
}

func ParseInt(request CallToolRequest, key string, defaultValue int) int { return 0 }

func ParseFloat32(request CallToolRequest, key string, defaultValue float32) float32 { return 0 }

func ParseFloat64(request CallToolRequest, key string, defaultValue float64) float64 { return 0 }

func ParseInt8(request CallToolRequest, key string, defaultValue int8) int8 { return 0 }

func ParseInt16(request CallToolRequest, key string, defaultValue int16) int16 { return 0 }

func ParseInt32(request CallToolRequest, key string, defaultValue int32) int32 { return 0 }

func ParseInt64(request CallToolRequest, key string, defaultValue int64) int64 { return 0 }

func ParseUInt(request CallToolRequest, key string, defaultValue uint) uint { return 0 }

func ParseUInt8(request CallToolRequest, key string, defaultValue uint8) uint8 { return 0 }

func ParseUInt16(request CallToolRequest, key string, defaultValue uint16) uint16 { return 0 }

func ParseUInt32(request CallToolRequest, key string, defaultValue uint32) uint32 { return 0 }

func ParseUInt64(request CallToolRequest, key string, defaultValue uint64) uint64 { return 0 }

type GetPromptRequest struct {
	Request
	Params GetPromptParams
	Header http.Header
}

type GetPromptParams struct {
	Name      string
	Arguments map[string]string
}

type ReadResourceRequest struct {
	Request
	Header http.Header
	Params ReadResourceParams
}

type ReadResourceParams struct {
	URI       string
	Arguments map[string]any
}

type CompleteArgument struct {
	Name  string
	Value string
}

type CompleteContext struct {
	Arguments map[string]string
}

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
	Name string
}

type CallToolResult struct{}

type GetPromptResult struct{}

type ResourceContents interface{}

type Completion struct {
	Values []string
}

type TypedToolHandlerFunc[T any] func(ctx context.Context, request CallToolRequest, args T) (*CallToolResult, error)

type StructuredToolHandlerFunc[TArgs any, TResult any] func(ctx context.Context, request CallToolRequest, args TArgs) (TResult, error)

func NewTypedToolHandler[T any](handler TypedToolHandlerFunc[T]) func(ctx context.Context, request CallToolRequest) (*CallToolResult, error) {
	return nil
}

func NewStructuredToolHandler[TArgs any, TResult any](handler StructuredToolHandlerFunc[TArgs, TResult]) func(ctx context.Context, request CallToolRequest) (*CallToolResult, error) {
	return nil
}
