func testMap() {
    let values = [source("map.input")]
    let mapped = values.map { value in
        sink(value)  // $ MISSING: hasValueFlow=map.input
        return value
    }
    for value in mapped {
        sink(value)  // $ MISSING: hasValueFlow=map.input
    }

    let transformed = values.map { value in value + "suffix" }
    for value in transformed {
        sink(value)  // $ MISSING: hasTaintFlow=map.input
    }

    let generated = ["safe"].map { _ in source("map.output") }
    for value in generated {
        sink(value)  // $ MISSING: hasValueFlow=map.output
    }

    let sanitized = values.map { _ in "safe" }
    sink(sanitized)
    for value in sanitized {
        sink(value)
    }
}

func testFlatMap() {
    let values = [source("flatMap.input")]
    let mapped = values.flatMap { value in
        sink(value)  // $ MISSING: hasValueFlow=flatMap.input
        return [value]
    }
    for value in mapped {
        sink(value)  // $ hasValueFlow=flatMap.input
    }

    let generated = ["safe"].flatMap { _ in [source("flatMap.output")] }
    for value in generated {
        sink(value)  // $ MISSING: hasValueFlow=flatMap.output
    }

    let sanitized = values.flatMap { _ in ["safe"] }
    sink(sanitized)
    for value in sanitized {
        sink(value)  // $ SPURIOUS: hasValueFlow=flatMap.input
    }
}

func testCompactMap() {
    let values = [source("compactMap.input")]
    let mapped = values.compactMap { value in
        sink(value)  // $ MISSING: hasValueFlow=compactMap.input
        return Optional.some(value)
    }
    for value in mapped {
        sink(value)  // $ MISSING: hasValueFlow=compactMap.input
    }

    let generated = ["safe"].compactMap { _ in Optional.some(source("compactMap.output")) }
    for value in generated {
        sink(value)  // $ MISSING: hasValueFlow=compactMap.output
    }

    let sanitized = values.compactMap { _ in Optional.some("safe") }
    sink(sanitized)
    for value in sanitized {
        sink(value)
    }
}

func testDataCallbacks() {
    let data = Data(source("data.input"))
    let mapped = data.map { byte in
        sink(byte)  // $ MISSING: hasTaintFlow=data.input
        return "safe"
    }
    sink(mapped)  // $ SPURIOUS: hasTaintFlow=data.input

    let flattened = data.flatMap { byte in
        sink(byte)  // $ MISSING: hasTaintFlow=data.input
        return ["safe"]
    }
    sink(flattened)  // $ SPURIOUS: hasTaintFlow=data.input

    let compacted = data.compactMap { byte in
        sink(byte)  // $ MISSING: hasTaintFlow=data.input
        return Optional.some("safe")
    }
    sink(compacted)  // $ SPURIOUS: hasTaintFlow=data.input
}
