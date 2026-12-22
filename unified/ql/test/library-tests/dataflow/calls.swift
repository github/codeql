func source(_ s: String) -> String { return s }

@discardableResult
func sink(_ s: String) -> String { return "" }

func t1() {
    func target(_ x: String) {
        sink(x)  // $ hasValueFlow=t1.1
    }
    target(source("t1.1"))
}

func t2() {
    func target() -> String {
        return source("t2.1")
    }
    sink(target())  // $ hasValueFlow=t2.1
}

func t3() {
    func target(x: String) {
        sink(x)  // $ hasValueFlow=t3.1
    }
    target(x: source("t3.1"))
}

func t4() {
    func target(_ x: String) -> String {
        return x + "foo"
    }
    sink(target(source("t4.1")))  // $ hasTaintFlow=t4.1
    sink(target(source("t4.2")))  // $ hasTaintFlow=t4.2
    sink(target("safe"))
}

func t5() {
    func target1(name x: String) {
        sink(x)  // $ hasValueFlow=t5.1
    }
    target1(name: source("t5.1"))

    func target2(name: String) {
        sink(name)  // $ hasValueFlow=t5.2
    }
    target2(name: source("t5.2"))
}

func t6() {
    func target(_ x: String, _ y: String) {
        sink(x)  // $ hasValueFlow=t6.1
        sink(y)  // $ hasValueFlow=t6.2
    }
    target(source("t6.1"), source("t6.2"))
}

class Box {
    var field: String = ""
}

func t7() {
    func target(_ x: Box) {
        x.field = source("t7.1")
    }
    let b = Box()
    sink(b.field)  // no flow
    target(b)
    sink(b.field)  // $ hasValueFlow=t7.1
}

func t8() {
    class C {
        var field: String = ""

        func store() {
            field = source("t8.1")
        }

        func read1() {
            sink(field)  // no flow
            store()
            sink(field)  // $ hasValueFlow=t8.1
        }

        func read2() {
            sink(field)  // no flow
            store()
            sink(self.field)  // $ hasValueFlow=t8.1
        }

        func read3() {
            sink(field)  // no flow
            self.store()
            sink(field)  // $ hasValueFlow=t8.1
        }

        func read4() {
            sink(field)  // no flow
            self.store()
            sink(self.field)  // $ hasValueFlow=t8.1
        }

        func read5() {
            sink(self.field)  // no flow
            store()
            sink(field)  // $ hasValueFlow=t8.1
        }

        func read6() {
            sink(self.field)  // no flow
            store()
            sink(self.field)  // $ hasValueFlow=t8.1
        }

        func read7() {
            sink(self.field)  // no flow
            self.store()
            sink(field)  // $ hasValueFlow=t8.1
        }

        func read8() {
            sink(self.field)  // no flow
            self.store()
            sink(self.field)  // $ hasValueFlow=t8.1
        }
    }
}

func trailingClosureFlow() {
    func invoke(completion: (String) -> Void) {
        completion(source("trailing.1"))
    }
    invoke {
        sink($0)  // $ hasValueFlow=trailing.1
    }
}

func multipleTrailingClosureFlow() {
    func invoke(first: (String) -> Void, second: (String) -> Void) {
        first(source("trailing.2"))
        second(source("trailing.3"))
    }
    invoke {
        sink($0)  // $ hasValueFlow=trailing.2
    } second: {
        sink($0)  // $ hasValueFlow=trailing.3
    }
}

func targetSpecificTrailingFlow() {
    func invoke(first: (String) -> Void, second: (String) -> Void = { _ in }) {
        first(source("target-specific.1"))
        second(source("target-specific.2"))
    }
    func invoke(first: (String) -> Void = { _ in }, third: (String) -> Void) {
        first(source("target-specific.3"))
        third(source("target-specific.4"))
    }
    invoke {
        sink($0)  // $ hasValueFlow=target-specific.1 hasValueFlow=target-specific.4
    }
}

func namedFunctionValueFlow() {
    func callback(_ value: String) {
        sink(value)  // $ hasValueFlow=function-value.1
    }
    let f = callback
    f(source("function-value.1"))
}

func namedFunctionValueLabelFlow() {
    func callback(value: String) {
        sink(value)  // $ hasValueFlow=function-value.2
    }
    let f: (String) -> Void = callback
    f(source("function-value.2"))
}

func namedFunctionModelCallbackFlow() {
    func callback(_ value: String) {
        sink(value)  // $ hasValueFlow=function-value.3
    }
    TestType.intoCallback(source("function-value.3"), callback)
}

func rejectedSignatureFlow() {
    func target(value: String) {
        sink(value)
    }
    target(source("rejected-signature.1"))
    target(unknown: source("rejected-signature.2"))
}

func defaultedPositionalFlow() {
    func target(_ first: String = "", _ second: String) {
        sink(first)
        sink(second)  // $ hasValueFlow=defaulted-positional.1
    }
    target(source("defaulted-positional.1"))
}

func repeatedLabelFlow() {
    func target(a x: String, a y: String) {
        sink(x)  // $ hasValueFlow=repeated-label.1
        sink(y)
    }
    target(a: source("repeated-label.1"), a: "safe")
}
