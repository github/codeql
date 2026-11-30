
// --- stubs ---

// These stubs roughly follows the same structure as classes from CryptoSwift
enum PKCS5 { }

enum Variant { case md5, sha1, sha2, sha3 }

extension PKCS5 {
  struct PBKDF1 {
	init(password: Array<UInt8>, salt: Array<UInt8>, variant: Variant = .sha1, iterations: Int = 4096, keyLength: Int? = nil) { }
  }

  struct PBKDF2 {
	init(password: Array<UInt8>, salt: Array<UInt8>, iterations: Int = 4096, keyLength: Int? = nil, variant: Variant = .sha2) { }
  }
}

struct HKDF {
	init(password: Array<UInt8>, salt: Array<UInt8>? = nil, info: Array<UInt8>? = nil, keyLength: Int? = nil, variant: Variant = .sha2) { }
}

final class Scrypt {
	init(password: Array<UInt8>, salt: Array<UInt8>, dkLen: Int, N: Int, r: Int, p: Int) { }
}

class AES {
	init(key: Array<UInt8>, blockMode: BlockMode, padding: Padding) { }
	init(key: Array<UInt8>, blockMode: BlockMode) { }
	init(key: String, iv: String) { }
	init(key: String, iv: String, padding: Padding) { }
}

class Blowfish {
	init(key: Array<UInt8>, blockMode: BlockMode, padding: Padding) { }
	init(key: Array<UInt8>, blockMode: BlockMode) { }
	init(key: String, iv: String) { }
	init(key: String, iv: String, padding: Padding) { }
}

class ChaCha20 {
	init(key: Array<UInt8>, iv: Array<UInt8>) { }
	init(key: String, iv: String) { }
}

class Rabbit {
	init(key: Array<UInt8>) { }
	init(key: String) { }
	init(key: Array<UInt8>, iv: Array<UInt8>) { }
	init(key: String, iv: String) { }
}

protocol BlockMode { }

struct CBC: BlockMode {
	init(iv: Array<UInt8>) { }
}

struct CFB: BlockMode {
	enum SegmentSize: Int {
		case cfb8 = 1
		case cfb128 = 16
	}

	init(iv: Array<UInt8>, segmentSize: SegmentSize = .cfb128) { }
}

final class GCM: BlockMode {
	enum Mode { case combined, detached }
	init(iv: Array<UInt8>, additionalAuthenticatedData: Array<UInt8>? = nil, tagLength: Int = 16, mode: Mode = .detached) { }
	convenience init(iv: Array<UInt8>, authenticationTag: Array<UInt8>, additionalAuthenticatedData: Array<UInt8>? = nil, mode: Mode = .detached) {
		self.init(iv: iv, additionalAuthenticatedData: additionalAuthenticatedData, tagLength: authenticationTag.count, mode: mode) // $ MISSING: Alert
	}
}

struct OFB: BlockMode {
	init(iv: Array<UInt8>) { }
}

struct PCBC: BlockMode {
	init(iv: Array<UInt8>) { }
}

typealias StreamMode = BlockMode

struct CCM: StreamMode {
	init(iv: Array<UInt8>, tagLength: Int, messageLength: Int, additionalAuthenticatedData: Array<UInt8>? = nil) { }
	init(iv: Array<UInt8>, tagLength: Int, messageLength: Int, authenticationTag: Array<UInt8>, additionalAuthenticatedData: Array<UInt8>? = nil) { }
}

struct CTR: StreamMode {
	init(iv: Array<UInt8>, counter: Int = 0) { }
}

protocol PaddingProtocol { }

enum Padding: PaddingProtocol {
	case noPadding, zeroPadding, pkcs7, pkcs5, eme_pkcs1v15, emsa_pkcs1v15, iso78164, iso10126
}

// Helper functions
func getConstantString() -> String {
  "this string is constant" // $ MISSING: Source
}

func getConstantArray() -> Array<UInt8> {
	[UInt8](getConstantString().utf8)
}

func getRandomArray() -> Array<UInt8> {
	(0..<10).map({ _ in UInt8.random(in: 0...UInt8.max) })
}

// --- tests ---

