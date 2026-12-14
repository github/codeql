import pytest


@pytest.mark.parametrize("parser", ["yeast", "old", "tree-sitter"])
def test(codeql, python, check_diagnostics, parser):
    check_diagnostics.only_source_ids = ["py/extractor/parser-statistics"]
    check_diagnostics.expected_suffix = f".{parser}.expected"
    env = {}
    if parser != "yeast":
        env["CODEQL_PYTHON_DISABLE_YEAST_PARSER"] = "1"
    if parser == "tree-sitter":
        env["CODEQL_PYTHON_DISABLE_OLD_PARSER"] = "1"
    codeql.database.create(
        source_root=f"repo_dir/{parser}",
        _env=env,
    )
