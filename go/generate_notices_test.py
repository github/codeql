import json
from pathlib import Path
import sys
import tempfile
import unittest

from go.generate_notices import CATALOG, dependency_inventory, read_modules
from misc.notices.notices import Attribution, render, validate_files


class GoNoticesTest(unittest.TestCase):
    def test_shipped_inventory_covers_windows_and_copied_code_not_test_deps(self):
        inventory = dependency_inventory(self.discovered, self.go_mod)
        self.assertIn("golang.org/x/sys", inventory)
        self.assertIn("golang.org/x/sync", inventory)
        self.assertIn("go", inventory)
        self.assertIn("opencsv", inventory)
        self.assertNotIn("github.com/stretchr/testify", inventory)
        self.assertNotIn("pmd", inventory)
        self.assertEqual(
            set(self.discovered["sources"]),
            {
                "go/extractor/opencsv/CSVParser.java",
                "go/extractor/opencsv/CSVReader.java",
                "go/extractor/net/sourceforge/pmd/cpd/GoLanguage.java",
            },
        )
        self.assertEqual(
            render(inventory, CATALOG), self.checked_in.read_text(encoding="utf-8")
        )

    def test_known_license_addition_needs_only_public_metadata(self):
        before = render(dependency_inventory(self.discovered, self.go_mod), CATALOG)
        discovered = dict(self.discovered)
        discovered["packages"] = self.discovered["packages"] + ["example.org/new/subpackage"]
        go_mod = self.go_mod + "\nrequire example.org/new v1.2.3\n"
        catalog = {
            **CATALOG,
            "example.org/new": Attribution(
                name="Example",
                origin="https://example.org/new",
                license=CATALOG["go"].license,
                license_files=CATALOG["go"].license_files,
                notice_files=CATALOG["go"].notice_files,
            ),
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in ("go-license.txt", "go-patents.txt", "apache-2.0.txt", "opencsv-notice.txt"):
                (root / name).write_text("Test legal text placeholder")
            legal_files = {file.name: file for file in root.iterdir()}
            original = {name: file.read_bytes() for name, file in legal_files.items()}
            validate_files(before, legal_files)
            inventory = dependency_inventory(discovered, go_mod)
            with self.assertRaisesRegex(ValueError, "example.org/new"):
                render(inventory, CATALOG)
            after = render(inventory, catalog)
            validate_files(after, legal_files)
            self.assertIn("Dependency: example.org/new\n", after)
            self.assertEqual(original, {name: file.read_bytes() for name, file in legal_files.items()})

    def test_unknown_module_or_copied_source_requires_review(self):
        for field, value in (
            ("packages", "unknown.org/library"),
            ("sources", "go/extractor/another/Copied.java"),
        ):
            discovered = dict(self.discovered)
            discovered[field] = [*discovered[field], value]
            with self.subTest(field=field), self.assertRaises(ValueError):
                dependency_inventory(discovered, self.go_mod)

    def test_longest_module_match_and_non_distributed_modules(self):
        discovered = {"packages": ["a/b/c/pkg"], "sources": [], "go_version": "1"}
        inventory = dependency_inventory(
            discovered,
            "module local\nrequire (\n a/b v1.0.0\n a/b/c v2.0.0\n test/only v1.0.0\n)\n",
        )
        self.assertEqual(inventory, {"go": "1", "a/b/c": "v2.0.0"})

    def test_replacements_require_explicit_support(self):
        with self.assertRaisesRegex(ValueError, "replacements"):
            read_modules("module local\nreplace example.org/a => ../local\n")


if __name__ == "__main__":
    GoNoticesTest.discovered = json.loads(Path(sys.argv.pop(1)).read_text(encoding="utf-8"))
    GoNoticesTest.go_mod = Path(sys.argv.pop(1)).read_text(encoding="utf-8")
    GoNoticesTest.checked_in = Path(sys.argv.pop(1))
    unittest.main()
