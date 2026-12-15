fun count(xs: List<Int>): Int {
    var n = 0
    for (x in xs) {
        when (x) {
            in 1..9 -> n += x
            else -> continue
        }
    }
    return n
}
