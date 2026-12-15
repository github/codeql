interface Source<out T> {
    fun get(): T
}
typealias Factory<T> = (String) -> Source<T?>

context(a: Foo, b: Bar)
fun Foo?.bar() contract [returns() implies (this != null)] = Unit

val ((Int) -> Int).x: Int get() = 0
