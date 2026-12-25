package main

import (
	"fmt"
	"os"
)

func recoverPanic() {
	blah := recover()
	fmt.Println("recovered: ", blah)
}

func canRecover() {
	defer recoverPanic()
	panic("")
}

type Callback struct {
	fn func() bool
}

func (methods *Callback) run() {
	methods.fn()
}

func defertest(callback Callback) bool {
	defer callback.fn()
	defer (&callback).fn()
	fmt.Println("print something")
	return false
}

func deferBeforeExit() {
	defer recoverPanic()
	os.Exit(1)
}

func deferredPanic() {
	defer recoverPanic()
	defer panic("deferred panic")
}

func finalDeferredPanic() {
	defer panic("final deferred panic")
}

func deferredExitStopsRemaining() {
	defer recoverPanic()
	defer os.Exit(1)
}

func deferBeforePossiblePanic(values []int, index int) {
	defer recoverPanic()
	_ = values[index]
}

func conditionalDefer(register bool) {
	if register {
		defer recoverPanic()
	}
	fmt.Println("done")
}

func repeatedDefer(count int) {
	for i := 0; i < count; i++ {
		defer recoverPanic()
	}
}

func bypassedDefer(skip bool) {
	if skip {
		goto done
	}
	defer recoverPanic()
done:
	fmt.Println("done")
}

func panicAroundDefer(panicEarly bool) {
	if panicEarly {
		panic("early")
	}
	defer recoverPanic()
	panic("late")
}

func panicWithArg(_ int) {
	panic("deferred panic")
}

func deferredPanicWithPanickingArg(xs []int) {
	defer recoverPanic()
	defer panicWithArg(xs[0])
}

func nonRecoverCleanup() {}

func panicAfterNonRecoverDefer(s []byte) int {
	defer clear(s)
	defer nonRecoverCleanup()
	panic("unrecovered")
}

func parenthesizedExitAndPanic(cond bool) int {
	if cond {
		defer recoverPanic()
		(os.Exit)(1)
	}
	defer recoverPanic()
	defer (os.Exit)(1)
	return 0
}

func recoveredBodyPanicBeforeEarlierPanickingDefer() int {
	defer (panic)("earlier panic")
	defer recoverPanic()
	panic("body panic")
}

func recoveredDeferredPanicAllowsNormalReturn() int {
	defer recoverPanic()
	defer (panic)("deferred panic")
	return 1
}

func loopNonPanickingDeferWithBodyPanic(xs [][]byte) {
	for _, s := range xs {
		defer clear(s)
	}
	panic("unrecovered loop")
}


