from pathlib import Path

import pytest


@pytest.mark.ql_test("generated.ql")
@pytest.mark.parametrize("rust_edition", [2021])
def test_generated_includes(codeql, rust, cargo, cwd):
    # Verify that files referenced by include! macros are stored in the database archive.
    generated = {
        "src/generated/items.rs": b'pub mod child;\ninclude!("nested/more.rs");\n',
        "src/generated/nested/more.rs": b"pub mod leaf;\n",
    }
    for path in generated:
        (cwd / path).unlink(missing_ok=True)

    codeql.database.create(cleanup=False)

    archived = {
        **generated,
        "out/generated_by_include_test.rs": b"pub fn out_fn() {}\n",
    }
    archive = cwd / "test-db" / "src"
    for path, content in archived.items():
        matches = [f for f in archive.rglob(Path(path).name) if f.as_posix().endswith("/" + path)]
        assert len(matches) == 1
        assert matches[0].read_bytes() == content
