class OptionalChainBox {
    var value: String = ""
    var next: OptionalChainBox?

    func getValue() -> String {
        return value
    }
}

func testOptionalChaining() {
    let box: OptionalChainBox? = Optional.some(OptionalChainBox())
    box?.value = source("optional.field")
    sink(box?.value)  // $ hasValueFlow=optional.field
    sink(box?.getValue())  // $ hasValueFlow=optional.field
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
