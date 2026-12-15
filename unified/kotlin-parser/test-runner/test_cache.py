import shutil
import unittest
from unittest.mock import patch
from uuid import uuid4

import parity


class ReferenceCache(unittest.TestCase):
    def setUp(self):
        self.dir = parity.CACHE / ("test-" + uuid4().hex)
        self.dir.mkdir(parents=True)
        self.addCleanup(shutil.rmtree, self.dir)

    def test_content_and_mode_form_key(self):
        source = self.dir / "one.kt"
        alias = self.dir / "other.kt"
        script = self.dir / "one.kts"
        for path in [source, alias, script]:
            path.write_bytes(b"one")
        with patch.object(parity, "oracle", return_value=[]), patch.object(
            parity, "trees", side_effect=[["file"], ["script"], ["changed"]]
        ):
            run = lambda path: parity.cached_trees(self.dir, [path])
            self.assertEqual(run(source), (["file"], 1))
            self.assertEqual(run(alias), (["file"], 0))
            self.assertEqual(run(script), (["script"], 1))
            source.write_bytes(b"two")
            self.assertEqual(run(source), (["changed"], 1))

    def test_no_partial_batch_is_published(self):
        source = self.dir / "source.kt"
        source.write_bytes(b"source")
        with patch.object(parity, "oracle", return_value=["jvm"]), patch.object(
            parity.subprocess, "check_output", return_value=b"incomplete\n"
        ), self.assertRaises(RuntimeError):
            parity.cached_trees(self.dir, [source])
        self.assertFalse(list(self.dir.glob("*.gz")))

    def test_compiler_and_driver_form_namespace(self):
        key = parity.reference_directory()
        with patch.object(parity, "VERSION", "changed"):
            self.assertNotEqual(parity.reference_directory(), key)
        with patch.object(parity, "ZIP_SHA", "changed"):
            self.assertNotEqual(parity.reference_directory(), key)
        with patch.object(parity.Path, "read_bytes", return_value=b"changed"):
            self.assertNotEqual(parity.reference_directory(), key)


if __name__ == "__main__":
    unittest.main()