func testSalts() {
	let constantSalt: Array<UInt8> = [0x2a, 0x3a, 0x80, 0x05, 0xaf, 0x46, 0x58, 0x2d, 0x66, 0x52, 0x10, 0xae, 0x86, 0xd3, 0x8e, 0x8f] // $ Source
	let constantStringSalt = getConstantArray()
	let randomSalt = getRandomArray()
	let randomArray = getRandomArray()
	let variant = Variant.sha2
	let iterations = 120120

	// HKDF test cases
	let hkdfb1 = HKDF(password: randomArray, salt: constantSalt, info: randomArray, keyLength: 0, variant: variant) // $ Alert
	let hkdfb2 = HKDF(password: randomArray, salt: constantStringSalt, info: randomArray, keyLength: 0, variant: variant) // $ MISSING: Alert
	let hkdfg1 = HKDF(password: randomArray, salt: randomSalt, info: randomArray, keyLength: 0, variant: variant) // GOOD

	// PBKDF1 test cases
	let pbkdf1b1 = PKCS5.PBKDF1(password: randomArray, salt: constantSalt, iterations: iterations, keyLength: 0) // $ Alert
	let pbkdf1b2 = PKCS5.PBKDF1(password: randomArray, salt: constantStringSalt, iterations: iterations, keyLength: 0) // $ MISSING: Alert
	let pbkdf1g1 = PKCS5.PBKDF1(password: randomArray, salt: randomSalt, iterations: iterations, keyLength: 0) // GOOD


	// PBKDF2 test cases
	let pbkdf2b1 = PKCS5.PBKDF2(password: randomArray, salt: constantSalt, iterations: iterations, keyLength: 0) // $ Alert
	let pbkdf2b2 = PKCS5.PBKDF2(password: randomArray, salt: constantStringSalt, iterations: iterations, keyLength: 0) // $ MISSING: Alert
	let pbkdf2g1 = PKCS5.PBKDF2(password: randomArray, salt: randomSalt, iterations: iterations, keyLength: 0) // GOOD

	// Scrypt test cases
	let scryptb1 = Scrypt(password: randomArray, salt: constantSalt, dkLen: 64, N: 16384, r: 8, p: 1) // $ Alert
	let scryptb2 = Scrypt(password: randomArray, salt: constantStringSalt, dkLen: 64, N: 16384, r: 8, p: 1) // $ MISSING: Alert
	let scryptg1 = Scrypt(password: randomArray, salt: randomSalt, dkLen: 64, N: 16384, r: 8, p: 1) // GOOD
}

