import hashlib
import importlib.util
import io
import json
import os
import shutil
import struct
import subprocess
import tempfile
import unittest
import textwrap
import copy
from pathlib import Path

spec = importlib.util.spec_from_file_location("prepare_release", Path(__file__).parents[1] / "prepare-release.py")
release = importlib.util.module_from_spec(spec)
spec.loader.exec_module(release)


def gui_pe(*, machine=0x8664, magic=0x20B, subsystem=2, characteristics=0x22):
    payload = bytearray(1024)
    payload[:2] = b"MZ"
    struct.pack_into("<I", payload, 0x3C, 0x80)
    payload[0x80:0x84] = b"PE\0\0"
    struct.pack_into("<HH", payload, 0x84, machine, 1)
    struct.pack_into("<HH", payload, 0x94, 240, characteristics)
    struct.pack_into("<H", payload, 0x98, magic)
    struct.pack_into("<H", payload, 0x98 + 68, subsystem)
    return bytes(payload)


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.folder = Path(self.temporary.name)
        self.source = "a" * 40
        self.payload = gui_pe()
        (self.folder / "leila.exe").write_bytes(self.payload)
        self.candidate = {"sourceCommit": self.source, "launcherSha256": hashlib.sha256(self.payload).hexdigest(), "nativeWindowsCpuValidated": True, "nativeDxilCompilerValidated": True, "nativeReplayStatus": "unavailable"}
        self.build = {"sourceCommit": self.source, "sourceDirty": False, "automaticEvidenceSchema": 1, "archiveMaxBytes": 448 * 1024 * 1024, "analysisExecutableSha256": "b" * 64}
        self.native = {"sourceCommit": self.source, "status": "unavailable"}
        root = Path(__file__).parents[2]
        provenance = json.loads((root / "performance-provenance.json").read_text(encoding="utf-8-sig"))
        manifest = json.loads((root / "engineering/parallel-r5/delivery/09-integration/native-tests.json").read_text(encoding="utf-8-sig"))
        self.build.update(schema=1, profile="release", analysisFeatures=["diagnostics", "record"],
                          executableSha256="c" * 64, translatorKey="0123abcd",
                          automaticDiagnosticsSchema=1, gameValidated=False,
                          preparedEngineTree=provenance["preparedEngineTree"],
                          upstreamCommit=provenance["upstreamCommit"],
                          sourcePatches=provenance["baselinePatches"] + provenance["performancePatches"])
        self.candidate.update(r5NativeStatus="passed", r5NativeTests=68,
                              nativeHalfLoweringEnabled=False, producerHeapEnabled=False,
                              storageIocpDefaultEnabled=False, gameValidated=False,
                              hardwareGpuValidated=False, radeonGpuValidated=False)
        # Synthetic receipt solely for unit tests of publisher refusal/acceptance.
        self.r5 = dict(schema=1, campaign=manifest["campaign"], sourceCommit=self.source,
                       status="passed", requiredSelectors=59, expectedTests=68, selectedTests=68,
                       executedTests=68, nativeHalfProductionEnabled=False,
                       producerHeapProductionEnabled=False, storageIocpDefaultEnabled=False,
                       targetGpuValidated=False, gameValidated=False,
                       results=[dict(crate=x["crate"], features=x["features"], selector=x["selector"],
                                     expectedCount=x["expectedCount"], selectedCount=x["expectedCount"],
                                     passed=x["expectedCount"], failed=0, ignored=0, status="passed")
                                for x in manifest["required"]])
        r6_manifest = json.loads((root / release.R6_MANIFEST).read_text(encoding="utf-8-sig"))
        self.r6 = copy.deepcopy(self.r5)
        self.r6.update(campaign=r6_manifest["campaign"], requiredSelectors=r6_manifest["requiredSelectors"],
                       requiredEnvironment=r6_manifest.get("requiredEnvironment", {}),
                       expectedTests=r6_manifest["requiredTests"], selectedTests=r6_manifest["requiredTests"],
                       executedTests=r6_manifest["requiredTests"],
                       results=[dict(crate=x["crate"], features=x["features"], selector=x["selector"],
                                     runIgnored=x.get("runIgnored", False),
                                     expectedCount=x["expectedCount"], selectedCount=x["expectedCount"],
                                     passed=x["expectedCount"], failed=0, ignored=0, status="passed")
                                for x in r6_manifest["required"]])
        self.candidate.update(r6NativeStatus="passed", r6NativeTests=r6_manifest["requiredTests"])
        self.write()

    def write(self):
        for name, value in [("performance-build.json", self.build), ("native-replay.json", self.native),
                            ("r5-native-results.json", self.r5), ("r6-native-results.json", self.r6)]:
            (self.folder / name).write_text(json.dumps(value), encoding="utf-8-sig")
        self.candidate["r5NativeSha256"] = hashlib.sha256((self.folder / "r5-native-results.json").read_bytes()).hexdigest()
        self.candidate["r6NativeSha256"] = hashlib.sha256((self.folder / "r6-native-results.json").read_bytes()).hexdigest()
        self.candidate["performanceBuildSha256"] = hashlib.sha256((self.folder / "performance-build.json").read_bytes()).hexdigest()
        self.candidate["launcherSizeBytes"] = (self.folder / "leila.exe").stat().st_size
        (self.folder / "candidate.json").write_text(json.dumps(self.candidate), encoding="utf-8-sig")

    def prepare(self):
        return release.prepare(self.folder, self.source, "machi47/Leila-personal-fork", "123")

    def test_exact_candidate_publishes_clear_one_exe_instructions_and_hash(self):
        self.assertEqual(self.prepare(), hashlib.sha256(self.payload).hexdigest())
        self.assertIn("448 MiB", (self.folder / "READ-ME-FIRST.txt").read_text())
        self.assertIn("**unavailable**", (self.folder / "RELEASE-NOTES.md").read_text())

    def test_wrong_or_changed_executable_cannot_be_promoted(self):
        (self.folder / "leila.exe").write_bytes(self.payload[:-1] + b"x")
        with self.assertRaisesRegex(ValueError, "hash"):
            self.prepare()
        self.assertFalse((self.folder / "RELEASE-NOTES.md").exists())

    def test_wrong_source_and_dirty_runtime_cannot_be_promoted(self):
        for name, value in [("sourceCommit", "c" * 40), ("sourceDirty", True)]:
            with self.subTest(field=name):
                original = self.build[name]
                self.build[name] = value
                self.write()
                with self.assertRaises(ValueError):
                    self.prepare()
                self.build[name] = original

    def test_missing_helper_or_failed_native_gate_cannot_be_promoted(self):
        self.build["analysisExecutableSha256"] = None
        self.write()
        with self.assertRaisesRegex(ValueError, "helper"):
            self.prepare()
        self.build["analysisExecutableSha256"] = "b" * 64
        self.native["status"] = "failed"
        self.write()
        with self.assertRaisesRegex(ValueError, "replay"):
            self.prepare()


    def test_console_dll_and_wrong_architecture_cannot_pass_even_with_matching_hash(self):
        for label, payload in [
            ("console", gui_pe(subsystem=3)),
            ("DLL", gui_pe(characteristics=0x2022)),
            ("non-executable", gui_pe(characteristics=0x20)),
            ("x86", gui_pe(machine=0x14C)),
            ("PE32", gui_pe(magic=0x10B)),
        ]:
            with self.subTest(label=label):
                (self.folder / "leila.exe").write_bytes(payload)
                self.candidate["launcherSha256"] = hashlib.sha256(payload).hexdigest()
                self.write()
                with self.assertRaises(ValueError):
                    self.prepare()
                self.assertFalse((self.folder / "RELEASE-NOTES.md").exists())

    def test_truncated_or_out_of_file_pe_headers_are_rejected(self):
        huge_offset = bytearray(self.payload)
        struct.pack_into("<I", huge_offset, 0x3C, 0xFFFFFFFF)
        huge_optional = bytearray(self.payload)
        struct.pack_into("<H", huge_optional, 0x94, 0xFFFF)
        bad_signature = bytearray(self.payload)
        bad_signature[0x80:0x84] = b"oops"
        for payload in [b"MZ", self.payload[:180], huge_offset, huge_optional, bad_signature]:
            with self.subTest(length=len(payload), prefix=bytes(payload[:64])):
                with self.assertRaises(ValueError):
                    release.validate_gui_pe(io.BytesIO(payload), len(payload))

    def test_pe_validation_reads_only_fixed_headers(self):
        class Observed(io.BytesIO):
            def __init__(self, payload):
                super().__init__(payload)
                self.requests = []
            def read(self, size=-1):
                self.requests.append(size)
                return super().read(size)
        stream = Observed(self.payload)
        release.validate_gui_pe(stream, len(self.payload))
        self.assertEqual(stream.requests, [64, 24, 112])
        self.assertEqual(sum(stream.requests), 200)

    def run_publisher(self, *, state="draft", tag="commit", target=None, fail_upload=False, artifact=None):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        work = Path(temporary.name)
        (work / "scripts").mkdir()
        (work / "bin").mkdir()
        scripts = Path(__file__).parents[1]
        for name in ("prepare-release.py", "publish-release.sh"):
            shutil.copyfile(scripts / name, work / "scripts" / name)
        root = scripts.parent
        shutil.copyfile(root / "performance-provenance.json", work / "performance-provenance.json")
        relative = Path("engineering/parallel-r5/delivery/09-integration/native-tests.json")
        (work / relative).parent.mkdir(parents=True)
        shutil.copyfile(root / relative, work / relative)
        r6_relative = Path(release.R6_MANIFEST)
        (work / r6_relative).parent.mkdir(parents=True)
        shutil.copyfile(root / r6_relative, work / r6_relative)
        for name in ("native-replay.log", "VALIDATION.md", "LICENSE.txt"):
            (self.folder / name).write_text("fixture evidence\n")
        fake = work / "bin" / "gh"
        fake.write_text(textwrap.dedent(r"""
            #!/usr/bin/env python3
            import json, os, shutil, sys
            from pathlib import Path
            args = sys.argv[1:]
            with open(os.environ['LEILA_TEST_CALLS'], 'a') as stream:
                stream.write(json.dumps(args) + '\n')
            expected = os.environ['GITHUB_SHA']
            tag = 'performance-' + expected[:12]
            state = os.environ['LEILA_TEST_STATE']
            kind = os.environ['LEILA_TEST_TAG']
            if args[:2] == ['run', 'download']:
                destination = args[args.index('--dir') + 1]
                shutil.copytree(os.environ['LEILA_TEST_FIXTURE'], destination)
            elif args[:2] == ['release', 'view']:
                fields = args[args.index('--json') + 1]
                if fields == 'url':
                    print('https://example.invalid/releases/' + tag)
                elif state == 'absent':
                    sys.exit(1)
                else:
                    print(json.dumps({'isDraft': state == 'draft', 'targetCommitish': expected}))
            elif args[0] == 'api':
                endpoint = args[1]
                obj = {'type': 'commit', 'sha': os.environ['LEILA_TEST_TARGET']}
                if 'matching-refs' in endpoint:
                    if kind == 'api_failure':
                        sys.exit(1)
                    if kind == 'missing':
                        print('[]')
                    else:
                        if kind in ('annotated', 'cycle'):
                            obj = {'type': 'tag', 'sha': 'd' * 40}
                        print(json.dumps([{'ref': 'refs/tags/' + tag, 'object': obj}]))
                elif '/git/tags/' in endpoint:
                    if kind == 'cycle':
                        obj = {'type': 'tag', 'sha': 'd' * 40}
                    print(json.dumps({'object': obj}))
                else:
                    raise SystemExit('Unexpected API endpoint: ' + endpoint)
            elif args[:2] == ['release', 'upload']:
                if os.environ['LEILA_TEST_FAIL_UPLOAD'] == '1':
                    sys.exit(1)
                for arg in args:
                    if arg.startswith('candidate/') and not Path(arg).is_file():
                        raise SystemExit('Missing upload file: ' + arg)
            elif args[:2] not in (['release', 'create'], ['release', 'edit']):
                raise SystemExit('Unexpected gh command: ' + repr(args))
            """).lstrip())
        fake.chmod(0o755)
        environment = dict(os.environ,
            PATH=str(work / "bin") + os.pathsep + os.environ["PATH"],
            GITHUB_SHA=self.source, GITHUB_REPOSITORY="machi47/Leila-personal-fork",
            GITHUB_RUN_ID="123", GITHUB_RUN_ATTEMPT="9", GH_TOKEN="fixture-token",
            GITHUB_STEP_SUMMARY=str(work / "summary"),
            LEILA_CANDIDATE_ARTIFACT=artifact or f"Leila-candidate-{self.source}-attempt-2",
            LEILA_TEST_CALLS=str(work / "calls.jsonl"), LEILA_TEST_STATE=state,
            LEILA_TEST_TAG=tag, LEILA_TEST_TARGET=target or self.source,
            LEILA_TEST_FAIL_UPLOAD="1" if fail_upload else "0", LEILA_TEST_FIXTURE=str(self.folder))
        result = subprocess.run(["bash", "scripts/publish-release.sh"], cwd=work, env=environment,
                                capture_output=True, text=True, timeout=20)
        calls_path = work / "calls.jsonl"
        calls = [json.loads(line) for line in calls_path.read_text().splitlines()] if calls_path.exists() else []
        return result, calls

    def test_publish_retry_downloads_the_successful_build_attempt(self):
        result, calls = self.run_publisher(tag="annotated")
        self.assertEqual(result.returncode, 0, result.stderr)
        download = next(call for call in calls if call[:2] == ["run", "download"])
        self.assertEqual(download[download.index("--name") + 1], f"Leila-candidate-{self.source}-attempt-2")
        self.assertTrue(any("/git/tags/" in call[1] for call in calls if call[0] == "api"))
        self.assertTrue(any(call[:2] == ["release", "edit"] for call in calls))

    def test_wrong_actual_tag_cannot_modify_an_existing_release(self):
        result, calls = self.run_publisher(target="c" * 40)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("actual Git tag targets a different commit", result.stderr)
        self.assertFalse(any(call[:2] in (["release", "create"], ["release", "upload"], ["release", "edit"]) for call in calls))

    def test_failed_upload_never_publishes_a_partial_release(self):
        result, calls = self.run_publisher(state="absent", tag="missing", fail_upload=True)
        self.assertNotEqual(result.returncode, 0)
        create = next(call for call in calls if call[:2] == ["release", "create"])
        self.assertIn("--draft", create)
        self.assertTrue(any(call[:2] == ["release", "upload"] for call in calls))
        self.assertFalse(any(call[:2] == ["release", "edit"] for call in calls))

    def test_published_release_is_verified_and_preserved(self):
        result, calls = self.run_publisher(state="published")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(any(call[0] == "api" for call in calls))
        self.assertFalse(any(call[:2] in (["release", "create"], ["release", "upload"], ["release", "edit"]) for call in calls))

    def test_published_missing_tag_api_failure_and_cycles_fail_closed(self):
        for state, tag in [("published", "missing"), ("draft", "api_failure"), ("draft", "cycle")]:
            with self.subTest(state=state, tag=tag):
                result, calls = self.run_publisher(state=state, tag=tag)
                self.assertNotEqual(result.returncode, 0)
                self.assertFalse(any(call[:2] in (["release", "create"], ["release", "upload"], ["release", "edit"]) for call in calls))

    def test_r5_receipt_missing_or_changed_bytes_refused(self):
        path = self.folder / "r5-native-results.json"
        path.unlink()
        with self.assertRaisesRegex(ValueError, "metadata"):
            self.prepare()
        self.write()
        path.write_bytes(path.read_bytes() + b" ")
        with self.assertRaisesRegex(ValueError, "metadata hash"):
            self.prepare()

    def test_r5_wrong_source_or_partial_count_refused(self):
        for key, value in (("sourceCommit", "d" * 40), ("status", "failed"), ("executedTests", 67),
                           ("selectedTests", 0), ("expectedTests", 1), ("requiredSelectors", 58)):
            with self.subTest(key=key):
                original = self.r5[key]
                self.r5[key] = value
                self.write()
                with self.assertRaisesRegex(ValueError, "native receipt"):
                    self.prepare()
                self.r5[key] = original

    def test_r5_selector_duplication_skip_and_zero_refused(self):
        import copy
        original = copy.deepcopy(self.r5["results"])
        for field, value in (("selector", original[1]["selector"]), ("passed", 0),
                             ("ignored", 1), ("selectedCount", 0), ("status", "failed")):
            with self.subTest(field=field):
                self.r5["results"] = copy.deepcopy(original)
                self.r5["results"][0][field] = value
                self.write()
                with self.assertRaisesRegex(ValueError, "selector"):
                    self.prepare()

    def test_r5_mismatched_source_tree_or_inventory_refused(self):
        for field, value in (("preparedEngineTree", "d" * 40), ("sourcePatches", self.build["sourcePatches"][:-1])):
            with self.subTest(field=field):
                original = self.build[field]
                self.build[field] = value
                self.write()
                with self.assertRaisesRegex(ValueError, "source tree or ordered patch"):
                    self.prepare()
                self.build[field] = original

    def test_cumulative_patch_series_accepts_append_without_rewriting_r5(self):
        patches = copy.deepcopy(self.build["sourcePatches"][:release.R5_PATCH_COUNT])
        patches.append({"path": "engine/patches/0107-cumulative-fix.patch", "sha256": "1" * 64})
        release.validate_patch_series(patches)

    def test_cumulative_patch_series_rejects_rewritten_baseline_even_with_same_count(self):
        patches = copy.deepcopy(self.build["sourcePatches"][:release.R5_PATCH_COUNT])
        patches[52]["sha256"] = "1" * 64
        with self.assertRaisesRegex(ValueError, "inherited baseline"):
            release.validate_patch_series(patches)

    def test_cumulative_patch_series_rejects_gap_duplicate_and_malformed_digest(self):
        for entry in (
            {"path": "engine/patches/0108-gap.patch", "sha256": "1" * 64},
            {"path": "engine/patches/0106-duplicate.patch", "sha256": "1" * 64},
            {"path": "engine/patches/0107-bad.patch", "sha256": "not-a-hash"},
            {"path": "engine/patches/../0107-escape.patch", "sha256": "1" * 64},
        ):
            with self.subTest(entry=entry):
                patches = copy.deepcopy(self.build["sourcePatches"][:release.R5_PATCH_COUNT])
                patches.append(entry)
                with self.assertRaisesRegex(ValueError, "ordered patch inventory"):
                    release.validate_patch_series(patches)

    def test_r5_unqualified_activation_refused(self):
        for obj, field in ((self.r5, "nativeHalfProductionEnabled"),
                           (self.candidate, "producerHeapEnabled"),
                           (self.candidate, "radeonGpuValidated")):
            with self.subTest(field=field):
                obj[field] = True
                self.write()
                with self.assertRaisesRegex(ValueError, "unqualified activation"):
                    self.prepare()
                obj[field] = False

    def test_artifact_for_another_source_is_refused_before_download(self):
        result, calls = self.run_publisher(artifact=f"Leila-candidate-{'c' * 40}-attempt-2")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(calls, [])

    def test_r6_changes_cannot_qualify_using_only_the_r5_receipt(self):
        (self.folder / "r6-native-results.json").unlink()
        with self.assertRaisesRegex(ValueError, "metadata"):
            self.prepare()
        self.assertFalse((self.folder / "RELEASE-NOTES.md").exists())

    def test_r6_wrong_source_count_or_status_is_refused(self):
        for key, value in (("sourceCommit", "d" * 40), ("campaign", "another-campaign"),
                           ("requiredEnvironment", {"LEILA_ALIAS_SNAPSHOTS": "wrong"}),
                           ("status", "failed"), ("executedTests", 0), ("selectedTests", 0),
                           ("expectedTests", 0), ("requiredSelectors", 0)):
            with self.subTest(field=key):
                original = self.r6[key]
                self.r6[key] = value
                self.write()
                with self.assertRaisesRegex(ValueError, "R6 required native receipt"):
                    self.prepare()
                self.r6[key] = original

    def test_r6_forged_counts_duplicate_or_skipped_selectors_are_refused(self):
        original = copy.deepcopy(self.r6["results"])
        for key, value in (("selector", original[0]["selector"] + "::wrong"), ("ignored", 1),
                           ("failed", 1), ("passed", 0), ("selectedCount", 0), ("status", "not-run")):
            with self.subTest(field=key):
                self.r6["results"] = copy.deepcopy(original)
                self.r6["results"][0][key] = value
                self.write()
                with self.assertRaisesRegex(ValueError, "R6 native selector"):
                    self.prepare()
        # Different crates may legitimately use the same selector name. A
        # duplicate must replace the entire crate/features/selector identity.
        self.r6["results"] = copy.deepcopy(original)
        self.r6["results"][1] = copy.deepcopy(original[0])
        self.write()
        with self.assertRaisesRegex(ValueError, "R6 native selector"):
            self.prepare()

    def test_r6_changed_receipt_bytes_are_refused(self):
        path = self.folder / "r6-native-results.json"
        path.write_bytes(path.read_bytes() + b" ")
        with self.assertRaisesRegex(ValueError, "R6 artifact metadata hash"):
            self.prepare()

    def test_r6_native_cpu_tests_cannot_claim_game_or_radeon_validation(self):
        self.r6["targetGpuValidated"] = True
        self.write()
        with self.assertRaisesRegex(ValueError, "R6 unqualified activation"):
            self.prepare()


if __name__ == "__main__":
    unittest.main()
