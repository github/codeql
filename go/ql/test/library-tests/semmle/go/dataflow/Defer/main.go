package main

import "os"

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

// 15. Unreachable and unresolved defer statements (CFG/IR/SSA consistency).
func testUnreachableAndUnresolvedDefer(fn func(string), h *holder) {
	defer unresolvedCallee(source(), unresolvedArg)
	defer missingPkg.Cleanup(source())
	defer (missingPkg.GenericCleanup[int])(source())
	return
	defer fn(source())
	defer h.setField(source())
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

func testDeferBoolReceiverPruning() {
	fFalse := deferBoolFlag(false)
	defer fFalse.maybeSinkFalse(source())
	fTrue := deferBoolFlag(true)
	defer fTrue.maybeSinkTrue(source())
}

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

func fillHolderDeferred(h *holder) {
	defer setHolder(h, source())
}

func testParamMutatedByDefer() {
	h := &holder{}
	fillHolderDeferred(h)
	sink(h.x) // $ hasValueFlow="selection of x"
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

type deferCloser interface {
	closeWith(v string)
}

type safeDeferCloser struct{}

func (safeDeferCloser) closeWith(v string) {}

type sinkDeferCloser struct{}

func (sinkDeferCloser) closeWith(v string) {
	sink(v) // $ hasValueFlow="v"
}

func testConditionalDeferInterfaceDispatch(cond bool) {
	var safe deferCloser = safeDeferCloser{}
	if cond {
		defer safe.closeWith(source())
	}

	var bad deferCloser = sinkDeferCloser{}
	if cond {
		defer bad.closeWith(source())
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

func main() {}
