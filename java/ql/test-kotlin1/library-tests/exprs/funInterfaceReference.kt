fun interface StringTransform {
    fun transform(s: String): String
}

fun makeTransform(): ((String) -> String) -> StringTransform = ::StringTransform

// Diagnostic Matches: %Unexpected origin for CHECK_NOT_NULL: null%funInterfaceReference.kt:5:64:5:80%
