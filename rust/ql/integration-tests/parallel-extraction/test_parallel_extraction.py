import pytest


@pytest.mark.parametrize("threads", [1, 4])
def test_parallel_extraction(codeql, rust, threads):
    codeql.database.create(threads=threads)

