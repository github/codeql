package main

import (
	"bytes"
	"encoding/json"
	"os"
)

func source() string {
	return "tainted"
}

func sink(any) {}

func sinkVal(s string) {
	sink(s) // $ hasValueFlow="s"
}

func noopVal(string) {}

type holder struct {
	x string
}

func (h *holder) sinkField() {
	sink(h.x) // $ hasValueFlow="selection of x"
}

func (h *holder) setField(v string) {
	h.x = v
}

func setHolder(h *holder, v string) {
	h.x = v
}

func sinkHolder(h *holder) {
	sink(h.x) // $ hasValueFlow="selection of x"
}

// 1. Argument evaluated at defer registration, not at function exit.
func testDeferArgSavedAtRegistration() {
	x := source()
	defer func(v string) {
		sink(v) // $ hasValueFlow="v"
	}(x)
	x = "clean"
	_ = x
}

func testDeferArgReassignedAfterNoFlow() {
	x := "clean"
	defer func(v string) {
		sink(v)
	}(x)
	x = source()
	_ = x
}

// 2. Callee variable evaluated at defer registration.
func testDeferCalleeSavedAtRegistration() {
	fn := func(v string) {
		sink(v) // $ hasValueFlow="v"
	}
	defer fn(source())
	fn = noopVal
	_ = fn
}

func testDeferCalleeReassignedAfterNoFlow() {
	fn := noopVal
	defer fn(source())
	fn = func(v string) {
		sink(v)
	}
	_ = fn
}

// 3. Method receiver evaluated at defer registration.
func testDeferReceiverSavedAtRegistration() {
	h := &holder{x: source()}
	defer h.sinkField()
	h = &holder{x: "clean"}
	_ = h
}

func testDeferReceiverReassignedAfterNoFlow() {
	h := &holder{x: "clean"}
	defer func(r *holder) {
		sink(r.x)
	}(h)
	h = &holder{x: source()}
	_ = h
}

// 4. Interface receiver evaluated at defer registration.
type runner interface {
	run(string)
}

type sinkRunner struct{}

func (sinkRunner) run(v string) {
	sink(v) // $ hasValueFlow="v"
}

type noopRunner struct{}

func (noopRunner) run(string) {}

type otherSinkRunner struct{}

func (otherSinkRunner) run(v string) {
	sink(v)
}

func testDeferInterfaceReceiver() {
	var r runner = sinkRunner{}
	defer r.run(source())
	r = noopRunner{}
	_ = r
}

func testDeferInterfaceReceiverReassignedAfterNoFlow() {
	var r runner = noopRunner{}
	defer r.run(source())
	r = otherSinkRunner{}
	_ = r
}

// 5. Bound method value assigned to variable and deferred.
func testDeferBoundMethodValue() {
	h := &holder{x: source()}
	f := h.sinkField
	defer f()
	clean := &holder{x: "clean"}
	f = clean.sinkField
	_ = f
}

// 6. Spread multi-value call in defer.
func sourceAndClean() (string, string) {
	return source(), "clean"
}

func testDeferSpreadTuple() {
	defer func(a, b string) {
		sink(a) // $ hasValueFlow="a"
		sink(b)
	}(sourceAndClean())
}

// 7. Variadic call in defer.
func testDeferVariadic() {
	x := source()
	defer func(prefix string, rest ...string) {
		sink(prefix)
		sink(rest[0]) // $ hasValueFlow="index expression"
	}("clean", x)
	x = "clean"
	_ = x
}

func testDeferVariadicReassignedAfterNoFlow() {
	x := "clean"
	defer func(prefix string, rest ...string) {
		sink(rest[0])
	}("clean", x)
	x = source()
	_ = x
}

// 8. Conditional and loop defers.
func testConditionalDefer(cond bool) {
	x := source()
	if cond {
		defer sinkVal(x)
	}
	x = "clean"
	_ = x
}

func testConditionalDeferReassignedAfterNoFlow(cond bool) {
	x := "clean"
	if cond {
		defer func(v string) {
			sink(v)
		}(x)
	}
	x = source()
	_ = x
}

func testLoopDefer(n int) {
	for i := 0; i < n; i++ {
		x := source()
		defer func(v string) {
			sink(v) // $ hasValueFlow="v"
		}(x)
	}
}

// 9. Unnamed return values in functions with defer.
func unnamedReturnValue() string {
	x := source()
	defer noopVal("done")
	return x
}

