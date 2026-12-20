class A {
    func ownMethod() {
        ownMethod()  // $ access=A.ownMethod
        extensionMethod1()  // $ access=A.extensionMethod1
        extensionMethod2()  // $ access=A.extensionMethod2
    }
}

extension A {  // $ access=A
    func extensionMethod1() {  // name=A.extensionMethod1
        ownMethod()  // $ access=A.ownMethod
        extensionMethod1()  // $ access=A.extensionMethod1
        extensionMethod2()  // $ access=A.extensionMethod2
    }
}

extension A {  // $ access=A
    func extensionMethod2() {  // name=A.extensionMethod2
        ownMethod()  // $ access=A.ownMethod
        extensionMethod1()  // $ access=A.extensionMethod1
        extensionMethod2()  // $ access=A.extensionMethod2
    }
}

class B {
}

extension B {  // $ access=B
    class C {  // name=B.C
        class D {}  // name=B.C.D
    }
}
extension B {  // $ access=B
    class Nested: C {  // $ access=B.C
        let x: D  // $ access=B.C.D
    }
}

// Protocol conformance through extension
protocol Base {
    func baseMethod()
    func baseMethodNoImpl()
    func baseMethodDefaultImpl()
}
extension Base {  // $ access=Base
    func baseMethodExt() {}  // name=BaseImpl.baseMethodExt
    func baseMethodDefaultImpl() {}  // name=BaseImpl.baseMethodDefaultImpl
}
class X {
    func xMethod() {
        baseMethod()  // $ access=X.baseMethod
        baseMethodNoImpl()  // $ access=Base.baseMethodNoImpl // with no visible implementation, just resolve to the signature
        baseMethodExt()  // $ access=BaseImpl.baseMethodExt

        // Static name binding may find multiple targets. Type inference should disambiguate.
        baseMethodDefaultImpl()  // $ access=Base.baseMethodDefaultImpl access=BaseImpl.baseMethodDefaultImpl
    }
}

extension X: Base {  // $ access=X access=Base
    func baseMethod() {}  // name=X.baseMethod
}

class Y {
    func yMethod() {
        baseMethod()  // $ access=Y.baseMethod
        baseMethodDefaultImpl()  // $ access=Y.baseMethodDefaultImpl
    }
}
extension Y: Base {  // $ access=Y access=Base
    func baseMethod() {}  // name=Y.baseMethod
    func baseMethodDefaultImpl() {}  // name=Y.baseMethodDefaultImpl
}

// Type parameters of the extended type should be in scope in the extension.
class GenericExtensionTarget<ExtensionTypeParameter> {}
extension GenericExtensionTarget {  // $ access=GenericExtensionTarget
    func useTypeParameter(_: ExtensionTypeParameter) {}  // $ access=ExtensionTypeParameter
}

struct ExtensionAlias<let Count: Int, Element> {}  // $ access=Int
extension ExtensionAlias {  // $ access=ExtensionAlias
    public typealias Element = Element  // $ access=Element
    func useOwnAliasName(_: Element) {}  // $ MISSING: access=Element $ SPURIOUS: access=ExtensionAlias.Element
}
extension ExtensionAlias {  // $ access=ExtensionAlias
    public init(repeating value: Element) { fatalError() }  // $ MISSING: access=Element $ SPURIOUS: access=ExtensionAlias.Element
}
func useQualifiedAlias(_: ExtensionAlias<1, Int>.Element) {}  // $ access=ExtensionAlias access=Int access=ExtensionAlias.Element

class ShadowingBase {
    func f() {}
}

class ShadowingDerived: ShadowingBase {  // $ access=ShadowingBase
    override func f() {}
}

extension ShadowingDerived {  // $ access=ShadowingDerived
    func g() {
        f()  // $ access=ShadowingDerived.f
    }
}

extension ExtensionAlias {  // $ access=ExtensionAlias
    func useLocalAlias() {
        typealias Element = Int  // $ access=Int // name=LocalElement
        let _: Element = 0  // $ access=LocalElement
    }
}

protocol ItemProvider { associatedtype Item }
struct OtherElement { struct Item {} }
struct GenericBox<Element: ItemProvider> {}  // $ access=ItemProvider
extension GenericBox {  // $ access=GenericBox
    typealias Element = OtherElement  // $ access=OtherElement
}
extension GenericBox {  // $ access=GenericBox
    func useItem(_: Element.Item) {}  // $ MISSING: access=Element access=ItemProvider.Item $ SPURIOUS: access=GenericBox.Element access=OtherElement.Item
}

class Collision {}  // name=OuterCollision
struct GenericCollision<Collision> {}
extension GenericCollision {  // $ access=GenericCollision
    typealias Collision = Collision  // $ access=Collision
}
extension GenericCollision {  // $ access=GenericCollision
    func useCollision(_: Collision) {}  // $ MISSING: access=Collision $ SPURIOUS: access=GenericCollision.Collision
}

