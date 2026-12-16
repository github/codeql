fun ops(x: Any?, y: Int) = if (x is String && !x.isEmpty()) {
    x.length + y * -2
} else {
    (x as? String)?.length ?: 0
}

val quoted = "a\n\"b\""
val raw = """a\n"b""""
val interpolated = "answer: ${2 + 3}!"

fun update(xs: IntArray) { xs[0] = xs[1] }
val size = String::length
