import unittest

from misc.notices.cargo_notices import attribution, license_options, notices


def crate(license, files=None, name="example"):
    return {
        "name": name,
        "version": "1.0.0",
        "license": license,
        "license_file": None,
        "repository": None,
        "files": files if files is not None else {"LICENSE-MIT": ["Copyright (c) 2024 A"]},
    }


class CargoNoticesTest(unittest.TestCase):
    def test_license_options(self):
        self.assertEqual(license_options("MIT/Apache-2.0"), [("MIT",), ("Apache-2.0",)])
        self.assertEqual(
            license_options("(MIT OR Apache-2.0) AND Unicode-3.0"),
            [("MIT", "Unicode-3.0"), ("Apache-2.0", "Unicode-3.0")],
        )
        self.assertEqual(
            license_options("Apache-2.0 WITH LLVM-exception OR MIT"),
            [("Apache-2.0 WITH LLVM-exception",), ("MIT",)],
        )
        with self.assertRaisesRegex(ValueError, "Invalid license expression"):
            license_options("MIT OR")

    def test_prefers_apache_without_notice_file(self):
        entry = attribution(crate("MIT OR Apache-2.0"))
        self.assertEqual((entry.license, entry.license_files, entry.copyright), ("Apache-2.0", ("apache-2.0.txt",), ()))
        self.assertEqual(entry.origin, "https://crates.io/crates/example")

    def test_prefers_apache_alongside_other_licenses(self):
        entry = attribution(crate("(MIT OR Apache-2.0) AND Unicode-3.0", {"LICENSE-UNICODE": ["Copyright © U"]}))
        self.assertEqual((entry.license, entry.copyright), ("Apache-2.0 AND Unicode-3.0", ("Copyright © U",)))

    def test_falls_back_when_apache_has_notice(self):
        entry = attribution(crate("Apache-2.0 OR MIT", {"NOTICE": [], "LICENSE-MIT": ["Copyright (c) 2024 A"]}))
        self.assertEqual((entry.license, entry.copyright), ("MIT", ("Copyright (c) 2024 A",)))

    def test_copyright_ignores_apache_license_file(self):
        entry = attribution(crate("Zlib", {"LICENSE-APACHE": ["Copyright 2023 X"], "LICENSE-ZLIB": ["Copyright 2024 Y"]}))
        self.assertEqual(entry.copyright, ("Copyright 2024 Y",))

    def test_copyright_falls_back_to_authors(self):
        entry = crate("MIT", {"LICENSE": []})
        entry["authors"] = ["A <a@example.org>", "B"]
        self.assertEqual(attribution(entry).copyright, ("Copyright (c) A, B",))

    def test_license_exception_texts(self):
        entry = attribution(crate("Apache-2.0 WITH LLVM-exception"))
        self.assertEqual(entry.license_files, ("apache-2.0.txt", "llvm-exception.txt"))

    def test_requires_review(self):
        for license, files, message in [
            ("GPL-3.0-only", None, "no reviewed Open-Source-Notices text for GPL-3.0-only"),
            ("MIT", {}, "MIT needs a copyright line"),
            ("Apache-2.0", {"NOTICE": []}, "Apache-2.0 requires its NOTICE file to be reviewed"),
            (None, None, "has no SPDX license expression"),
        ]:
            with self.subTest(license=license), self.assertRaisesRegex(ValueError, message):
                attribution(crate(license, files))

    def test_native_code_needs_covering_extra(self):
        facts = {"rust_version": "1.0.0", "crates": [], "native": ["//third_party:lib"]}
        with self.assertRaisesRegex(ValueError, "//third_party:lib"):
            notices(facts, {})
        extra = {
            "name": "lib",
            "version": "2",
            "origin": "https://example.org",
            "license": "Apache-2.0",
            "license_files": ["apache-2.0.txt"],
            "covers": ["//third_party:lib"],
        }
        content = notices(facts, {"vendored/lib": extra})
        self.assertIn("Dependency: rust-std\n", content)
        self.assertIn("Dependency: vendored/lib\n", content)


if __name__ == "__main__":
    unittest.main()
