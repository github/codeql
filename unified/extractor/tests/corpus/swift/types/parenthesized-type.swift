let value: (Int) = 1
let identity: (Int) -> Int = { $0 }
let stringify: ((Int)) -> (String) = { String($0) }
let throwing: (Int) throws(any Error) -> Int = { $0 }

typealias Labeled = (x: Int)
typealias Pair = (Int, String)
typealias Unit = ()

func opaque(_ value: (some Equatable)) {}
