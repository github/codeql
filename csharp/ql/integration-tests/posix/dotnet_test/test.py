import runs_on


@runs_on.linux
def test_implicit_build_then_run(codeql, csharp):
    codeql.database.create(command="dotnet test")


@runs_on.linux
def test_explicit_build_then_run(codeql, csharp):
    codeql.database.create(command=["dotnet build -o myout", "dotnet test myout/dotnet_test.dll"])


# Explicit build and then run tests using the absolute path.
@runs_on.linux
def test_explicit_build_then_run_abs_path(codeql, csharp, cwd):
    codeql.database.create(
        command=["dotnet build -o myout", f"dotnet test {cwd}/myout/dotnet_test.dll"]
    )


# The injected build flags must not be spliced between an option and its value.
@runs_on.linux
def test_option_value_starting_with_dash(codeql, csharp):
    codeql.database.create(command="dotnet test --results-directory -results")
