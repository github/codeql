import os
import runs_on


@(runs_on.linux or runs_on.windows)
def test(codeql, csharp):
    os.environ["CODEQL_EXTRACTOR_CSHARP_OPTION_TRAP_COMPRESSION"] = "none"
    codeql.database.create(
        command=["dotnet build /p:DefineConstants=A", "dotnet build /p:DefineConstants=B"]
    )
