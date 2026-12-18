import os
import runs_on


@(runs_on.linux or runs_on.windows)
def test(codeql, csharp):
    codeql.database.create(command="dotnet pack -o nugetpackage")
    assert os.path.isfile(
        "nugetpackage/dotnet_pack.1.0.0.nupkg"
    ), "The NuGet package was not created."
