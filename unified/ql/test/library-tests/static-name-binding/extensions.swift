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
    public typealias Element = Element  // $ MISSING: access=Element $ SPURIOUS: access=ExtensionAlias.Element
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
    func useItem(_: Element.Item) {}  // $ MISSING: access=Element $ SPURIOUS: access=GenericBox.Element access=OtherElement.Item
}

class Collision {}  // name=OuterCollision
struct GenericCollision<Collision> {}
extension GenericCollision {  // $ access=GenericCollision
    typealias Collision = Collision  // $ MISSING: access=Collision $ SPURIOUS: access=GenericCollision.Collision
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
