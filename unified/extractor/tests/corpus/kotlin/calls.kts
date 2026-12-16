val greeting = "Hi"
val names = listOf("Ada", "Lin")
names.map { name -> "$greeting, $name!" }.forEach { println(it) }