func unnamedReturnMutatedByDeferArg() *holder {
	h := &holder{}
	defer setHolder(h, source())
	sink(h.x) // body runs before defer: no flow
	return h
}

func unnamedReturnMutatedByDeferReceiver() *holder {
	h := &holder{}
	defer h.setField(source())
	sink(h.x) // body runs before defer: no flow
	return h
}

func unnamedReturnReassignedAfterDefer() *holder {
	h := &holder{}
	defer setHolder(h, source())
	h = &holder{}
	return h
}

func testUnnamedReturns() {
	sink(unnamedReturnValue())                    // $ hasValueFlow="call to unnamedReturnValue"
	sink(unnamedReturnMutatedByDeferArg().x)      // $ hasValueFlow="selection of x"
	sink(unnamedReturnMutatedByDeferReceiver().x) // $ hasValueFlow="selection of x"
	sink(unnamedReturnReassignedAfterDefer().x)
}

// 10. Named return values with defer.
func namedReturnNaked() (h *holder) {
	h = &holder{}
	defer setHolder(h, source())
	return
}

func namedReturnFromLocal() (res *holder) {
	h := &holder{}
	defer setHolder(h, source())
	return h
}

func namedReturnClosureWrite() (res string) {
	defer func() {
		res = source()
	}()
	return "clean"
}

func testNamedReturns() {
	sink(namedReturnNaked().x)      // $ hasValueFlow="selection of x"
	sink(namedReturnFromLocal().x)  // $ hasValueFlow="selection of x"
	sink(namedReturnClosureWrite()) // $ hasValueFlow="call to namedReturnClosureWrite"
}

// 11. LIFO ordering between multiple defers.
func testDeferLifoFlow() {
	h := &holder{}
	defer sinkHolder(h)          // registered first -> runs second (sees mutation)
	defer setHolder(h, source()) // registered second -> runs first (mutates h.x)
}

func testDeferLifoReverseNoFlow() {
	h := &holder{}
	defer setHolder(h, source()) // registered first -> runs second (too late)
	defer func(p *holder) {      // registered second -> runs first (h.x still clean)
		sink(p.x)
	}(h)
}

// 12. Parameter out-flow when mutated by defer inside callee.
func fillHolderDeferred(h *holder) {
	defer setHolder(h, source())
}

func testParamMutatedByDefer() {
	h := &holder{}
	fillHolderDeferred(h)
	sink(h.x) // $ hasValueFlow="selection of x"
}

// 13. Address-of variable (&res) mutated by deferred call (taint tracking).
type jsonBox struct {
	Val string
}

func noopJsonBox(*jsonBox) {}

func deferUnmarshalNamedResult() (res jsonBox) {
	defer json.Unmarshal([]byte(source()), &res)
	return
}

func deferUnmarshalOverridesExplicitNamedReturn() (res jsonBox) {
	defer json.Unmarshal([]byte(source()), &res)
	return jsonBox{}
}

func deferUnmarshalUnnamedResultNoFlow() jsonBox {
	var res jsonBox
	defer json.Unmarshal([]byte(source()), &res)
	return res // copied before defer runs: no flow
}

func deferNoopPtrClearedBeforeReturn() (res jsonBox) {
	res.Val = source()
	defer noopJsonBox(&res)
	res = jsonBox{}
	return
}

func testDeferAddressOfVariableTaint() {
	sink(deferUnmarshalNamedResult().Val)                  // $ hasTaintFlow="selection of Val"
	sink(deferUnmarshalOverridesExplicitNamedReturn().Val) // $ hasTaintFlow="selection of Val"
	sink(deferUnmarshalUnnamedResultNoFlow().Val)
	sink(deferNoopPtrClearedBeforeReturn().Val)
}

// 14. Deferred promoted method with flow summary.
type embeddedBuffer struct {
	*bytes.Buffer
}

func deferPromotedWriteTo() *bytes.Buffer {
	in := embeddedBuffer{Buffer: bytes.NewBufferString(source())}
	out := &bytes.Buffer{}
	defer in.WriteTo(out)
	return out
}

func testDeferPromotedSummary() {
	sink(deferPromotedWriteTo().String()) // $ hasTaintFlow="call to String"
}

