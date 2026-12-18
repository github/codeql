//codeql-extractor-options: -module-name Crypto

// --- stubs ---

class Data
{
    init<S>(_ elements: S) {}
}

public protocol HashFunction {
    associatedtype Digest

    init()
    mutating func update(bufferPointer: UnsafeRawBufferPointer)
    func finalize() -> Digest
}

extension HashFunction {
    @inlinable
    public static func hash(bufferPointer: UnsafeRawBufferPointer) -> Digest {
        var hasher = Self()
        hasher.update(bufferPointer: bufferPointer)
        return hasher.finalize()
    }

    @inlinable
    public static func hash<D>(data: D) -> Self.Digest {
        var hasher = Self()
        hasher.update(data: data)
        return hasher.finalize()
    }

    @inlinable
    public mutating func update<D>(data: D) {
        // ...
    }
}

public struct SHA256: HashFunction {
    public typealias Digest = [UInt8]

    public init() {}
    public mutating func update(bufferPointer: UnsafeRawBufferPointer) {}
    public func finalize() -> Digest { return [] }
}

public struct SHA384: HashFunction {
    public typealias Digest = [UInt8]

    public init() {}
    public mutating func update(bufferPointer: UnsafeRawBufferPointer) {}
    public func finalize() -> Digest { return [] }
}

public struct SHA512: HashFunction {
    public typealias Digest = [UInt8]

    public init() {}
    public mutating func update(bufferPointer: UnsafeRawBufferPointer) {}
    public func finalize() -> Digest { return [] }
}

enum Insecure {
    public struct MD5: HashFunction {
        public typealias Digest = [UInt8]

        public init() {}
        public mutating func update(bufferPointer: UnsafeRawBufferPointer) {}
        public func finalize() -> Digest { return [] }
    }

    public struct SHA1: HashFunction {
        public typealias Digest = [UInt8]

        public init() {}
        public mutating func update(bufferPointer: UnsafeRawBufferPointer) {}
        public func finalize() -> Digest { return [] }
    }
}

// --- tests ---

