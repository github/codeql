// (no stubs)

class MyManagedObjectUnqualified : NSManagedObject {
	@NSManaged public var myValue: Int
}

class MyManagedObjectQualified: CoreData.NSManagedObject {
	@NSManaged public var myValue: Int
}

class MyManagedObjectIndirect: MyManagedObjectQualified {
}

class MyManagedObjectUnrelated: Other.NSManagedObject { // this is not a CoreData.NSManagedObject
	@NSManaged public var myValue: Int
}

enum MyManagedObjectContainer {
	class NSManagedObject { // shadows CoreData.NSManagedObject but isn't one
		init() { }
	}

	class Child: NSManagedObject {
		@NSManaged public var myValue: Int
	}
}

func test1(baseObj : NSManagedObject,
           direct1: MyManagedObjectUnqualified,
           direct2: MyManagedObjectQualified,
           indirect1: MyManagedObjectIndirect,
           unrelated: MyManagedObjectUnrelated,
           container: MyManagedObjectContainer,
           contained: MyManagedObjectContainer.Child,
           myBankAccountNumber : Int) {
	baseObj.setValue(myBankAccountNumber, forKey: "myKey") // $ MISSING: Alert[unified/swift/cleartext-storage-database]
	baseObj.setPrimitiveValue(myBankAccountNumber, forKey: "myKey") // $ MISSING: Alert[unified/swift/cleartext-storage-database]
	direct1.setValue(myBankAccountNumber, forKey: "myKey") // $ MISSING: Alert[unified/swift/cleartext-storage-database]
	direct1.setPrimitiveValue(myBankAccountNumber, forKey: "myKey") // $ MISSING: Alert[unified/swift/cleartext-storage-database]

	direct1.myValue = myBankAccountNumber // $ Alert[unified/swift/cleartext-storage-database]
	direct2.myValue = myBankAccountNumber // $ Alert[unified/swift/cleartext-storage-database]
	indirect1.myValue = myBankAccountNumber // $ Alert[unified/swift/cleartext-storage-database]
	unrelated.myValue = myBankAccountNumber // $ SPURIOUS: Alert[unified/swift/cleartext-storage-database]
	contained.myValue = myBankAccountNumber // $ SPURIOUS: Alert[unified/swift/cleartext-storage-database]
	MyManagedObjectContainer.Child().myValue = myBankAccountNumber // $ SPURIOUS: Alert[unified/swift/cleartext-storage-database]
}
