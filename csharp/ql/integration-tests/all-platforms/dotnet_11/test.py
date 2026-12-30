import pytest
import runs_on

@(runs_on.linux or runs_on.windows)
def test1(codeql, csharp):
    codeql.database.create()

def test2(codeql, csharp):
    codeql.database.create(build_mode="none")