// 15. Unreachable and unresolved defer statements (CFG/IR/SSA consistency).
func testUnreachableAndUnresolvedDefer(fn func(string), h *holder) {
	defer unresolvedCallee(source(), unresolvedArg)
	defer missingPkg.Cleanup(source())
	return
	defer fn(source())
	defer h.setField(source())
}

// 16. Nested access paths, promoted methods, implicit deref, &o.Inner, parameters, and globals.
type innerNode struct {
	val string
}

func (i *innerNode) setVal(v string) {
	i.val = v
}

func setInnerNode(i *innerNode, v string) {
	i.val = v
}

func sinkInnerNode(i *innerNode) {
	sink(i.val) // $ hasValueFlow="selection of val"
}

type midNode struct {
	in *innerNode
}

type embeddedPtrNode struct {
	*innerNode
}

type outerNode struct {
	mid   midNode
	midPt *midNode
	mids  []midNode
	emb   embeddedPtrNode
}

func deferNestedFieldRecv() outerNode {
	o := outerNode{mid: midNode{in: &innerNode{}}}
	defer o.mid.in.setVal(source())
	sink(o.mid.in.val) // body runs before defer: no flow
	return o
}

func deferNestedPtrFieldRecv() outerNode {
	o := outerNode{midPt: &midNode{in: &innerNode{}}}
	defer o.midPt.in.setVal(source())
	return o
}

func deferNestedSliceRecv() outerNode {
	o := outerNode{mids: []midNode{{in: &innerNode{}}}}
	defer o.mids[0].in.setVal(source())
	return o
}

func deferPromotedPtrRecv() outerNode {
	o := outerNode{emb: embeddedPtrNode{innerNode: &innerNode{}}}
	defer o.emb.setVal(source())
	return o
}

func deferNestedFieldArg() outerNode {
	o := outerNode{mid: midNode{in: &innerNode{}}}
	defer setInnerNode(o.mid.in, source())
	return o
}

func mutateOuterParamDeferred(o *outerNode) {
	defer o.mid.in.setVal(source())
}

type sliceWrapper struct {
	items []string
}

func (w sliceWrapper) setFirst(v string) {
	w.items[0] = v
}

func deferImplicitDerefValueRecv() *sliceWrapper {
	w := &sliceWrapper{items: make([]string, 1)}
	defer w.setFirst(source())
	return w
}

var globalDeferHolder = &holder{}

func writeGlobalInDefer() {
	defer globalDeferHolder.setField(source())
}

func testDeferredAccessPaths() {
	sink(deferNestedFieldRecv().mid.in.val)      // $ hasValueFlow="selection of val"
	sink(deferNestedPtrFieldRecv().midPt.in.val) // $ hasValueFlow="selection of val"
	sink(deferNestedSliceRecv().mids[0].in.val)  // $ hasValueFlow="selection of val"
	sink(deferPromotedPtrRecv().emb.val)         // $ hasValueFlow="selection of val"
	sink(deferNestedFieldArg().mid.in.val)       // $ hasValueFlow="selection of val"

	o := &outerNode{mid: midNode{in: &innerNode{}}}
	mutateOuterParamDeferred(o)
	sink(o.mid.in.val) // $ hasValueFlow="selection of val"

	sink(deferImplicitDerefValueRecv().items[0]) // $ hasValueFlow="index expression"

	writeGlobalInDefer()
	sink(globalDeferHolder.x) // $ hasValueFlow="selection of x"
}

func testDeferredNestedLifo() {
	o := outerNode{mid: midNode{in: &innerNode{}}}
	defer sinkInnerNode(o.mid.in)   // runs second: sees mutation
	defer o.mid.in.setVal(source()) // runs first
}

func testDeferredNestedLifoNoFlow() {
	o := outerNode{mid: midNode{in: &innerNode{}}}
	defer o.mid.in.setVal(source()) // runs second: too late
	defer func(in *innerNode) {     // runs first
		sink(in.val)
	}(o.mid.in)
}

type jsonNestedOuter struct {
	Inner jsonBox
	Clean string
}

func sinkJsonBoxPtr(p *jsonBox) {
	sink(p.Val) // $ MISSING: hasTaintFlow="selection of Val"
}

func deferAddressOfFieldNamed() (o jsonNestedOuter) {
	defer json.Unmarshal([]byte(source()), &o.Inner)
	sink(o.Inner.Val) // body runs before defer: no flow
	return
}

