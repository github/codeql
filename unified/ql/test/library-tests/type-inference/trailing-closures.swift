func namedTrailing<T>(value: T, completion: (T) -> Void) {}

func testNamedTrailing() {
    namedTrailing(value: 42) { value in
        _ = value  // $ type=value:Int
    }  // $ target=namedTrailing
}

func defaultedTrailing(
    first: (Int) -> Void = { _ in },
    second: (String) -> Void = { _ in }
) {}

func testAmbiguousTrailing() {
    defaultedTrailing { value in
        _ = value  // $ type=value:Int $ MISSING: type=value:String
    }  // $ target=defaultedTrailing
}

func multipleTrailing(first: (Int) -> Void, second: (String) -> Void) {}

func testMultipleTrailing() {
    multipleTrailing { value in
        _ = value  // $ type=value:Int
    } second: { value in
        _ = value  // $ type=value:String
    }  // $ target=multipleTrailing
}

func skippedTrailing(count: Int = 0, completion: (String) -> Void) {}

func testSkippedTrailing() {
    skippedTrailing { value in
        _ = value  // $ MISSING: type=value:String
    }  // $ target=skippedTrailing
}

func trailingResult<T>(count: Int = 0, transform: () -> T) -> T {
    transform()  // $ target=Function.callAsFunction
}

func testTrailingResult() {
    let result = trailingResult {
        "result"
    }  // $ target=trailingResult
    _ = result  // $ MISSING: type=result:String
}
