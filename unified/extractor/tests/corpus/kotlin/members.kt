class Counter(var count: Int) {
    init { count++ }
    constructor() : this(0)
    var doubled: Int
        get() = count * 2
        set(next) { count = next / 2 }
}

fun consumePair(pair: Pair<Int, Int>) {
    val (left, right) = pair
    println(left + right)
}