func deferAddressOfFieldUnnamedNoFlow() jsonNestedOuter {
	var o jsonNestedOuter
	defer json.Unmarshal([]byte(source()), &o.Inner)
	return o // copied by value before defer runs: no flow
}

func deferAddressOfFieldReturnPtr() *jsonBox {
	var o jsonNestedOuter
	defer json.Unmarshal([]byte(source()), &o.Inner)
	return &o.Inner
}

func testDeferredAddressOfField() {
	res := deferAddressOfFieldNamed()
	sink(res.Inner.Val) // $ hasTaintFlow="selection of Val"
	sink(res.Clean)

	sink(deferAddressOfFieldUnnamedNoFlow().Inner.Val)
	sink(deferAddressOfFieldReturnPtr().Val) // $ MISSING: hasTaintFlow="selection of Val"

	var o jsonNestedOuter
	defer sinkJsonBoxPtr(&o.Inner)
	defer json.Unmarshal([]byte(source()), &o.Inner)
}

// 17. Value variable mutated via implicit pointer-receiver address.
func deferValueBufferNamed() (b bytes.Buffer) {
	defer b.WriteString(source())
	return
}

func deferValueBufferUnnamedNoFlow() bytes.Buffer {
	var b bytes.Buffer
	defer b.WriteString(source())
	return b // copied before defer runs: no flow
}

func testDeferredImplicitAddrReceiver() {
	b1 := deferValueBufferNamed()
	sink(b1.String()) // $ hasTaintFlow="call to String"

	b2 := deferValueBufferUnnamedNoFlow()
	sink(b2.String())
}

// 18. Built-in clear() in defer statements.
func taintedBytes() []byte {
	b := make([]byte, 8)
	_, _ = bytes.NewBufferString(source()).Read(b)
	return b
}

func deferClearUnnamed() []byte {
	b := taintedBytes()
	defer clear(b)
	sink(string(b)) // $ hasTaintFlow="type conversion"
	return b
}

func deferClearNamed() (b []byte) {
	b = taintedBytes()
	defer clear(b)
	return
}

func deferClearConditional(cond bool) []byte {
	b := taintedBytes()
	if cond {
		defer clear(b)
	}
	return b
}

func deferClearAfterEarlyReturn(cond bool) []byte {
	b := taintedBytes()
	if cond {
		return b
	}
	defer clear(b)
	return b
}

func deferClearReturnStringBeforeClear() string {
	b := taintedBytes()
	defer clear(b)
	return string(b) // evaluated before defer clear(b) runs: still tainted
}

func deferClearReassignedNamed() (b []byte) {
	b = taintedBytes()
	defer clear(b)
	b = taintedBytes() // new slice assigned after defer registration: not cleared
	return
}

func sinkBytesCleared(b []byte) {
	sink(string(b))
}

func sinkBytesNotCleared(b []byte) {
	sink(string(b)) // $ hasTaintFlow="type conversion"
}

func testDeferClear() {
	sink(string(deferClearUnnamed()))
	sink(string(deferClearNamed()))
	sink(string(deferClearConditional(false)))      // $ hasTaintFlow="type conversion"
	sink(string(deferClearAfterEarlyReturn(false))) // $ hasTaintFlow="type conversion"
	sink(deferClearReturnStringBeforeClear())       // $ hasTaintFlow="call to deferClearReturnStringBeforeClear"
	sink(string(deferClearReassignedNamed()))       // $ hasTaintFlow="type conversion"

	b1 := taintedBytes()
	defer sinkBytesCleared(b1) // runs after clear(b1): sanitized
	defer clear(b1)

	b2 := taintedBytes()
	defer clear(b2)
	defer sinkBytesNotCleared(b2) // runs before clear(b2): not sanitized
}

// 19. Constant boolean argument branch pruning on deferred calls.
func deferBoolFalseHelper(doSink bool, v string) {
	if doSink {
		sink(v)
	}
}

func deferBoolTrueHelper(doSink bool, v string) {
	if doSink {
		sink(v) // $ hasValueFlow="v"
	}
}

func testDeferConstantBoolPruning() {
	defer deferBoolFalseHelper(false, source())

	flagFalse := false
	defer deferBoolFalseHelper(flagFalse, source())
	flagFalse = true

	flagTrue := true
	defer deferBoolTrueHelper(flagTrue, source())
	flagTrue = false
}

