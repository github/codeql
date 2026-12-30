def test_deep_expression_in_parallel(codeql, rust, cwd):
    # Extraction recurses on this, overflowing a default-sized thread stack. Only workers get a
    # large stack (the main thread has 1 MiB on Windows), so use more than one thread.
    terms = " + ".join(["1"] * 10_000)
    (cwd / "src" / "deep.rs").write_text(f"pub fn deep() -> i32 {{\n    {terms}\n}}\n")
    codeql.database.create(threads=2)
