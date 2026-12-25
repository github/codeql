import pytest


@pytest.mark.parametrize("threads", [1, 4])
def test_proc_macro_workspaces(codeql, rust, threads):
    codeql.database.create(threads=threads)
