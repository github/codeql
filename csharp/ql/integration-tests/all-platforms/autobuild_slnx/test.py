import runs_on


@(runs_on.linux or runs_on.windows)
def test(codeql, csharp):
    # Only proj1 is included in the solution, so only it should be built (and extracted).
    codeql.database.create()