// 20. Element access paths, named-result return expressions, local aliases, and float constants.
func (i *innerNode) sinkValMethod() {
	sink(i.val) // $ MISSING: hasValueFlow="selection of val"
}

func deferSliceElemReturned() *innerNode {
	items := []*innerNode{{}}
	defer items[0].setVal(source())
	return items[0]
}

func deferNamedResultReturnField() (res *innerNode) {
	o := outerNode{mid: midNode{in: &innerNode{}}}
	defer o.mid.in.setVal(source())
	return o.mid.in
}

func deferNamedResultReturnAddr() (res *jsonBox) {
	var o jsonNestedOuter
	defer json.Unmarshal([]byte(source()), &o.Inner)
	return &o.Inner
}

func deferLocalAliasFieldReturned() *innerNode {
	o := outerNode{mid: midNode{in: &innerNode{}}}
	p := o.mid.in
	defer o.mid.in.setVal(source())
	return p
}

func takeDeferConstFloat(f float64, s string, b bool, n int) {}

func testDeferElementAndOriginPaths() {
	sink(deferSliceElemReturned().val)       // $ MISSING: hasValueFlow="selection of val"
	sink(deferNamedResultReturnField().val)  // $ hasValueFlow="selection of val"
	sink(deferNamedResultReturnAddr().Val)   // $ MISSING: hasTaintFlow="selection of Val"
	sink(deferLocalAliasFieldReturned().val) // $ MISSING: hasValueFlow="selection of val"

	var arr [2]innerNode
	defer arr[0].sinkValMethod()
	defer arr[0].setVal(source())

	defer takeDeferConstFloat(3.5, "abc", true, 7)
}

// 21. Symmetric explicit-& / implicit-receiver lvalue mutations and panicking defers.
type holderWithInnerVal struct {
	in innerNode
}

func sinkInnerNodeFromImplicit(p *innerNode) {
	sink(p.val) // $ MISSING: hasValueFlow="selection of val"
}

func (i *innerNode) sinkValPtrField() {
	sink(i.val) // $ MISSING: hasValueFlow="selection of val"
}

func (i *innerNode) sinkValSliceElem() {
	sink(i.val) // $ MISSING: hasValueFlow="selection of val"
}

func (i *innerNode) sinkValFromExplicitAddr() {
	sink(i.val) // $ MISSING: hasValueFlow="selection of val"
}

func (i *innerNode) sinkValReassignedNoFlow() {
	sink(i.val)
}

func deferImplicitReceiverReturnAddr() *innerNode {
	var o holderWithInnerVal
	defer o.in.setVal(source())
	return &o.in
}

func setHolderAndPanic(h *holder, v string) {
	h.x = v
	panic("boom")
}

func testSymmetricAddrAndPanickingDefer() {
	sink(deferImplicitReceiverReturnAddr().val) // $ MISSING: hasValueFlow="selection of val"

	p := &holderWithInnerVal{}
	defer p.in.sinkValPtrField()
	defer p.in.setVal(source())

	pReassigned := &holderWithInnerVal{}
	defer pReassigned.in.sinkValReassignedNoFlow()
	pReassigned = &holderWithInnerVal{}
	defer pReassigned.in.setVal(source())

	items := make([]innerNode, 1)
	defer items[0].sinkValSliceElem()
	defer items[0].setVal(source())

	var o1 holderWithInnerVal
	defer sinkInnerNodeFromImplicit(&o1.in)
	defer o1.in.setVal(source())

	var o2 holderWithInnerVal
	defer o2.in.sinkValFromExplicitAddr()
	defer setInnerNode(&o2.in, source())

	h := &holder{}
	defer func(q *holder) {
		_ = recover()
		sink(q.x) // $ hasValueFlow="selection of x"
	}(h)
	defer setHolderAndPanic(h, source())
}

// 22. Nested address expressions, value-copy capture isolation, and bool receiver pruning.
type deferBoolFlag bool

func (f deferBoolFlag) maybeSinkFalse(v string) {
	if bool(f) {
		sink(v)
	}
}

func (f deferBoolFlag) maybeSinkTrue(v string) {
	if bool(f) {
		sink(v) // $ hasValueFlow="v"
	}
}

func deferNestedAddrNamedResult() (box jsonBox) {
	defer json.Unmarshal([]byte(source()), &*(&box))
	return jsonBox{}
}