func testIvs() {
	let constIv: Array<UInt8> = [0x2a, 0x3a, 0x80, 0x05, 0xaf, 0x46, 0x58, 0x2d, 0x66, 0x52, 0x10, 0xae, 0x86, 0xd3, 0x8e, 0x8f] // $ MISSING: Source
	let constIv2 = getConstantArray()
	let constIvString = getConstantString()

	let randomArray = getRandomArray()
	let randomIv = getRandomArray()
	let randomIvString = String(cString: getRandomArray())

	let padding = Padding.noPadding
	let key = getRandomArray()
	let keyString = String(cString: key)

	// AES test cases
	let ab1 = AES(key: keyString, iv: constIvString) // $ MISSING: Alert
	let ab2 = AES(key: keyString, iv: constIvString, padding: padding) // $ MISSING: Alert
	let ag1 = AES(key: keyString, iv: randomIvString) // GOOD
	let ag2 = AES(key: keyString, iv: randomIvString, padding: padding) // GOOD

	// ChaCha20 test cases
	let cb1 = ChaCha20(key: keyString, iv: constIvString) // $ MISSING: Alert
	let cg1 = ChaCha20(key: keyString, iv: randomIvString) // GOOD

	// Blowfish test cases
	let bb1 = Blowfish(key: keyString, iv: constIvString) // $ MISSING: Alert
	let bb2 = Blowfish(key: keyString, iv: constIvString, padding: padding) // $ MISSING: Alert
	let bg1 = Blowfish(key: keyString, iv: randomIvString) // GOOD
	let bg2 = Blowfish(key: keyString, iv: randomIvString, padding: padding) // GOOD

	// Rabbit
	let rb1 = Rabbit(key: key, iv: constIv) // $ MISSING: Alert
	let rb2 = Rabbit(key: key, iv: constIv2) // $ MISSING: Alert
	let rb3 = Rabbit(key: keyString, iv: constIvString) // $ MISSING: Alert
	let rg1 = Rabbit(key: key, iv: randomIv) // GOOD
	let rg2 = Rabbit(key: keyString, iv: randomIvString) // GOOD

	// CBC
	let cbcb1 = CBC(iv: constIv) // $ MISSING: Alert
	let cbcg1 = CBC(iv: randomIv) // GOOD

	// CFB
	let cfbb1 = CFB(iv: constIv) // $ MISSING: Alert
	let cfbb2 = CFB(iv: constIv, segmentSize: CFB.SegmentSize.cfb8) // $ MISSING: Alert
	let cfbg1 = CFB(iv: randomIv) // GOOD
	let cfbg2 = CFB(iv: randomIv, segmentSize: CFB.SegmentSize.cfb8) // GOOD

	// GCM
	let cgmb1 = GCM(iv: constIv) // $ MISSING: Alert
	let cgmb2 = GCM(iv: constIv, additionalAuthenticatedData: randomArray, tagLength: 8, mode: GCM.Mode.combined) // $ MISSING: Alert
	let cgmb3 = GCM(iv: constIv, authenticationTag: randomArray, additionalAuthenticatedData: randomArray, mode: GCM.Mode.combined) // $ MISSING: Alert
	let cgmg1 = GCM(iv: randomIv) // GOOD
	let cgmg2 = GCM(iv: randomIv, additionalAuthenticatedData: randomArray, tagLength: 8, mode: GCM.Mode.combined) // GOOD
	let cgmg3 = GCM(iv: randomIv, authenticationTag: randomArray, additionalAuthenticatedData: randomArray, mode: GCM.Mode.combined) // GOOD

	// OFB
	let ofbb1 = OFB(iv: constIv) // $ MISSING: Alert
	let ofbg1 = OFB(iv: randomIv) // GOOD

	// PCBC
	let pcbcb1 = PCBC(iv: constIv) // $ MISSING: Alert
	let pcbcg1 = PCBC(iv: randomIv) // GOOD

	// CCM
	let ccmb1 = CCM(iv: constIv, tagLength: 0, messageLength: 0, additionalAuthenticatedData: randomArray) // $ MISSING: Alert
	let ccmb2 = CCM(iv: constIv, tagLength: 0, messageLength: 0, authenticationTag: randomArray, additionalAuthenticatedData: randomArray) // $ MISSING: Alert
	let ccmg1 = CCM(iv: randomIv, tagLength: 0, messageLength: 0, additionalAuthenticatedData: randomArray) // GOOD
	let ccmg2 = CCM(iv: randomIv, tagLength: 0, messageLength: 0, authenticationTag: randomArray, additionalAuthenticatedData: randomArray) // GOOD

	// CTR
	let ctrb1 = CTR(iv: constIv) // $ MISSING: Alert
	let ctrb2 = CTR(iv: constIv, counter: 0) // $ MISSING: Alert
	let ctrg1 = CTR(iv: randomIv) // GOOD
	let ctrg2 = CTR(iv: randomIv, counter: 0) // GOOD
}

// Copy of the .qhelp example queries/security/CWE-798/HardcodedCryptographicValue.swift

func encrypt(choice: Int) throws {
	// ...

	let badSalt: Array<UInt8> = [0x2a, 0x3a, 0x80, 0x05] // $ Source
	let goodSalt = (0..<16).map({ _ in UInt8.random(in: 0...UInt8.max) })
	let randomArray = (0..<10).map({ _ in UInt8.random(in: 0...UInt8.max) })

	switch choice {
	// BAD: Using constant salts for hashing
	case 0:
		_ = try HKDF(password: randomArray, salt: badSalt, info: randomArray, keyLength: 32, variant: Variant.sha2) // $ Alert
	case 1:
		_ = try PKCS5.PBKDF2(password: randomArray, salt: badSalt, iterations: 120120, keyLength: 32) // $ Alert
	case 2:
		_ = try Scrypt(password: randomArray, salt: badSalt, dkLen: 64, N: 16384, r: 8, p: 1) // $ Alert

	// GOOD: Using randomly generated salts for hashing
	case 3:
		_ = try HKDF(password: randomArray, salt: goodSalt, info: randomArray, keyLength: 32, variant: Variant.sha2)
	case 4:
		_ = try PKCS5.PBKDF2(password: randomArray, salt: goodSalt, iterations: 120120, keyLength: 32)
	default:
		_ = try Scrypt(password: randomArray, salt: goodSalt, dkLen: 64, N: 16384, r: 8, p: 1)
	}

	// ...
}