class NestedShadowingBase {
    struct Value { struct Leaf {} }
    typealias T = Value  // $ access=NestedShadowingBase.Value
    class func U() {}
}

struct NestedShadowingBox<T, U> {}
struct OuterValue { struct Leaf {} }
extension NestedShadowingBox {  // $ access=NestedShadowingBox
    typealias T = OuterValue  // $ access=OuterValue
}
extension NestedShadowingBox {  // $ access=NestedShadowingBox
    class Nested: NestedShadowingBase {  // $ access=NestedShadowingBase
        typealias Selected = T  // $ access=NestedShadowingBase.T
        func useSelected(_: Selected.Leaf) {}  // $ access=NestedShadowingBox.Nested.Selected access=NestedShadowingBase.Value.Leaf $ SPURIOUS: access=OuterValue.Leaf
        func useOuterParameter(_: U) {}  // $ MISSING: access=U $ SPURIOUS: access=NestedShadowingBase.U
    }
}

// A member declared in an extension shadows a protocol member inherited via the main declaration.
protocol InheritedViaMain {
    func foo()  // name=InheritedViaMain.foo
}
extension InheritedViaMain {  // $ access=InheritedViaMain
    func bar(x: Int) {}  // $ access=Int // name=InheritedViaMain.bar
}
struct ShadowViaMain: InheritedViaMain {  // $ access=InheritedViaMain
    func test() {
        foo()  // $ access=ShadowViaMain.foo $ SPURIOUS: access=InheritedViaMain.foo
        bar(x: 0)  // $ access=InheritedViaMain.bar $ SPURIOUS: access=ShadowViaMain.bar -- argument labels are not taken into account
        bar(y: 0)  // $ access=ShadowViaMain.bar $ SPURIOUS: access=InheritedViaMain.bar -- argument labels are not taken into account
    }
}
extension ShadowViaMain {  // $ access=ShadowViaMain
    func foo() {}  // name=ShadowViaMain.foo
    // Different argument label, so `InheritedViaMain.bar(x:)` is not shadowed.
    func bar(y: Int) {}  // $ access=Int // name=ShadowViaMain.bar
}

// A member declared in an extension shadows a protocol member inherited via another extension.
protocol InheritedViaExtension {
    func foo()  // name=InheritedViaExtension.foo
}
struct ShadowViaExtension {
    func test() {
        foo()  // $ access=ShadowViaExtension.foo $ SPURIOUS: access=InheritedViaExtension.foo
    }
}
extension ShadowViaExtension {  // $ access=ShadowViaExtension
    func foo() {}  // name=ShadowViaExtension.foo
}
extension ShadowViaExtension: InheritedViaExtension {}  // $ access=ShadowViaExtension access=InheritedViaExtension

// A member declared in the main declaration shadows a protocol member inherited via an extension.
protocol InheritedViaOtherExtension {
    func foo()  // name=InheritedViaOtherExtension.foo
}
struct ShadowInMain {
    func foo() {}  // name=ShadowInMain.foo
    func test() {
        foo()  // $ access=ShadowInMain.foo
    }
}
extension ShadowInMain: InheritedViaOtherExtension {}  // $ access=ShadowInMain access=InheritedViaOtherExtension
extension ShadowInMain {  // $ access=ShadowInMain
    func test2() {
        foo()  // $ access=ShadowInMain.foo $ SPURIOUS: access=InheritedViaOtherExtension.foo
    }
}

// A member declared in a protocol extension shadows a member of the parent protocol.
protocol ParentProtocol {
    func foo()  // name=ParentProtocol.foo
}
protocol ChildProtocol: ParentProtocol {}  // $ access=ParentProtocol
extension ChildProtocol {  // $ access=ChildProtocol
    func foo() {}  // name=ChildProtocol.foo
}
struct ShadowViaProtocolExtension: ChildProtocol {  // $ access=ChildProtocol
    func test() {
        foo()  // $ access=ChildProtocol.foo $ SPURIOUS: access=ParentProtocol.foo
    }
}

// A member declared in a `where`-constrained extension shadows an inherited member,
// even when the constraint does not hold.
protocol InheritedConstrained {}
extension InheritedConstrained {  // $ access=InheritedConstrained
    func foo() {}  // name=InheritedConstrained.foo
}
struct ShadowViaConstrainedExtension<T>: InheritedConstrained {  // $ access=InheritedConstrained
    func test() {
        foo()  // $ access=InheritedConstrained.foo $ SPURIOUS: access=ShadowViaConstrainedExtension.foo -- `where` clauses are not taken into account
    }
}
extension ShadowViaConstrainedExtension where T == Int {  // $ access=ShadowViaConstrainedExtension
    func foo() {}  // name=ShadowViaConstrainedExtension.foo
    func test2() {
        foo()  // $ access=ShadowViaConstrainedExtension.foo
    }
}