func testHashMethods(passwd : UnsafeRawBufferPointer, cert: String, encrypted_passwd : String, account_no : String, credit_card_no : String) {
    var hash = Crypto.Insecure.MD5.hash(data: passwd) // $ Alert[unified/swift/weak-password-hashing]
    hash = Crypto.Insecure.MD5.hash(bufferPointer: passwd) // $ Alert[unified/swift/weak-password-hashing]
    hash = Crypto.Insecure.MD5.hash(data: cert) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash = Crypto.Insecure.MD5.hash(data: encrypted_passwd) // GOOD (not sensitive)
    hash = Crypto.Insecure.MD5.hash(data: account_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash = Crypto.Insecure.MD5.hash(data: credit_card_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]

    hash = Insecure.MD5.hash(data: passwd) // $ Alert[unified/swift/weak-password-hashing]
    hash = Insecure.MD5.hash(bufferPointer: passwd) // $ Alert[unified/swift/weak-password-hashing]
    hash = Insecure.MD5.hash(data: cert) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash = Insecure.MD5.hash(data: encrypted_passwd) // GOOD (not sensitive)
    hash = Insecure.MD5.hash(data: account_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash = Insecure.MD5.hash(data: credit_card_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]

    hash = Crypto.Insecure.SHA1.hash(data: passwd) // $ Alert[unified/swift/weak-password-hashing]
    hash = Crypto.Insecure.SHA1.hash(bufferPointer: passwd) // $ Alert[unified/swift/weak-password-hashing]
    hash = Crypto.Insecure.SHA1.hash(data: cert) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash = Crypto.Insecure.SHA1.hash(data: encrypted_passwd) // GOOD (not sensitive)
    hash = Crypto.Insecure.SHA1.hash(data: account_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash = Crypto.Insecure.SHA1.hash(data: credit_card_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]

    hash = Crypto.SHA256.hash(data: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash = Crypto.SHA256.hash(bufferPointer: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash = Crypto.SHA256.hash(data: cert) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD, computationally expensive hash not required
    hash = Crypto.SHA256.hash(data: encrypted_passwd) // GOOD, not sensitive
    hash = Crypto.SHA256.hash(data: account_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD, computationally expensive hash not required
    hash = Crypto.SHA256.hash(data: credit_card_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD, computationally expensive hash not required

    hash = Crypto.SHA384.hash(data: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash = Crypto.SHA384.hash(bufferPointer: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash = Crypto.SHA384.hash(data: cert) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD, computationally expensive hash not required
    hash = Crypto.SHA384.hash(data: encrypted_passwd) // GOOD, not sensitive
    hash = Crypto.SHA384.hash(data: account_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD, computationally expensive hash not required
    hash = Crypto.SHA384.hash(data: credit_card_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD, computationally expensive hash not required

    hash = Crypto.SHA512.hash(data: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash = Crypto.SHA512.hash(bufferPointer: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash = Crypto.SHA512.hash(data: cert) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD, computationally expensive hash not required
    hash = Crypto.SHA512.hash(data: encrypted_passwd) // GOOD, not sensitive
    hash = Crypto.SHA512.hash(data: account_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD, computationally expensive hash not required
    hash = Crypto.SHA512.hash(data: credit_card_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD, computationally expensive hash not required
}

func testMD5UpdateWithData(passwd : String, cert: String, encrypted_passwd : String, account_no : String, credit_card_no : String) {
    var hash = Crypto.Insecure.MD5()
    hash.update(data: passwd) // $ Alert[unified/swift/weak-password-hashing]
    hash.update(data: cert) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash.update(data: encrypted_passwd) // GOOD (not sensitive)
    hash.update(data: account_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash.update(data: credit_card_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]
}

func testSHA1UpdateWithData(passwd : String, cert: String, encrypted_passwd : String, account_no : String, credit_card_no : String) {
    var hash = Crypto.Insecure.SHA1()
    hash.update(data: passwd) // $ Alert[unified/swift/weak-password-hashing]
    hash.update(data: cert) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash.update(data: encrypted_passwd) // GOOD (not sensitive)
    hash.update(data: account_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash.update(data: credit_card_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]
}

func testSHA256UpdateWithData(passwd : String, cert: String, encrypted_passwd : String, account_no : String, credit_card_no : String) {
    var hash = Crypto.SHA256()
    hash.update(data: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash.update(data: cert) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(data: encrypted_passwd) // GOOD (not sensitive)
    hash.update(data: account_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(data: credit_card_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
}

func testSHA384UpdateWithData(passwd : String, cert: String, encrypted_passwd : String, account_no : String, credit_card_no : String) {
    var hash = Crypto.SHA384()
    hash.update(data: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash.update(data: cert) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(data: encrypted_passwd) // GOOD (not sensitive)
    hash.update(data: account_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(data: credit_card_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
}

func testSHA512UpdateWithData(passwd : String, cert: String, encrypted_passwd : String, account_no : String, credit_card_no : String) {
    var hash = Crypto.SHA512()
    hash.update(data: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash.update(data: cert) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(data: encrypted_passwd) // GOOD (not sensitive)
    hash.update(data: account_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(data: credit_card_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
}

func testMD5UpdateWithUnsafeRawBufferPointer(passwd : UnsafeRawBufferPointer, cert: UnsafeRawBufferPointer, encrypted_passwd : UnsafeRawBufferPointer, account_no : UnsafeRawBufferPointer, credit_card_no : UnsafeRawBufferPointer) {
    var hash = Crypto.Insecure.MD5()
    hash.update(bufferPointer: passwd) // $ Alert[unified/swift/weak-password-hashing]
    hash.update(bufferPointer: cert) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash.update(bufferPointer: encrypted_passwd) // GOOD (not sensitive)
    hash.update(bufferPointer: account_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash.update(bufferPointer: credit_card_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]
}

func testSHA1UpdateWithUnsafeRawBufferPointer(passwd : UnsafeRawBufferPointer, cert: UnsafeRawBufferPointer, encrypted_passwd : UnsafeRawBufferPointer, account_no : UnsafeRawBufferPointer, credit_card_no : UnsafeRawBufferPointer) {
    var hash = Crypto.Insecure.SHA1()
    hash.update(bufferPointer: passwd) // $ Alert[unified/swift/weak-password-hashing]
    hash.update(bufferPointer: cert) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash.update(bufferPointer: encrypted_passwd) // GOOD (not sensitive)
    hash.update(bufferPointer: account_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]
    hash.update(bufferPointer: credit_card_no) // $ Alert[unified/swift/weak-sensitive-data-hashing]
}

func testSHA256UpdateWithUnsafeRawBufferPointer(passwd : UnsafeRawBufferPointer, cert: UnsafeRawBufferPointer, encrypted_passwd : UnsafeRawBufferPointer, account_no : UnsafeRawBufferPointer, credit_card_no : UnsafeRawBufferPointer) {
    var hash = Crypto.SHA256()
    hash.update(bufferPointer: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash.update(bufferPointer: cert) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(bufferPointer: encrypted_passwd) // GOOD (not sensitive)
    hash.update(bufferPointer: account_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(bufferPointer: credit_card_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
}

func testSHA384UpdateWithUnsafeRawBufferPointer(passwd : UnsafeRawBufferPointer, cert: UnsafeRawBufferPointer, encrypted_passwd : UnsafeRawBufferPointer, account_no : UnsafeRawBufferPointer, credit_card_no : UnsafeRawBufferPointer) {
    var hash = Crypto.SHA384()
    hash.update(bufferPointer: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash.update(bufferPointer: cert) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(bufferPointer: encrypted_passwd) // GOOD (not sensitive)
    hash.update(bufferPointer: account_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(bufferPointer: credit_card_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
}

func testSHA512UpdateWithUnsafeRawBufferPointer(passwd : UnsafeRawBufferPointer, cert: UnsafeRawBufferPointer, encrypted_passwd : UnsafeRawBufferPointer, account_no : UnsafeRawBufferPointer, credit_card_no : UnsafeRawBufferPointer) {
    var hash = Crypto.SHA512()
    hash.update(bufferPointer: passwd) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
    hash.update(bufferPointer: cert) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(bufferPointer: encrypted_passwd) // GOOD (not sensitive)
    hash.update(bufferPointer: account_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
    hash.update(bufferPointer: credit_card_no) // $ SPURIOUS: Alert[unified/swift/weak-sensitive-data-hashing] // GOOD
}

func testBadPasswordHashingExample(passwordString: String) {
    // this is the "bad" example from the `.qhelp`
    let passwordData = Data(passwordString.utf8)
    let passwordHash = Crypto.SHA512.hash(data: passwordData) // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)

    // ...

    if Crypto.SHA512.hash(data: Data(passwordString.utf8)) == passwordHash { // $ Alert[unified/swift/weak-password-hashing] (not a computationally expensive hash)
	    // ...
    }
}

func testWithFlowAndMetatypes(cardNumber: String, passwordString: String) {
    let value1 = Data(cardNumber.utf8); // $ Source[unified/swift/weak-sensitive-data-hashing]
    let _digest1 = Insecure.MD5.hash(data: value1); // $ Alert[unified/swift/weak-sensitive-data-hashing]

    let value2 = Data(cardNumber.utf8); // $ Source[unified/swift/weak-sensitive-data-hashing]
    let hasher2 = Insecure.MD5.self; // metatype
    let _digest2 = hasher2.hash(data: value2); // $ Alert[unified/swift/weak-sensitive-data-hashing]

    let value3 = Data(cardNumber.utf8); // $ Source[unified/swift/weak-sensitive-data-hashing]
    let _digest3 = (Insecure.MD5.self).hash(data: value3); // $ Alert[unified/swift/weak-sensitive-data-hashing]

    let value4 = Data(cardNumber.utf8); // $ Source[unified/swift/weak-sensitive-data-hashing]
    testReceiver1(value: value4);

    let value5 = Data(cardNumber.utf8); // $ Source[unified/swift/weak-sensitive-data-hashing]
    testReceiver2(hasher: Insecure.MD5.self, value: value5);

    let value6 = Data(cardNumber.utf8); // $ Source[unified/swift/weak-sensitive-data-hashing]
    testReceiver3(hasher: Insecure.MD5.self, value: value6);

    let value7 = Data(passwordString.utf8); // $ Source[unified/swift/weak-password-hashing]
    let hasher7 = SHA256.self; // metatype
    let _digest7 = hasher7.hash(data: value7); // $ Alert[unified/swift/weak-password-hashing]
}

func testReceiver1(value: Data) {
    let _digest = Insecure.MD5.hash(data: value); // $ Alert[unified/swift/weak-sensitive-data-hashing]
}

func testReceiver2(hasher: Insecure.MD5.Type, value: Data) {
    let _digest = hasher.hash(data: value); // $ Alert[unified/swift/weak-sensitive-data-hashing]
}

func testReceiver3<H: HashFunction>(hasher: H.Type, value: Data) {
    let _digest = hasher.hash(data: value); // $ Alert[unified/swift/weak-sensitive-data-hashing]
}
