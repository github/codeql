import runs_on


@(runs_on.linux or runs_on.windows)
def test(codeql, csharp):
    codeql.database.create(
        command=[
            "dotnet build -t:Rebuild WebApp/WebApp.csproj",
            "dotnet build -t:Rebuild AttributeWebApp/AttributeWebApp.csproj",
            "dotnet build -t:Rebuild UnmappedWebApp/UnmappedWebApp.csproj",
            "dotnet build -t:Rebuild Unrelated/Unrelated.csproj",
        ]
    )
