from pathlib import Path
import tempfile
import unittest

from misc.notices.notices import (
    Attribution,
    referenced_files,
    render,
    validate_files,
    write_or_check,
)


class NoticesTest(unittest.TestCase):
    def setUp(self):
        self.entry = Attribution(
            name="Example",
            origin="https://example.org/library",
            license="Example-License",
            license_files=("example.txt", "example.txt"),
            notice_files=("example-notice.txt",),
        )

    def test_reference_only_sorted_deduplicated_output(self):
        catalog = {"a": self.entry, "b": self.entry}
        content = render({"b": "2", "a": "1"}, catalog)
        self.assertEqual(content, render({"a": "1", "b": "2"}, catalog))
        self.assertLess(content.index("Dependency: a"), content.index("Dependency: b"))
        self.assertEqual(content.count("License-File:"), 2)
        self.assertEqual(referenced_files(content), {"example.txt", "example-notice.txt"})
        self.assertNotIn("Copyright", content)

    def test_copyright_lines(self):
        entry = Attribution(
            "Example", "https://example.org/", "MIT", ("mit.txt",), copyright=("Copyright (c) 2024 A",)
        )
        content = render({"example": "1"}, {"example": entry})
        self.assertIn("License: MIT\nCopyright: Copyright (c) 2024 A\nLicense-File:", content)
        self.assertEqual(referenced_files(content), {"mit.txt"})
        with self.assertRaisesRegex(ValueError, "invalid Copyright"):
            render({"example": "1"}, {"example": Attribution("E", "o", "MIT", ("mit.txt",), copyright=("a\nb",))})

    def test_missing_dependency_metadata(self):
        with self.assertRaisesRegex(ValueError, "new distributed dependencies: new"):
            render({"new": "1"}, {})

    def test_missing_license_reference(self):
        entry = Attribution("Example", "https://example.org/", "Example", ())
        with self.assertRaisesRegex(ValueError, "no license file"):
            render({"example": "1"}, {"example": entry})

    def test_invalid_references(self):
        for name in ("../outside.txt", "/absolute.txt", "sub/file.txt", "", ".."):
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "Invalid"):
                render(
                    {"example": "1"},
                    {"example": Attribution("Example", "https://example.org", "Example", (name,))},
                )

    def test_reference_validation_rejects_missing_and_empty_texts(self):
        content = render({"example": "1"}, {"example": self.entry})
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            license_file = root / "example.txt"
            notice_file = root / "example-notice.txt"
            license_file.write_text("Test license placeholder")
            notice_file.write_text("Test notice placeholder")
            legal_files = {file.name: file for file in root.iterdir()}
            validate_files(content, legal_files)
            notice_file.write_text(" \n")
            with self.assertRaisesRegex(ValueError, "Empty legal text"):
                validate_files(content, legal_files)
            del legal_files[notice_file.name]
            with self.assertRaisesRegex(ValueError, "Missing Open-Source-Notices/example-notice"):
                validate_files(content, legal_files)

    def test_stale_notices(self):
        content = render({"example": "1"}, {"example": self.entry})
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "NOTICES"
            write_or_check(content, output, check=False)
            write_or_check(content, output, check=True)
            with self.assertRaisesRegex(ValueError, "stale"):
                write_or_check(content + "\n", output, check=True)

    def test_reject_legal_bodies_and_broken_entries(self):
        content = render({"example": "1"}, {"example": self.entry})
        for broken in (
            content.replace("Notice-File:", "Permission:"),
            content.replace("Name: Example\n", ""),
            content.replace("License-File:", "Notice-File:"),
            content.replace("../Open-Source-Notices/example.txt", "../../example.txt"),
            "arbitrary text",
        ):
            with self.subTest(content=broken), self.assertRaises(ValueError):
                referenced_files(broken)


if __name__ == "__main__":
    unittest.main()
