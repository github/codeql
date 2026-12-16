enum GenericEnum<T> {
    case novalue
    case value(T)  // $ access=T
}

func testGenericEnum() {
    let intValue = GenericEnum.value(42)  // $ access=GenericEnum access=GenericEnum.value
    let stringValue = GenericEnum<String>.novalue  // $ access=GenericEnum access=String access=GenericEnum.novalue
}

class GenericClass<
    T  // name=GenericClass.T_alias
> {
    typealias T = T  // $ MISSING: access=GenericClass.T_alias $ SPURIOUS: access=GenericClass.T
    typealias X = T  // $ MISSING: access=GenericClass.T_alias $ SPURIOUS: access=GenericClass.T
}

func testGenericClass(_: GenericClass<Int>.T) {}  // $ access=GenericClass access=Int access=GenericClass.T

// Not valid Swift: type alias 'RecursiveAlias' references itself
typealias RecursiveAlias = [RecursiveAlias]  // $ access=Array $ SPURIOUS: access=RecursiveAlias
typealias UseRecursiveAlias = RecursiveAlias  // $ access=RecursiveAlias

class AliasScopeBase {
    typealias Inherited = Int  // $ access=Int
}

class AliasScope: AliasScopeBase {  // $ access=AliasScopeBase
    typealias Sibling = String  // $ access=String
    // Not valid Swift: type alias 'Inherited' references itself
    typealias Inherited = Inherited  // $ MISSING: access=AliasScopeBase.Inherited $ SPURIOUS: access=AliasScope.Inherited
    typealias Copy = Sibling  // $ access=AliasScope.Sibling
    typealias Parameter<T> = T  // $ access=T
    typealias Builtin = [Int]  // $ access=Array access=Int
}

class QualifiedAlias {
    // Not valid Swift: type alias 'Nested' is not a member type of 'QualifiedAlias'
    typealias Nested = QualifiedAlias.Nested  // $ access=QualifiedAlias access=QualifiedAlias.Nested
}

// Not valid Swift: generic type alias 'RecursiveConstraint' has self-referential generic requirements
typealias RecursiveConstraint<T: RecursiveConstraint> = T  // $ access=T $ SPURIOUS: access=RecursiveConstraint

class RecursiveMemberAlias {
    // Not valid Swift: type alias 'R' references itself
    typealias R = [R]  // $ access=Array $ SPURIOUS: access=RecursiveMemberAlias.R
}

class NestedAliasBase {
    class A {
        class Nested {}
    }
}

class NestedAliasDerived: NestedAliasBase {  // $ access=NestedAliasBase
    // Not valid Swift: type alias 'A' references itself
    typealias A = A  // $ MISSING: access=NestedAliasBase.A $ SPURIOUS: access=NestedAliasDerived.A
}

func testNestedAlias(_: NestedAliasDerived.A.Nested) {}  // $ access=NestedAliasDerived access=NestedAliasDerived.A $ MISSING: access=NestedAliasBase.A.Nested

class ExtensionAliasTarget {}

extension ExtensionAliasTarget {  // $ access=ExtensionAliasTarget
    // Not valid Swift: type alias 'R' references itself
    typealias R = [R]  // $ access=Array $ SPURIOUS: access=ExtensionAliasTarget.R
}
