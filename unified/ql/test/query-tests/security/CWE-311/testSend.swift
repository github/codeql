
// --- stubs ---

struct Data {
    init<S>(_ elements: S) {}
}

class NWConnection {
	enum SendCompletion {
		case idempotent
	}

	class ContentContext {
        static let defaultMessage = ContentContext()
    }

	func send(content: Data?, contentContext: NWConnection.ContentContext = .defaultMessage, isComplete: Bool = true, completion: NWConnection.SendCompletion) { }
	func send<Content>(content: Content?, contentContext: NWConnection.ContentContext = .defaultMessage, isComplete: Bool = true, completion: NWConnection.SendCompletion) { }
}

// --- tests ---

func test1(passwordPlain : String, passwordHash : String) {
	let nw = NWConnection()

	// ...

	nw.send(content: "123456", completion: .idempotent) // GOOD (not sensitive)
	nw.send(content: passwordPlain, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	nw.send(content: passwordHash, completion: .idempotent) // GOOD (not sensitive)

	let data1 = Data("123456")
	let data2 = Data(passwordPlain) // $ Source[unified/swift/cleartext-transmission]
	let data3 = Data(passwordHash)

	nw.send(content: data1, completion: .idempotent) // GOOD (not sensitive)
	nw.send(content: data2, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	nw.send(content: data3, completion: .idempotent) // GOOD (not sensitive)
}

func pad(_ data: String) -> String { return data }
func aes_crypt(_ data: String) -> String { return data }

struct MyStruct {
	var mobileNumber: String
	var mobileUrl: String
	var mobilePlayer: String
	var passwordFeatureEnabled: Bool
	var Telephone: String
	var birth_day: String
	var CarePlanID: String
	var BankCardNo: String
	var MyCreditRating: String
	var OneTimeCode: String

	struct Value {
		var value: String
	}
	var TelephoneValue: Value
	var HarmlessValue: Value
}

func test2(password : String, license_key: String, ms: MyStruct, connection : NWConnection) {
	let str1 = password // $ Source[unified/swift/cleartext-transmission]
	let str2 = password + " " // $ Source[unified/swift/cleartext-transmission]
	let str3 = pad(password) // $ Source[unified/swift/cleartext-transmission]
	let str4 = aes_crypt(password) // $ SPURIOUS: Source[unified/swift/cleartext-transmission]
	let str5 = pad(aes_crypt(password)) // $ SPURIOUS: Source[unified/swift/cleartext-transmission]
	let str6 = aes_crypt(pad(password)) // $ SPURIOUS: Source[unified/swift/cleartext-transmission]

	connection.send(content: str1, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	connection.send(content: str2, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	connection.send(content: str3, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	connection.send(content: str4, completion: .idempotent) // $ SPURIOUS: Alert[unified/swift/cleartext-transmission] (encrypted)
	connection.send(content: str5, completion: .idempotent) // $ SPURIOUS: Alert[unified/swift/cleartext-transmission] (encrypted)
	connection.send(content: str6, completion: .idempotent) // $ SPURIOUS: Alert[unified/swift/cleartext-transmission] (encrypted)
	connection.send(content: license_key, completion: .idempotent) // $ MISSING: Alert[unified/swift/cleartext-transmission]
	connection.send(content: ms.mobileNumber, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	connection.send(content: ms.mobileUrl, completion: .idempotent) // GOOD (not sensitive)
	connection.send(content: ms.mobilePlayer, completion: .idempotent) // GOOD (not sensitive)
	connection.send(content: ms.passwordFeatureEnabled, completion: .idempotent) // $ SPURIOUS: Alert[unified/swift/cleartext-transmission] (not sensitive)
	connection.send(content: ms.Telephone, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	connection.send(content: ms.birth_day, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	connection.send(content: ms.CarePlanID, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	connection.send(content: ms.BankCardNo, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	connection.send(content: ms.MyCreditRating, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	connection.send(content: ms.OneTimeCode, completion: .idempotent) // $ MISSING: Alert[unified/swift/cleartext-transmission]
	connection.send(content: ms.TelephoneValue.value, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	connection.send(content: ms.HarmlessValue.value, completion: .idempotent) // GOOD

	let str7 = ms.TelephoneValue.value // $ Source[unified/swift/cleartext-transmission]
	connection.send(content: str7, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
}

struct MyOuter {
	struct MyInner {
		var value: String
	}

	var password: MyInner
	var harmless: MyInner
}

func test3(mo : MyOuter, connection : NWConnection) {
	connection.send(content: mo.password.value, completion: .idempotent) // $ Alert[unified/swift/cleartext-transmission]
	connection.send(content: mo.harmless.value, completion: .idempotent) // GOOD
}
