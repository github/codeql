fun unitTarget(x: Int = 0) {}

fun unitAdapter(): () -> Unit = ::unitTarget

class PrivateSetter {
    var value: Int = 0
        get() = field
        private set
}

fun privateSetterReference() = PrivateSetter::value
