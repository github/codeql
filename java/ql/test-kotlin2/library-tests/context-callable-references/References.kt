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
    val function = receiver::render // $ MISSING: function=render captures
    val property = receiver::decorated // $ MISSING: property captures
}

// Diagnostic Matches: %Unexpected negative index for parameter%References.kt:9:25:9:30%
// Diagnostic Matches: %Unexpected negative index for parameter%References.kt:9:46:9:51%
// Diagnostic Matches: %Unexpected negative index for parameter%References.kt:13:13:13:18%
// Diagnostic Matches: %Unexpected negative index for parameter%References.kt:13:34:13:39%
// Diagnostic Matches: %Unrecognised IrExpression: class org.jetbrains.kotlin.ir.expressions.impl.IrRichFunctionReferenceImpl%
// Diagnostic Matches: %Unrecognised IrExpression: class org.jetbrains.kotlin.ir.expressions.impl.IrRichPropertyReferenceImpl%
