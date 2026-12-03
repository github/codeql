import pytest


@pytest.mark.parametrize("threads", [1, 4])
def test_parallel_extraction(codeql, rust, threads):
    codeql.database.create(threads=threads)


@pytest.mark.ql_test("steps.ql", expected=".deep.expected")
def test_deep_expression(codeql, rust, cwd):
    # Extraction recurses on this, overflowing a default-sized thread stack. Only workers get a
    # large stack (the main thread has 1 MiB on Windows), so use more than one thread.
    terms = " + ".join(["1"] * 10_000)
    (cwd / "src" / "deep.rs").write_text(f"pub fn deep() -> i32 {{\n    {terms}\n}}\n")
    (cwd / "src" / "lib.rs").write_text("mod caller;\nmod deep;\nmod helpers;\n")
    codeql.database.create(threads=2)
