
// --- stubs ---

class NSObject
{
}

class NSUbiquitousKeyValueStore : NSObject
{
    class var `default`: NSUbiquitousKeyValueStore {
        return NSUbiquitousKeyValueStore()
    }

	func set(_ anObject: Any?, forKey aKey: String) {}
}

func encrypt(_ data: String) -> String { return data }
func hash(data: inout String) { }

func getPassword() -> String { return "" }
func doSomething(password: String) { }

// --- tests ---

func test1(password: String, passwordHash : String) {
	let store = NSUbiquitousKeyValueStore.default

	store.set(password, forKey: "myKey") // $ Alert
	store.set(passwordHash, forKey: "myKey") // GOOD (not sensitive)
}

class MyClass {
	var harmless = "abc"
	var password = "123"
}

func test3(x: String) {
	// alternative evidence of sensitivity...

	NSUbiquitousKeyValueStore.default.set(x, forKey: "myKey") // $ MISSING: Alert
	doSomething(password: x); // $ MISSING: Source
	NSUbiquitousKeyValueStore.default.set(x, forKey: "myKey") // $ MISSING: Alert

	let y = getPassword(); // $ Source
	NSUbiquitousKeyValueStore.default.set(y, forKey: "myKey") // $ Alert

	let z = MyClass()
	NSUbiquitousKeyValueStore.default.set(z.harmless, forKey: "myKey") // GOOD (not sensitive)
	NSUbiquitousKeyValueStore.default.set(z.password, forKey: "myKey") // $ Alert
}

func test4(passwd: String) {
	// sanitizers...

	var x = passwd; // $ Source
	var y = passwd; // $ Source
	var z = passwd; // $ Source

	NSUbiquitousKeyValueStore.default.set(x, forKey: "myKey") // $ Alert
	NSUbiquitousKeyValueStore.default.set(y, forKey: "myKey") // $ Alert
	NSUbiquitousKeyValueStore.default.set(z, forKey: "myKey") // $ Alert

	x = encrypt(x);
	hash(data: &y);
	z = "";

	NSUbiquitousKeyValueStore.default.set(x, forKey: "myKey") // $ SPURIOUS: Alert
	NSUbiquitousKeyValueStore.default.set(y, forKey: "myKey") // $ SPURIOUS: Alert
	NSUbiquitousKeyValueStore.default.set(z, forKey: "myKey") // GOOD (not sensitive)
}
