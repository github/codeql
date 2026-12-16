fun classify(source: () -> Any) = when (val item = source()) {
    is String -> item.length
    in listOf(0, 1) -> 0
    else -> -1
}

val handler = done@ { x: Int -> x + 1 }
val mapped = listOf(1, 2).map(step@ { x -> x * 2 })

fun scan(xs: List<Int>) {
    outer@ for (x in xs) {
        @Suppress("ControlFlowWithEmptyBody")
        while (x < 0) { break@outer }
    }
}
