/** A nested name. */
data class Box<T>(val value: T?) {
    fun length() = value?.toString()?.length ?: 0
}
