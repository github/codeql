
class Class1 {
    fun fun1() {
        Class2().fun2()
        fun3()
        fun4()

        // Verify both @file:JvmName("CollectionToArray") and @JvmName("toArray")
        // on this deprecated standard library function.
        @Suppress("DEPRECATION_ERROR")
        kotlin.jvm.internal.collectionToArray(listOf(1))
    }
}