func syncUnmarshalAndMakeSlice(p *jsonBox, v string) []innerNode {
	json.Unmarshal([]byte(v), p)
	return make([]innerNode, 1)
}

func testNestedAddrNoSyncLeak() {
	var boxSync jsonBox
	defer json.Unmarshal([]byte(source()), &*(&boxSync))
	sink(boxSync.Val)
}

func testNestedAddrLifoAndSyncSubCall() {
	sink(deferNestedAddrNamedResult().Val) // $ MISSING: hasTaintFlow="selection of Val"

	var arrLifo [1]innerNode
	defer arrLifo[0].sinkValFromExplicitAddr()
	defer setInnerNode(&(&arrLifo)[0], source())

	var syncBox jsonBox
	defer syncUnmarshalAndMakeSlice(&syncBox, source())[0].setVal("safe")
	sink(syncBox.Val) // $ hasTaintFlow="selection of Val"
}

func testValueCopyCaptureIsolation() {
	orig := jsonBox{Val: "safe"}
	copied := orig
	defer func() {
		sink(orig.Val)
	}()
	defer json.Unmarshal([]byte(source()), &copied)
}

func testDirectCaptureInPlaceMutation() {
	captured := jsonBox{Val: "safe"}
	defer func() {
		sink(captured.Val) // $ hasTaintFlow="selection of Val"
	}()
	captured = jsonBox{Val: "safe2"}
	defer json.Unmarshal([]byte(source()), &captured)
}

func testSharedPtrCopyCaptureMutation() {
	origPtr := midNode{in: &innerNode{}}
	copiedPtr := origPtr
	defer func() {
		sink(origPtr.in.val) // $ MISSING: hasValueFlow="selection of val"
	}()
	defer copiedPtr.in.setVal(source())
}

func testDeferBoolReceiverPruning() {
	fFalse := deferBoolFlag(false)
	defer fFalse.maybeSinkFalse(source())
	fTrue := deferBoolFlag(true)
	defer fTrue.maybeSinkTrue(source())
}

func panicWithInt(_ int) {
	panic("boom")
}

func testDeferPanicWithPanickingArg(xs []int) {
	x := "safe"
	defer func() {
		recover()
		sink(x) // $ hasValueFlow="x"
	}()
	defer panicWithInt(xs[0])
	x = source()
}

func deferClearNamedExplicit() (b []byte) {
	b = make([]byte, 8)
	copy(b, []byte(source()))
	defer clear(b)
	return b
}

func deferClearMultiBranchNil(cond bool) []byte {
	if cond {
		return nil
	}
	b := make([]byte, 8)
	copy(b, []byte(source()))
	defer clear(b)
	return b
}

func deferClearNamedMultiBranchNil(cond bool) (b []byte) {
	if cond {
		return nil
	}
	b = make([]byte, 8)
	copy(b, []byte(source()))
	defer clear(b)
	return b
}

func deferClearEarlyReturnNotSanitized(cond bool) []byte {
	b := make([]byte, 8)
	copy(b, []byte(source()))
	if cond {
		return b
	}
	defer clear(b)
	return b
}

func sinkBytesAsString(b []byte) {
	sink(string(b)) // $ hasTaintFlow="type conversion"
}

type byteSliceBox struct {
	buf []byte
}

func copyFromString(dst []byte, s string) {
	copy(dst, []byte(s))
}

func deferClearFieldReassigned() []byte {
	var box byteSliceBox
	box.buf = make([]byte, 8)
	defer clear(box.buf)
	box.buf = make([]byte, 8)
	copy(box.buf, []byte(source()))
	return box.buf
}

func deferClearIndirectReassigned() []byte {
	bInd := make([]byte, 8)
	defer clear(bInd)
	json.Unmarshal([]byte(source()), &bInd)
	return bInd
}

func deferClearOverwrittenByEarlierDefer() []byte {
	b := make([]byte, 8)
	defer copyFromString(b, source())
	defer clear(b)
	return b
}

func syncClearOverwrittenByDefer() []byte {
	b := make([]byte, 8)
	defer copyFromString(b, source())
	clear(b)
	return b
}

