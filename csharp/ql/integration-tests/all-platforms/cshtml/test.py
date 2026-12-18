import runs_on


@(runs_on.linux or runs_on.windows)
def test(codeql, csharp):
    codeql.database.create(command="dotnet build")
