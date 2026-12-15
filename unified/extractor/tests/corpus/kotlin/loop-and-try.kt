fun consume(lines: Iterator<String>) {
    var pending = true
    try {
        while (pending) {
            pending = lines.hasNext()
        }
        do {
            println(lines.next())
        } while (lines.hasNext())
    } catch (e: Exception) {
        throw e
    } finally {
        println("done\n")
    }
}
