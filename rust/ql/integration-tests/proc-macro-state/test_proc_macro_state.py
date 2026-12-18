import pytest


# Stateful proc macros (like `enum_dispatch`) only work if all their expansions happen in the same
# proc-macro server process, even when crates are processed in parallel.
@pytest.mark.parametrize("threads", [1, 8])
def test_proc_macro_state(codeql, rust, threads):
    codeql.database.create(threads=threads)
