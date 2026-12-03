class OptionalChainBox {
    var value: String = ""
    var next: OptionalChainBox?

    func getValue() -> String {
        return value
    }
}

struct OptionalChainValue {
    var stored: String
    var computed: String {
        get { stored }
        set { stored = newValue }
    }
}

class OptionalChainContainer {
    private var storedValue: OptionalChainValue? = nil

    var optionalValue: OptionalChainValue? {
        get { storedValue }
        set { storedValue = newValue }
    }
}

func testOptionalChaining() {
    let box: OptionalChainBox? = Optional.some(OptionalChainBox())
    box?.value = source("optional.field")
    sink(box?.value)  // $ hasValueFlow=optional.field
    sink(box?.getValue())  // $ hasValueFlow=optional.field
}

func testOptionalValueTypeSetterWriteBack() {
    let container = OptionalChainContainer()
    container.optionalValue = Optional.some(OptionalChainValue(stored: ""))
    container.optionalValue?.computed = source("optional.writeback")
    sink(container.optionalValue?.stored)  // $ hasValueFlow=optional.writeback
}

func testRepeatedOptionalChaining() {
    let outer: OptionalChainBox? = Optional.some(OptionalChainBox())
    outer?.next = Optional.some(OptionalChainBox())
    outer?.next?.value = source("optional.chain")
    sink(outer?.next?.value)  // $ hasValueFlow=optional.chain
}

func testOptionalSubscript() {
    let values = Optional.some([source("optional.subscript")])
    sink(values?[0])  // $ hasValueFlow=optional.subscript
}
