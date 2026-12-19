package main

import (
	"bytes"
	"encoding/json"
	"strings"
)

// Bad: escaping only double quotes turns an existing backslash before a quote
// into a trailing backslash, so the literal ends early.
func quotedB(v interface{}) string {
	j, _ := json.Marshal(v) // $ MISSING: Source[go/unsafe-quoting]
	escaped := strings.ReplaceAll(string(j), "\"", "\\\"")
	return "\"" + escaped + "\"" // $ MISSING: Alert[go/unsafe-quoting]
}

// Bad: double quotes are escaped before backslashes.
func quotedC(v interface{}) string {
	j, _ := json.Marshal(v) // $ MISSING: Source[go/unsafe-quoting]
	escaped := strings.ReplaceAll(string(j), "\"", "\\\"")
	escaped = strings.ReplaceAll(escaped, `\`, `\\`)
	return "\"" + escaped + "\"" // $ MISSING: Alert[go/unsafe-quoting]
}

// Good: backslashes are escaped before double quotes.
func quotedD(v interface{}) string {
	j, _ := json.Marshal(v)
	escaped := strings.ReplaceAll(string(j), `\`, `\\`)
	escaped = strings.ReplaceAll(escaped, "\"", "\\\"")
	return "\"" + escaped + "\""
}

// Good: a single Replacer escapes backslashes and quotes in one pass.
func quotedReplacer(v interface{}) string {
	j, _ := json.Marshal(v)
	escaped := strings.NewReplacer("\\", "\\\\", "\"", "\\\"").Replace(string(j))
	return "\"" + escaped + "\""
}

// Bad: a Replacer that only escapes double quotes.
func quotedBadReplacer(v interface{}) string {
	j, _ := json.Marshal(v) // $ MISSING: Source[go/unsafe-quoting]
	escaped := strings.NewReplacer("\"", "\\\"").Replace(string(j))
	return "\"" + escaped + "\"" // $ MISSING: Alert[go/unsafe-quoting]
}

// Bad: WriteString escapes only double quotes.
func quotedBadReplacerWriteString(v interface{}) string {
	j, _ := json.Marshal(v) // $ MISSING: Source[go/unsafe-quoting]
	var buf strings.Builder
	strings.NewReplacer("\"", "\\\"").WriteString(&buf, string(j))
	return "\"" + buf.String() + "\"" // $ MISSING: Alert[go/unsafe-quoting]
}

// Good: bytes.ReplaceAll escapes backslashes before converting to string.
func quotedBytes(v interface{}) string {
	j, _ := json.Marshal(v)
	bs := bytes.ReplaceAll(j, []byte(`\`), []byte(`\\`))
	escaped := strings.ReplaceAll(string(bs), "\"", "\\\"")
	return "\"" + escaped + "\""
}

// Good: quote characters are removed rather than escaped.
func quotedRemoved(v interface{}) string {
	j, _ := json.Marshal(v)
	escaped := strings.ReplaceAll(string(j), "\"", "")
	return "\"" + escaped + "\""
}

// Good: quote characters are doubled rather than escaped.
func quotedDoubled(v interface{}) string {
	j, _ := json.Marshal(v)
	escaped := strings.ReplaceAll(string(j), "\"", "\"\"")
	return "\"" + escaped + "\""
}

// Good: non-backslash escaping.
func quotedHtmlEntity(v interface{}) string {
	j, _ := json.Marshal(v)
	escaped := strings.ReplaceAll(string(j), "\"", "&quot;")
	return "\"" + escaped + "\""
}

// Good: chained replacements between backslashes and quotes.
func quotedChained(v interface{}) string {
	j, _ := json.Marshal(v)
	escaped := strings.ReplaceAll(string(j), `\`, `\\`)
	escaped = strings.ReplaceAll(escaped, "\r", "\\r")
	escaped = strings.ReplaceAll(escaped, "\"", "\\\"")
	return "\"" + escaped + "\""
}
