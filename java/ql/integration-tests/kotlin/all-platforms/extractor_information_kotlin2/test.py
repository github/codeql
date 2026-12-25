def test(codeql, java_full):
    codeql.database.create(command="kotlinc -J-Xmx2G SomeClass.kt")
