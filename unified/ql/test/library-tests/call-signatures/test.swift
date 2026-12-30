func labeled(completion: (Int) -> Void) {}

labeled { _ in }
labeled(completion: { _ in })
labeled({ _ in })
labeled(completion: { _ in }, completion: { _ in })

func defaults(
    count: Int = 0,
    first: (Int) -> Void = { _ in },
    second: (String) -> Void = { _ in },
    flag: Bool = false
) {}

defaults { _ in }
defaults(count: 1) { _ in }
defaults { _ in } second: { _ in }
defaults(second: { _ in })
defaults(flag: true) { _ in }
defaults { _ in } unknown: { _ in }

func repeated(value x: Int = 0, value y: Int = 0, completion: () -> Void) {}

repeated(value: 1) {}
repeated(value: 1, value: 2) {}
repeated {}

typealias Callback = (Int) -> Void

func aliasClosure(completion: Callback) {}
func optionalClosure(completion: Callback?) {}
func notClosure(value: Int?) {}

aliasClosure { _ in }
optionalClosure { _ in }
notClosure {}

func long(
    _ a0: Int, _ a1: Int, _ a2: Int, _ a3: Int, _ a4: Int, _ a5: Int,
    _ a6: Int, _ a7: Int, _ a8: Int, _ a9: Int, _ a10: Int,
    completion: () -> Void
) {}

long(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10) {}

func empty() {}

empty()
empty(1)

func overload(first: (Int) -> Void) {}
func overload(count: Int, second: (String) -> Void) {}

overload { _ in }
overload(count: 1) { _ in }

func variadic(_ values: Int...) {}

variadic()
variadic(1, 2, 3)

struct Holder {
    var callback: (Int) -> Void
}

Holder { _ in }
Holder(callback: { _ in })

struct ConditionalHolder {
#if DEBUG
    var callback: (Int) -> Void = { _ in }
#else
    var callback: (String) -> Void
#endif
    var count: Int = 0
}

ConditionalHolder()
ConditionalHolder { _ in }
ConditionalHolder(count: 1) { _ in }

func manyDefaults(
    a: () -> Void = {}, b: () -> Void = {}, c: () -> Void = {},
    d: () -> Void = {}, e: () -> Void = {}, f: () -> Void = {},
    g: () -> Void = {}, h: () -> Void = {}, i: () -> Void = {},
    j: () -> Void = {}, k: () -> Void = {}, l: () -> Void = {}
) {}

manyDefaults()
manyDefaults {}
manyDefaults {} l: {}
manyDefaults {} a: {}

func labeledVariadic(xs: Int...) {}

labeledVariadic()
labeledVariadic(xs: 1, 2)
labeledVariadic(ys: 1)
labeledVariadic(1, 2)

func variadicThenLabeled(_ xs: Int..., y: Int) {}

variadicThenLabeled(1, 2, y: 3)
variadicThenLabeled(y: 3)
variadicThenLabeled(1, z: 3)
variadicThenLabeled(1, 2)

func variadicThenClosure(_ xs: Int..., body: () -> Void) {}

variadicThenClosure(1, 2) {}
variadicThenClosure {}
variadicThenClosure(1, 2)
