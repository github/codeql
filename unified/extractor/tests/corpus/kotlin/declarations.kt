package samples

import kotlin.collections.List as Items

interface Source<T> {
    fun read(): T
}

class Store<T>(val items: Items<T>) : Source<T> {
    override fun read(): T = items[0]
}

typealias Strings = List<String?>
