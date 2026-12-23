fun interface StringTransform {
    fun transform(s: String): String
}

fun makeTransform(): ((String) -> String) -> StringTransform = ::StringTransform

fun suspendTarget() = "result"

fun suspendReference(): suspend () -> String = ::suspendTarget
