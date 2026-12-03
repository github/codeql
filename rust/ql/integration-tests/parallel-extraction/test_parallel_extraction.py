import pytest


@pytest.mark.parametrize("threads", [1, 4])
def test_parallel_extraction(codeql, rust, cwd, threads):
    # extraction recurses on this, so it overflows a default-sized worker thread stack
    terms = " + ".join(["1"] * 10_000)
    (cwd / "src" / "deep.rs").write_text(f"pub fn deep() -> i32 {{\n    {terms}\n}}\n")
    codeql.database.create(threads=threads)
