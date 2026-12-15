@file:Suppress("unused")

import kotlin.collections.List as Items

object Registry {
    private val entries: Items<String> = listOf("one")
    val size: Int get() = entries.size
}
