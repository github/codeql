package main

import "fmt"

func bump(x *int) {
	*x++
}

func main() {
	x := 0
	var y int
	fmt.Println(x, y)

	z := 1
	bump(&z)
	fmt.Println(x, y, z)

	ss := make([]string, 3)
	ss[2] = "Hello, world!"
	fmt.Println(ss)
}

func test() (res int) {
	res = 4
	return
}

func test2() (res int) {
	res = 5
	return 6
}

func test3() (res int) {
	res = 7
	defer func() {
		res = 8
	}()
	return 9
}

func testDeferGvn() int {
	v := test()
	defer fmt.Println(v)
	return v
}

func noopGvnCleanup() {}

func testDeferLoopGvn(xs []int) {
	for range xs {
		v := test()
		defer fmt.Println(v)
	}
}

func testDeferRecoverUnnamedResultGvn(xs []int, idx int) int {
	defer func() { recover() }()
	_ = xs[idx]
	return 42
}

func testDeferNoRecoverUnnamedResultGvn(xs []int, idx int) int {
	defer noopGvnCleanup()
	_ = xs[idx]
	return 43
}

type gvnBox struct {
	v int
}

func makeGvnValBox() gvnBox {
	return gvnBox{v: 1}
}

func useGvnBox(_ gvnBox) {}

func testDeferStructUnmutatedGvn() {
	defer useGvnBox(makeGvnValBox())
}

func testDeferStructMutatedGvn(p *gvnBox) {
	defer useGvnBox(makeGvnValBox())
	p.v = 2
}

func testDeferBasicTypeAfterSideEffectGvn(p *gvnBox) int {
	x := test()
	defer fmt.Println(x)
	p.v = 2
	return x
}

func testUnnamedResultStructUnmutatedGvn() gvnBox {
	defer noopGvnCleanup()
	return makeGvnValBox()
}

func testUnnamedResultStructMutatedByDeferGvn(p *gvnBox) gvnBox {
	defer func() {
		p.v = 2
	}()
	return makeGvnValBox()
}



