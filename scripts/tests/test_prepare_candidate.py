"""Exercise prepared-source reuse with the real PowerShell script and tiny Git trees."""
from pathlib import Path
import json
import os
import shutil
import subprocess
import tempfile
import unittest


SHELL = os.environ.get("LEILA_TEST_POWERSHELL") or shutil.which("pwsh") or shutil.which("powershell")
SCRIPT = Path(__file__).resolve().parents[1] / "prepare-candidate.ps1"


@unittest.skipUnless(SHELL, "PowerShell is required to exercise prepared-source reuse")
class PrepareCandidateTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="leila-prepare-test-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.base = self.root / "engine" / "base-d"
        self.base.mkdir(parents=True)
        (self.root / "engine" / "patches").mkdir()
        (self.root / "scripts").mkdir()
        shutil.copyfile(SCRIPT, self.root / "scripts" / SCRIPT.name)
        (self.base / ".gitignore").write_text("*.exe\n", encoding="utf-8")
        (self.base / "main.rs").write_text("fn main() {}\n", encoding="utf-8")
        self.git(self.base, "init", "--quiet")
        self.git(self.base, "add", "--all", "--force")
        self.git(self.base, "commit", "--quiet", "-m", "fixture")
        self.tree = self.git(self.base, "rev-parse", "HEAD^{tree}").strip()
        shutil.rmtree(self.base / ".git")
        (self.root / "performance-provenance.json").write_text(json.dumps({
            "preparedEngineTree": self.tree, "baselinePatches": [], "performancePatches": [],
        }), encoding="utf-8")
        self.source = self.root / "prepared source"

    @staticmethod
    def git(folder, *args):
        return subprocess.check_output([
            "git", "-c", "user.name=Leila Test", "-c", "user.email=test@localhost",
            "-c", "core.autocrlf=false", "-C", str(folder), *args,
        ], text=True, stderr=subprocess.STDOUT)

    def prepare(self, success=True):
        environment = dict(os.environ)
        environment.pop("GITHUB_ENV", None)
        environment.pop("GITHUB_ACTIONS", None)
        result = subprocess.run([
            SHELL, "-NoLogo", "-NoProfile", "-NonInteractive", "-File",
            str(self.root / "scripts" / SCRIPT.name), "-OutputDirectory", str(self.source),
        ], env=environment, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=30)
        self.assertEqual(result.returncode == 0, success, result.stdout)
        return result.stdout

    def test_reuses_exact_tree_without_refreshing_watched_inputs(self):
        self.prepare()
        watched = [self.source / ".git" / path for path in ("HEAD", "logs/HEAD", "packed-refs", "refs/tags")]
        self.assertTrue(all(path.exists() for path in watched))
        inputs = watched + [self.source / "main.rs"]
        before = [(path.stat().st_mtime_ns, path.stat().st_size) for path in inputs]
        head = self.git(self.source, "rev-parse", "HEAD")
        (self.source / "native-fixture-tests.exe").write_bytes(b"ignored test output")
        output = self.prepare()
        self.assertIn("Reused verified source", output)
        self.assertIn(f"engine-{self.tree[:12]}", output)
        self.assertEqual(head, self.git(self.source, "rev-parse", "HEAD"))
        self.assertEqual(before, [(path.stat().st_mtime_ns, path.stat().st_size) for path in inputs])

    def test_rejects_tracked_and_untracked_source_edits_without_removing_them(self):
        self.prepare()
        source = self.source / "main.rs"
        source.write_text("user edit\n", encoding="utf-8")
        self.assertIn("local changes", self.prepare(success=False))
        self.assertEqual(source.read_text(encoding="utf-8"), "user edit\n")
        self.git(self.source, "restore", "main.rs")
        extra = self.source / "extra.rs"
        extra.write_text("untracked source\n", encoding="utf-8")
        self.assertIn("local changes", self.prepare(success=False))
        self.assertTrue(extra.exists())

    def test_rejects_changed_base_recipe_and_nonrepository_directory(self):
        self.prepare()
        (self.base / "main.rs").write_text("changed vendored base\n", encoding="utf-8")
        self.assertIn("recipe changed", self.prepare(success=False))
        self.assertEqual((self.source / "main.rs").read_text(encoding="utf-8"), "fn main() {}\n")
        self.source = self.root / "unrelated directory"
        self.source.mkdir()
        sentinel = self.source / "keep.txt"
        sentinel.write_text("keep", encoding="utf-8")
        self.assertIn("without its own Git metadata", self.prepare(success=False))
        self.assertEqual(sentinel.read_text(encoding="utf-8"), "keep")


if __name__ == "__main__":
    unittest.main()