func testDeferClearEdgeCases(cond bool, n int) {
	sink(string(deferClearNamedExplicit()))
	sink(string(deferClearMultiBranchNil(cond)))
	sink(string(deferClearNamedMultiBranchNil(cond)))
	sink(string(deferClearEarlyReturnNotSanitized(cond))) // $ hasTaintFlow="type conversion"

	for i := 0; i < n; i++ {
		b := make([]byte, 8)
		copy(b, []byte(source()))
		defer sinkBytesAsString(b)
		if i == 1 {
			clear(b)
			return
		}
	}

	sink(string(deferClearFieldReassigned()))           // $ hasTaintFlow="type conversion"
	sink(string(deferClearIndirectReassigned()))        // $ hasTaintFlow="type conversion"
	sink(string(deferClearOverwrittenByEarlierDefer())) // $ MISSING: hasTaintFlow="type conversion"
	sink(string(syncClearOverwrittenByDefer()))         // $ MISSING: hasTaintFlow="type conversion"
}

func testDeferBarrierGuardAfterRegistration() {
	cmd := source() + ""
	defer sink(cmd)
	if cmd != "safe1" {
		os.Exit(1)
	}
}

func testDeferBarrierGuardWithReturnNotSanitized() {
	cmd := source() + ""
	defer sink(cmd) // $ hasTaintFlow="cmd"
	if cmd != "safe1" {
		return
	}
}

func testDeferBarrierGuardInLoopNotSanitized(n int) {
	for i := 0; i < n; i++ {
		cmd := source() + ""
		defer sink(cmd) // $ hasTaintFlow="cmd"
		if i == 1 {
			if cmd != "safe1" {
				os.Exit(1)
			}
		}
	}
}

func genericDeferSink[T any](v T) {
	sink(v) // $ hasValueFlow="v"
}

func testDeferParenthesizedAndGenericCallee() {
	defer (genericDeferSink[string])(source())
}

func sinkStringPtrPostReg(p *string) {
	sink(*p) // $ MISSING: hasValueFlow="star expression"
}

func sinkStringPtrTaintPostReg(p *string) {
	sink(*p) // $ MISSING: hasTaintFlow="star expression"
}

type postRegHolder struct {
	val string
}

func (h *postRegHolder) sinkValPtr() {
	sink(h.val) // $ MISSING: hasValueFlow="selection of val"
}

func sinkStringPtrCleanPostReg(p *string) {
	sink(*p)
}

func testDeferExplicitAddrAndImplicitPtrReceiverPostReg() {
	s1 := "clean"
	defer sinkStringPtrPostReg(&s1)
	s1 = source()

	s2 := "clean"
	_ = s2
	defer sinkStringPtrPostReg(&s2)
	func() {
		s2 = source()
	}()

	var box1 postRegHolder
	defer sinkStringPtrPostReg(&box1.val)
	box1.val = source()

	var box2 postRegHolder
	defer (box2.sinkValPtr)()
	box2.val = source()

	var box3 postRegHolder
	defer box3.sinkValPtr()
	box3 = postRegHolder{val: source()}

	var box4 postRegHolder
	defer sinkStringPtrPostReg(&box4.val)
	box4 = postRegHolder{val: source()}

	ptrReassigned := &postRegHolder{val: "clean"}
	defer sinkStringPtrCleanPostReg(&ptrReassigned.val)
	ptrReassigned = &postRegHolder{}
	ptrReassigned.val = source()

	sJson := "clean"
	defer sinkStringPtrTaintPostReg(&sJson)
	json.Unmarshal([]byte(source()), &sJson)
}

func sinkBytesTaintPostReg(b []byte) {
	sink(string(b)) // $ MISSING: hasTaintFlow="type conversion"
}

func sinkBytesCleanPostReg(b []byte) {
	sink(string(b))
}

func sinkMapValPostReg(m map[string]string) {
	sink(m["k"]) // $ MISSING: hasValueFlow="index expression"
}

func sinkByteBoxTaintPostReg(box byteSliceBox) {
	sink(string(box.buf)) // $ MISSING: hasTaintFlow="type conversion"
}

func testDeferSavedByValuePostRegMutations() {
	b1 := make([]byte, 8)
	defer sinkBytesTaintPostReg(b1)
	copy(b1, []byte(source()))

	bReassigned := make([]byte, 8)
	defer sinkBytesCleanPostReg(bReassigned)
	bReassigned = []byte(source())
	_ = bReassigned

	m := make(map[string]string)
	defer sinkMapValPostReg(m)
	m["k"] = source()

	box := byteSliceBox{buf: make([]byte, 8)}
	defer sinkByteBoxTaintPostReg(box)
	copy(box.buf, []byte(source()))
}

