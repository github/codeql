fun transform(items: List<Int>) =
    items.map { n -> n * 2 + 1 }.firstOrNull() ?: -1
