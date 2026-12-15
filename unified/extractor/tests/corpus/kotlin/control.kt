fun total(values: List<Int>): Int {
    var sum = 0
    for (value in values) {
        if (value < 0) continue
        sum += value
    }
    return when (sum) {
        0 -> 1
        else -> sum
    }
}