func inspectBytesReadOnly(b []byte) int {
	return len(b)
}

func deferClearStructFieldSameHeader() []byte {
	box := byteSliceBox{buf: make([]byte, 8)}
	defer clear(box.buf)
	copy(box.buf, []byte(source()))
	return box.buf
}

func syncClearMutatedAfterward() []byte {
	b := make([]byte, 8)
	copy(b, []byte(source()))
	clear(b)
	copy(b, []byte(source()))
	return b
}

func syncClearReadOnlyCallAfterward() []byte {
	b := make([]byte, 8)
	copy(b, []byte(source()))
	clear(b)
	_ = inspectBytesReadOnly(b)
	return b
}

func syncClearLoopReTainted(n int) {
	b := make([]byte, 8)
	for i := 0; i < n; i++ {
		clear(b)
		copy(b, []byte(source()))
		if i == 1 {
			sink(string(b)) // $ MISSING: hasTaintFlow="type conversion"
		}
	}
}

func inspectByteBoxPtrReadOnly(p *byteSliceBox) int {
	return len(p.buf)
}

func mutateBytesDedicatedDefer(b []byte) {
	copy(b, []byte(source()))
}

func deferClearWithReadOnlyLaterDefer() []byte {
	b := taintedBytes()
	defer inspectBytesReadOnly(b)
	defer clear(b)
	return b
}

func deferClearStructWithReadOnlyPtrLaterDefer() []byte {
	box := byteSliceBox{buf: taintedBytes()}
	defer inspectByteBoxPtrReadOnly(&box)
	defer clear(box.buf)
	return box.buf
}

func deferClearOverwrittenByDedicatedHelper() []byte {
	b := make([]byte, 8)
	defer mutateBytesDedicatedDefer(b)
	defer clear(b)
	return b
}

func deferClearWithReadOnlyClosureLaterDefer() []byte {
	b := taintedBytes()
	defer func() {
		_ = len(b)
	}()
	defer clear(b)
	return b
}

func deferClearWithMutatingClosureLaterDefer() []byte {
	b := taintedBytes()
	defer func() {
		copy(b, []byte(source()))
	}()
	defer clear(b)
	return b
}

func syncClearMutatedViaStructPtr() []byte {
	box := byteSliceBox{buf: taintedBytes()}
	clear(box.buf)
	p := &box
	copy(p.buf, []byte(source()))
	return box.buf
}

func syncClearNamedPhi(cond bool) (b []byte) {
	if cond {
		b = taintedBytes()
	} else {
		b = taintedBytes()
	}
	clear(b)
	return
}

func deferClearNamedPhi(cond bool) (b []byte) {
	if cond {
		b = taintedBytes()
	} else {
		b = taintedBytes()
	}
	defer clear(b)
	return
}

func deferClearNamedMultiBranchNilNaked(cond bool) (b []byte) {
	if cond {
		return nil
	}
	b = taintedBytes()
	defer clear(b)
	return
}

func deferClearNamedCondReassign(cond bool) (b []byte) {
	b = taintedBytes()
	defer clear(b)
	if cond {
		b = taintedBytes()
	}
	return
}

func testAdditionalClearSanitizerCases(cond bool, n int) {
	sink(string(deferClearStructFieldSameHeader()))
	sink(string(syncClearMutatedAfterward())) // $ MISSING: hasTaintFlow="type conversion"
	sink(string(syncClearReadOnlyCallAfterward()))
	syncClearLoopReTainted(n)
	sink(string(deferClearWithReadOnlyLaterDefer()))
	sink(string(deferClearStructWithReadOnlyPtrLaterDefer()))
	sink(string(deferClearOverwrittenByDedicatedHelper())) // $ MISSING: hasTaintFlow="type conversion"
	sink(string(deferClearWithReadOnlyClosureLaterDefer()))
	sink(string(deferClearWithMutatingClosureLaterDefer())) // $ MISSING: hasTaintFlow="type conversion"
	sink(string(syncClearMutatedViaStructPtr()))            // $ MISSING: hasTaintFlow="type conversion"
	sink(string(syncClearNamedPhi(cond)))
	sink(string(deferClearNamedPhi(cond)))
	sink(string(deferClearNamedMultiBranchNilNaked(cond)))
	sink(string(deferClearNamedCondReassign(cond))) // $ hasTaintFlow="type conversion"
}

func main() {}
