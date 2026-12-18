class Prefix(val text: String)
class Suffix(val text: String)

class Receiver(val text: String) {
    fun plain() = text
}

context(prefix: Prefix, suffix: Suffix)
fun Receiver.render() = prefix.text + text + suffix.text

context(prefix: Prefix, suffix: Suffix)
val Receiver.decorated: String
    get() = prefix.text + text + suffix.text

context(prefix: Prefix, suffix: Suffix)
fun references(receiver: Receiver) {
    val ordinary = receiver::plain // $ function=plain
    val function = receiver::render // $ function=render captures
    val property = receiver::decorated // $ property captures
}
