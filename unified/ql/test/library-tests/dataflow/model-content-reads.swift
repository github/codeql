protocol Sequence {}
protocol BidirectionalCollection {}
protocol MutableCollection {}
protocol RangeReplaceableCollection {}
protocol StringProtocol {}
protocol ContiguousBytes {}
struct ContiguousArray {}
struct Data {}

func testStringContentReads() {
    sink(String.decodeCString(source("decodeCString"), as: UTF8.self).0)  // $ hasTaintFlow=decodeCString
    sink(String(validatingUTF8: source("validatingUTF8")))  // $ hasTaintFlow=validatingUTF8
    sink(String(platformString: source("platformString")))  // $ hasTaintFlow=platformString
    sink(String(cString: source("cStringEncoding"), encoding: .utf8))  // $ hasTaintFlow=cStringEncoding
    sink(String(utf8String: source("utf8String")))  // $ hasTaintFlow=utf8String
    sink(String(validatingPlatformString: source("validatingPlatformString")))  // $ hasTaintFlow=validatingPlatformString
    sink(StringProtocol(cString: source("cString")))  // $ hasTaintFlow=cString

    sink(String(platformString: [source("platformStringElement")]))  // $ hasTaintFlow=platformStringElement
    sink(String(platformString: ["safe"]))
}

func testJoinedContentReads() {
    let sequence = source("joined") as! Sequence
    sink(sequence.joined())  // $ hasTaintFlow=joined

    let separated = source("joinedReceiver") as! Sequence
    sink(separated.joined(separator: "safe"))  // $ hasTaintFlow=joinedReceiver
    let safe: Sequence = ["safe"]
    sink(safe.joined(separator: source("joinedSeparator")))  // $ hasTaintFlow=joinedSeparator
    sink(safe.joined(separator: "safe"))

    let bidirectional = source("bidirectionalJoined") as! BidirectionalCollection
    sink(bidirectional.joined())  // $ hasTaintFlow=bidirectionalJoined
    let safeBidirectional: BidirectionalCollection = ["safe"]
    sink(safeBidirectional.joined(separator: source("bidirectionalSeparator")))  // $ hasTaintFlow=bidirectionalSeparator
}

func testCollectionInitializerContentRead() {
    let collection = RangeReplaceableCollection(source("collectionInit"))
    sink(collection[0])  // $ hasTaintFlow=collectionInit
    let elements = RangeReplaceableCollection([source("collectionInitElement")])
    sink(elements[0])  // $ hasValueFlow=collectionInitElement
}

func testSequenceBufferContentRead() {
    let sequence = source("sequenceBuffer") as! Sequence
    sequence.withContiguousStorageIfAvailable { (buffer: [String]) in
        sink(buffer[0])  // $ hasTaintFlow=sequenceBuffer
    }
}

func testContiguousArrayContentReads() {
    var array = source("contiguousArray") as! ContiguousArray
    array.withUnsafeMutableBufferPointer { (buffer: [String]) in
        sink(buffer[0])  // $ hasTaintFlow=contiguousArray
    }
    array.withUnsafeBufferPointer { (buffer: [String]) in
        sink(buffer[0])  // $ hasTaintFlow=contiguousArray
    }
    (source("contiguousArrayBytes") as! ContiguousArray).withUnsafeMutableBytes { (buffer: [String]) in
        sink(buffer[0])  // $ MISSING: hasTaintFlow=contiguousArrayBytes
    }
}

func testArrayContentReads() {
    var array = source("array") as! [String]
    array.withUnsafeMutableBufferPointer { (buffer: [String]) in
        sink(buffer[0])  // $ hasTaintFlow=array
    }
    array.withUnsafeBufferPointer { (buffer: [String]) in
        sink(buffer[0])  // $ hasTaintFlow=array
    }
    array.withUnsafeBytes { (buffer: [String]) in
        sink(buffer[0])  // $ hasTaintFlow=array
    }
    (source("arrayBytes") as! [String]).withUnsafeMutableBytes { (buffer: [String]) in
        sink(buffer[0])  // $ MISSING: hasTaintFlow=arrayBytes
    }
}

func testMutableCollectionContentRead() {
    var collection = source("mutableCollection") as! MutableCollection
    collection.withContiguousMutableStorageIfAvailable { (buffer: [String]) in
        sink(buffer[0])  // $ hasTaintFlow=mutableCollection
    }
}

func testDataContentRead() {
    (source("dataBuffer") as! Data).withUnsafeMutableBytes { (buffer: [String]) in
        sink(buffer[0])  // $ MISSING: hasTaintFlow=dataBuffer
    }
}

func testContiguousBytesContentRead() {
    let data = source("contiguousBytes") as! ContiguousBytes
    data.withUnsafeBytes { (buffer: [String]) in
        sink(buffer[0])  // $ hasTaintFlow=contiguousBytes
    }
}

func testStringInitializerOptionalContent() {
    sink(String(source("stringInit")))  // $ hasTaintFlow=stringInit
    sink(String(from: source("stringDecoder")))  // $ hasTaintFlow=stringDecoder
}
