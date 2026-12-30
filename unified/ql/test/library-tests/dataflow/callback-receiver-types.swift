import Foundation

func source<T>(_ label: String, returning value: T) -> T { return value }

func testOptionalCallbacks() {
    let optional = Optional.some(source("optional.input"))
    let mapped = optional.map { value in
        sink(value)  // $ hasValueFlow=optional.input
        return value
    }
    sink(mapped!)  // $ hasValueFlow=optional.input

    let flattened = optional.flatMap { value in
        sink(value)  // $ hasValueFlow=optional.input
        return Optional.some(value)
    }
    sink(flattened!)  // $ hasValueFlow=optional.input
}

func testDataCallbackConversions() {
    let bytes = Data(source("data.conversion", returning: [UInt8(0)]))
    sink(bytes)  // $ hasTaintFlow=data.conversion

    let mapped = bytes.map { $0 }
    let compacted = bytes.compactMap { Optional.some($0) }
    let flattened = bytes.flatMap { [$0] }
    for byte in mapped {
        sink(byte)  // $ hasTaintFlow=data.conversion
    }
    for byte in compacted {
        sink(byte)  // $ hasTaintFlow=data.conversion
    }
    for byte in flattened {
        sink(byte)  // $ hasTaintFlow=data.conversion
    }
    sink(Data(mapped))  // $ hasTaintFlow=data.conversion
    sink(Data(compacted))  // $ hasTaintFlow=data.conversion
    sink(Data(flattened))  // $ hasTaintFlow=data.conversion

    sink(Data(bytes.map { _ in UInt8(0) }))
}

func testStringCallbackConversion() {
    let characters = source("string.conversion", returning: [Character("a")])
    sink(String(characters))  // $ hasTaintFlow=string.conversion
    let mapped = characters.map { $0 }
    for character in mapped {
        sink(character)  // $ hasTaintFlow=string.conversion
    }
    sink(String(mapped))  // $ hasTaintFlow=string.conversion
    sink(String([source("string.element", returning: Character("a"))]))  // $ hasTaintFlow=string.element
}

func testOptionalModelOnArray() {
    let mapped = ["safe"].map { _ in source("map.array.output") }
    // Method models do not check receiver types, so Optional.map also treats
    // the callback's return as the whole array instead of just an element.
    sink(mapped)  // $ SPURIOUS: hasValueFlow=map.array.output
}
