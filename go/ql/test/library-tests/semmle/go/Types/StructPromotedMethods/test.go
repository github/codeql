package main

import (
	"hash"
	"io"
)

type LocalIface interface {
	Foo()
}

type SubLocalIface interface {
	LocalIface
}

type LocalVal struct{}

func (LocalVal) Foo() {}

type PtrIface interface {
	PtrMeth() int
}

type InnerPtr struct {
	val int
}

func (p *InnerPtr) PtrMeth() int {
	return p.val
}

type MidPtr struct {
	InnerPtr
}

type MidWithPtrLeaf struct {
	*InnerPtr
}

type LeafVal struct{}

func (LeafVal) PtrMeth() int { return 0 }

type InnerValDepth2 struct {
	LeafVal
}

type DeepFieldFoo struct {
	Sub struct {
		Foo int
	}
}

type MidFieldFoo struct {
	Foo int
}

type InnerLocalVal struct {
	LocalVal
}

// Anonymous struct value method sets and Type.implements:
var sLocal struct{ LocalIface }       // $ implements=LocalIface implements=SubLocalIface
var sSubLocal struct{ SubLocalIface } // $ implements=LocalIface implements=SubLocalIface
var sHash struct{ hash.Hash }         // $ implements=Hash implements=Writer
var sAmbigIface struct {              // $ implements=Closer
	io.Reader
	io.ReadCloser
}
var sValPtr struct{ InnerPtr }
var sPtrDirect struct{ *InnerPtr }         // $ implements=PtrIface
var sPtrNested struct{ *MidPtr }           // $ implements=PtrIface
var sValNestedPtr struct{ MidWithPtrLeaf } // $ implements=PtrIface
var sPtrShadowsVal struct {
	InnerPtr
	InnerValDepth2
}
var sAmbigPtrAndVal struct {
	InnerPtr
	LeafVal
}
var sFieldShadowsMeth struct {
	Foo int
	LocalVal
}
var sMidFieldShadowsDeepMeth struct {
	MidFieldFoo
	InnerLocalVal
}
var sMethShadowsDeepField struct { // $ implements=LocalIface implements=SubLocalIface
	LocalVal
	DeepFieldFoo
}

// StructType.getMethodAtDepth:
type InnerWriter struct {
	io.Writer
}

type DepthSubLocalIface struct { // $ methodDepth=Foo:1
	SubLocalIface
}

type DepthShadowedHash struct { // $ methodDepth=Sum:1 methodDepth=Reset:1 methodDepth=Size:1 methodDepth=BlockSize:1 methodDepth=Write:1
	hash.Hash
	InnerWriter
}

type DepthOuterPtrChain struct { // $ methodDepth=PtrMeth:2
	MidPtr
}

// Implicit field reads on promoted method calls:
func source() string { return "tainted" }
func sink(string)    {}

type RichStringWriter interface {
	io.StringWriter
	Extra()
}

type InnerStringWriter struct {
	io.StringWriter
}

type DepthShadowedStringWriter struct { // $ methodDepth=Extra:1 methodDepth=WriteString:1
	RichStringWriter
	InnerStringWriter
}

type RealRichWriter struct{}

func (RealRichWriter) WriteString(s string) (int, error) {
	sink(s) // $ hasValueFlow="s"
	return 0, nil
}
func (RealRichWriter) Extra() {}

type SpuriousStringWriter struct{}

func (SpuriousStringWriter) WriteString(s string) (int, error) {
	sink(s)
	return 0, nil
}

func testPromotedMethodFlow() {
	sw := DepthShadowedStringWriter{
		RichStringWriter:  RealRichWriter{},
		InnerStringWriter: InnerStringWriter{StringWriter: SpuriousStringWriter{}},
	}
	sw.WriteString(source())
}

func main() {
	testPromotedMethodFlow()
}
