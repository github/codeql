import Security

// --- stubs ---

class NSObject
{
}

class UserDefaults : NSObject
{
    class var standard: UserDefaults {
        return UserDefaults()
    }

	func set(_ value: Any?, forKey defaultName: String) {}
}

func encrypt(_ data: String) -> String { return data }
func hash(data: inout String) { }

func getPassword() -> String { return "" }
func doSomething(password: String) { }

// --- tests ---

func test1(password: String, passwordHash : String, passwordRequired: Bool, userId: String) {
	let defaults = UserDefaults.standard

	defaults.set(password, forKey: "myKey") // $ Alert
	defaults.set(passwordHash, forKey: "myKey") // GOOD (not sensitive)
	defaults.set(passwordRequired, forKey: "passwordRequired") // $ SPURIOUS: Alert
	defaults.set(userId, forKey: "userId") // ID classification is excluded
}

class MyClass {
	var harmless = "abc"
	var password = "123"
}

func test3(x: String) {
	// alternative evidence of sensitivity...

	UserDefaults.standard.set(x, forKey: "myKey") // $ MISSING: Alert
	doSomething(password: x); // $ MISSING: Source
	UserDefaults.standard.set(x, forKey: "myKey") // $ MISSING: Alert

	let y = getPassword(); // $ Source
	UserDefaults.standard.set(y, forKey: "myKey") // $ Alert

	let z = MyClass()
	UserDefaults.standard.set(z.harmless, forKey: "myKey") // GOOD (not sensitive)
	UserDefaults.standard.set(z.password, forKey: "myKey") // $ Alert
}

func test4(passwd: String) {
	// sanitizers...

	var x = passwd; // $ Source
	var y = passwd; // $ Source
	var z = passwd; // $ Source

	UserDefaults.standard.set(x, forKey: "myKey") // $ Alert
	UserDefaults.standard.set(y, forKey: "myKey") // $ Alert
	UserDefaults.standard.set(z, forKey: "myKey") // $ Alert

	x = encrypt(x);
	hash(data: &y);
	z = "";

	UserDefaults.standard.set(x, forKey: "myKey") // $ SPURIOUS: Alert
	UserDefaults.standard.set(y, forKey: "myKey") // $ SPURIOUS: Alert
	UserDefaults.standard.set(z, forKey: "myKey") // GOOD (not sensitive)
}

struct MyOuter {
	struct MyInner {
		var value: String
	}

	var password: MyInner
	var harmless: MyInner
}

class InMemoryCache {
	func set(_ value: String, forKey key: String) {}
}

func test5(mo: MyOuter, cache: InMemoryCache, password: String, key: SecKey) {
	// storing sensitive data from nested structures
	UserDefaults.standard.set(mo.password.value, forKey: "myKey") // $ Alert
	UserDefaults.standard.set(mo.harmless.value, forKey: "myKey") // GOOD

	// storing sensitive data in an unrelated object (not UserDefaults)
	cache.set(password, forKey: "password") // $ SPURIOUS: Alert (the receiver is not a UserDefaults instance)

	// storing sensitive data from a modeled key
	let representation = SecKeyCopyExternalRepresentation(key, nil) // $ MISSING: Source
	UserDefaults.standard.set(representation, forKey: "myKey") // $ MISSING: Alert
}
