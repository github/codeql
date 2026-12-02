import pytest


@pytest.mark.ql_test(None)
def test_deep_expression_in_parallel(codeql, rust, cwd):
    # extraction recurses on this, so it overflows a default-sized worker thread stack
    terms = " + ".join(["1"] * 10_000)
    (cwd / "src" / "deep.rs").write_text(f"pub fn deep() -> i32 {{\n    {terms}\n}}\n")
    codeql.database.create(threads=2)
