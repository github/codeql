class LeadingType {
    static func make() -> LeadingType { return LeadingType() }  // $ target=LeadingType.init
    static var shared: LeadingType { return LeadingType() }  // $ target=LeadingType.init
    var next: LeadingType { return self }
    func then() -> LeadingType { return self }
}

func takesLeadingType(_ l: LeadingType) {}

func leadingDot() {
    let a: LeadingType = .make()  // $ type=a:LeadingType target=LeadingType.make
    let b: LeadingType = .shared  // $ type=b:LeadingType accessor=LeadingType.shared
    let c: LeadingType = .make().next.then()  // $ type=c:LeadingType target=LeadingType.make accessor=LeadingType.next target=LeadingType.then
    takesLeadingType(.make())  // $ target=takesLeadingType target=LeadingType.make
}

enum LeadingColor {
    case red
    case custom(Int)
}

func leadingDotEnum() {
    let red: LeadingColor = .red  // $ field=LeadingColor.red
    let custom: LeadingColor = .custom(1)  // $ target=LeadingColor.custom
    let result: Result<LeadingColor> = .success(.red)  // $ target=Result.success field=LeadingColor.red
}

func leadingDotOptionalContext() {
    let a: LeadingType? = .make()  // $ MISSING: target=LeadingType.make -- contextual optional types are not unwrapped
}

class LeadingBox<T, U> {
    init(_ value: T) {}

    func getValue() -> T { fatalError() }  // $ target=fatalError
    func getOther() -> U { fatalError() }  // $ target=fatalError
}

class LeadingDerived<V>: LeadingBox<LeadingColor, V> {}

func leadingDotGenericInit() {
    let box: LeadingBox<Result<LeadingColor>, String> = .init(.success(.red))  // $ target=LeadingBox.init target=Result.success field=LeadingColor.red
    let payload = box.getValue()  // $ target=LeadingBox.getValue type=payload@Result<T>:LeadingColor
    let other = box.getOther()  // $ target=LeadingBox.getOther type=other:String

    let derived: LeadingDerived<Int> = .init(.red)  // $ target=LeadingBox.init field=LeadingColor.red
    let inherited = derived.getOther()  // $ target=LeadingBox.getOther type=inherited:Int
}
