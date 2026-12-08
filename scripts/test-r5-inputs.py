#!/usr/bin/env python3
"""Adversarial checks of the real immutable-input/patch inventory validator."""
import copy
import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("r5_inputs", HERE / "validate-r5-inputs.py")
CHECK = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECK)
ROOT = HERE.parent


class InputTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lock = json.loads((ROOT / "engineering/parallel-r5/delivery/09-integration/inputs.lock.json").read_text())

    def test_exact_eight_inputs_and_complete_git_inventory(self):
        result = CHECK.verify(ROOT, self.lock)
        self.assertEqual(result["inputCount"], 8)
        self.assertEqual(result["fileCount"], 114)
        self.assertEqual(sum(len(r["patchInventory"]) for r in result["inputs"]), 17)
        self.assertTrue(all(r["receiptState"] == "partial" for r in result["inputs"]))

    def test_changed_receipt_hash_is_rejected(self):
        lock = copy.deepcopy(self.lock)
        lock["inputs"][0]["receiptSha256"] = "0" * 64
        with self.assertRaisesRegex(CHECK.ValidationError, "Receipt hash mismatch"):
            CHECK.verify(ROOT, lock)

    def test_windows_checkout_preserves_immutable_receipt_bytes(self):
        # Reproduce the failed native run without needing a Windows host:
        # text=auto plus native CRLF checkout alters the locked REPORT.md bytes.
        path = 'engineering/parallel-r5/delivery/01-producer-heap/REPORT.md'
        payload = CHECK.git(ROOT, 'show', f"{self.lock['inputs'][0]['commit']}:{path}")
        attributes = (ROOT / '.gitattributes').read_bytes().replace(b'\r\n', b'\n')
        def checkout(rules):
            with tempfile.TemporaryDirectory() as temporary:
                repo = Path(temporary)
                (repo / path).parent.mkdir(parents=True)
                (repo / path).write_bytes(payload)
                (repo / '.gitattributes').write_bytes(rules)
                command = ['git', '-C', str(repo), '-c', 'core.eol=crlf', '-c', 'core.autocrlf=false']
                subprocess.run(command + ['init', '--quiet'], check=True, capture_output=True)
                subprocess.run(command + ['add', '.gitattributes', path], check=True, capture_output=True)
                destination = repo / 'checkout'
                destination.mkdir()
                subprocess.run(command + ['checkout-index', '--prefix=' + destination.as_posix() + '/', path],
                               check=True, capture_output=True)
                return (destination / path).read_bytes()
        old = attributes.replace(b'engineering/parallel-r5/delivery/** -text\n', b'')
        self.assertNotEqual(checkout(old), payload)
        self.assertEqual(checkout(attributes), payload)

    def test_incomplete_inventory_is_rejected(self):
        lock = copy.deepcopy(self.lock)
        del lock["inputs"][0]["files"]["REPORT.md"]
        with self.assertRaisesRegex(CHECK.ValidationError, "inventory differs"):
            CHECK.verify(ROOT, lock)

    def test_dependency_pin_substitution_is_rejected(self):
        lock = copy.deepcopy(self.lock)
        lock["inputs"][0]["dependencyCommits"]["02-descriptor-lifetimes"] = "0" * 40
        with self.assertRaisesRegex(CHECK.ValidationError, "Dependency receipt/lock mismatch"):
            CHECK.verify(ROOT, lock)

    def test_invalid_and_platform_ambiguous_paths_are_rejected(self):
        for path in ("", "/tmp/a", "../a", "a/../b", "a//b", "./a", "a/.git/b", "a\\b", "C:/a", "a\nb"):
            with self.subTest(path=path), self.assertRaises(CHECK.ValidationError):
                CHECK.safe_path(path)

    def test_actual_git_parser_accounts_for_both_rename_sides(self):
        payload = (b"diff --git a/crates/owned/a.rs b/crates/foreign/a.rs\n"
                   b"similarity index 100%\nrename from crates/owned/a.rs\nrename to crates/foreign/a.rs\n")
        paths = CHECK.patch_paths(ROOT, payload)
        self.assertEqual(paths, ["crates/foreign/a.rs", "crates/owned/a.rs"])
        self.assertFalse(all(CHECK.owned(p, ["crates/owned/**"]) for p in paths))

    def test_empty_or_corrupt_patch_cannot_pass(self):
        for payload in (b"", b"not a patch\n", b"diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n"):
            with self.subTest(payload=payload), self.assertRaises(CHECK.ValidationError):
                CHECK.patch_paths(ROOT, payload)

    def test_quoted_filename_is_parsed_by_git_without_loss(self):
        payload = (b'diff --git "a/crates/owned/a b.rs" "b/crates/owned/a b.rs"\n'
                   b'new file mode 100644\n--- /dev/null\n+++ "b/crates/owned/a b.rs"\n@@ -0,0 +1 @@\n+new\n')
        self.assertEqual(CHECK.patch_paths(ROOT, payload), ["crates/owned/a b.rs"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
