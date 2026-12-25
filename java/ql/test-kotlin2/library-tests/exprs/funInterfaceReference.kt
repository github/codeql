fun interface StringTransform {
    fun transform(s: String): String
}

fun makeTransform(): ((String) -> String) -> StringTransform = ::StringTransform

fun suspendTarget() = "result"

fun suspendReference(): suspend () -> String = ::suspendTarget

fun interface Action {
    fun run()
}

class AdaptedAction {
    fun result(x: Int = 0): String = "$x"

    fun sample(): Action = Action(this::result)
}

fun varargTarget(vararg xs: Int) {}

fun varargReference(): (Int, Int) -> Unit = ::varargTarget
