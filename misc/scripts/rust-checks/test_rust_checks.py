"""Tests for rust_checks.py. Run from the repository root with:

    python3 -m unittest discover -s misc/scripts/rust-checks
"""

import unittest
from pathlib import Path
from unittest.mock import patch

from rust_checks import (
    changed_files,
    check_format,
    select,
    test,
    workspace,
)


ROOT = Path(__file__).resolve().parents[3]


class SelectionTests(unittest.TestCase):
    def test_unrelated_changes_select_nothing(self):
        self.assertEqual(select(ROOT, [
            "README.md",
            "rust/ql/test/example/test.rs",
            "rust/ql/test/example/rustfmt.toml",
            "python/extractor/tsg-python/src/main.rs",
            "python/extractor/tsg-python/tsp/bindings/rust/lib.rs",
            "python/extractor/tsg-python/.rustfmt.toml",
        ]), [])

    def test_nested_member_and_reverse_dependencies(self):
        self.assertEqual(select(ROOT, ["rust/extractor/src/main.rs"]), ["codeql-rust"])
        self.assertEqual(select(ROOT, ["rust/extractor/.rustfmt.toml"]), ["codeql-rust"])
        self.assertEqual(
            select(ROOT, ["ql/buramu/tree-sitter-blame/src/parser.c"]),
            ["codeql-extractor-ql", "tree-sitter-blame"],
        )
        self.assertTrue(
            {"extractor-common", "codeql-extractor"}
            <= set(select(ROOT, ["crates/extractor-common/src/lib.rs"]))
        )

    def test_external_inputs(self):
        self.assertIn(
            "yeast-python",
            select(ROOT, ["python/extractor/tsg-python/tsp/src/parser.c"]),
        )
        self.assertEqual(select(ROOT, ["MODULE.bazel"]), ["ast-generator"])

    def test_global_inputs_select_everything(self):
        packages, _ = workspace(ROOT)
        for path in (
            "Cargo.lock",
            "rustfmt.toml",
            ".rustfmt.toml",
            ".github/workflows/rust-checks.yml",
            "misc/scripts/rust-checks/rust_checks.py",
        ):
            with self.subTest(path=path):
                self.assertEqual(
                    select(ROOT, [path]),
                    sorted(package["package"]["name"] for package in packages.values()),
                )

    def test_missing_base_selects_everything(self):
        packages, _ = workspace(ROOT)
        self.assertEqual(
            select(ROOT, changed_files(ROOT, "f" * 40)),
            sorted(package["package"]["name"] for package in packages.values()),
        )


class FormatTests(unittest.TestCase):
    @patch("rust_checks.subprocess.run")
    def test_checks_selected_packages_and_propagates_failure(self, run):
        run.return_value.returncode = 1
        self.assertEqual(check_format(["one", "two"]), 1)
        run.assert_called_once_with([
            "cargo", "fmt", "--package", "one", "--package", "two", "--", "--check",
        ])

    @patch("rust_checks.subprocess.run")
    def test_empty_selection_skips_cargo(self, run):
        self.assertEqual(check_format([]), 0)
        run.assert_not_called()


class TestTests(unittest.TestCase):
    @patch("rust_checks.subprocess.run")
    def test_skips_untested_packages(self, run):
        run.return_value.returncode = 1
        self.assertEqual(
            test(["ast-generator", "codeql-extractor-unified", "swift-syntax-rs", "yeast"]), 1,
        )
        run.assert_called_once_with(
            ["cargo", "test", "--locked", "--no-fail-fast", "--package", "yeast"],
        )

    @patch("rust_checks.subprocess.run")
    def test_only_untested_packages_skips_cargo(self, run):
        self.assertEqual(test(["codeql-extractor-unified", "swift-syntax-rs"]), 0)
        run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
