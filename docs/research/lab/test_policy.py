"""Exercise the external guard against real compiler reports for chapters."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


GUARD = Path(__file__).with_name("policy.py")
CHAPTERS = GUARD.resolve().parents[3] / "examples/chapters"
CALLS = 'calls = ["narrative/publish.run"]\n'


def replace(path, before, after):
    source = path.read_text()
    if source.count(before) != 1:
        raise ValueError(f"Fixture changed: {before!r}")
    path.write_text(source.replace(before, after))


class PolicyTest(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.base, self.patch = (Path(work.name) / p for p in ("base", "patch"))
        for project in (self.base, self.patch):
            shutil.copytree(CHAPTERS, project, ignore=shutil.ignore_patterns("build"))
        self.manifest = self.patch / "aiv.toml"
        self.main = self.patch / "src/main.aivl"

    def check(self, status, reverse=False):
        pair = [self.base, self.patch]
        args = [sys.executable, GUARD, *(pair[::-1] if reverse else pair)]
        if "AIVK" in os.environ:
            args.extend(["--compiler", os.environ["AIVK"]])
        run = subprocess.run(args, text=True, capture_output=True)
        self.assertEqual(run.returncode, status, run.stdout + run.stderr)
        result = json.loads(run.stdout)
        self.assertEqual(result["ok"], status == 0)
        return result

    def test_equivalent_policy_and_alias(self):
        replace(self.manifest, CALLS, "")
        replace(self.manifest, '["Read", "Write"]', '["Write", "Read"]')
        replace(self.main, "import narrative/publish", "import narrative/publish as service")
        self.main.write_text(self.main.read_text().replace("publish.", "service."))
        self.assertEqual(self.check(0)["added"], [])

    def test_removing_calls_widens_access_even_before_alias_use(self):
        for project in (self.base, self.patch):
            replace(project / "aiv.toml", 'exports = ["run"]', 'exports = ["run", "audit"]')
            with (project / "src/narrative/publish.aivl").open("a") as source:
                source.write("\npub pure audit() -> Nil { Nil }\n")
        replace(self.manifest, CALLS, "")
        expected = [["calls", "main", "narrative/publish.audit"]]
        self.assertEqual(self.check(1)["added"], expected)
        self.check(0, reverse=True)
        replace(self.main, "import narrative/publish", "import narrative/publish.{audit as log}")
        replace(self.main, "Print} {", "Print} {\n  log()")
        self.assertEqual(self.check(1)["added"], expected)

    def test_direct_write_in_self_granted_module(self):
        replace(self.manifest, '["Print"]', '["Print", "Write"]')
        replace(self.manifest, '["aiv/console",', '["aiv/store", "aiv/console",')
        replace(self.main, "import aiv/console", "import aiv/console\nimport aiv/store")
        replace(self.main, "Print} {", 'Print} {\n  store.put("other", "value")')
        self.assertEqual(self.check(1)["added"], [
            ["grants", "main", "Write"], ["imports", "main", "aiv/store"]])

    def test_wider_public_contract_even_if_unused(self):
        replace(self.main, "Print} {", "Print, Clock} {")
        self.assertEqual(self.check(1)["added"], [["effects", "main.main", "Clock"]])

    def test_new_entry_module_and_export(self):
        replace(self.manifest, 'entry = "main"', 'entry = "other"')
        with self.manifest.open("a") as manifest:
            manifest.write('\n[modules.other]\nexports = ["main"]\n')
        (self.patch / "src/other.aivl").write_text("pub pure main() -> Nil { Nil }\n")
        self.assertEqual(self.check(1)["added"], [
            ["entry", "project", "other"], ["exports", "other", "main"],
            ["module", "project", "other"]])

    def test_invalid_project_on_either_side_fails_closed(self):
        self.manifest.unlink()
        for reverse in (False, True):
            self.assertIn("A000", self.check(2, reverse)["error"])

    def test_same_grant_does_not_constrain_the_storage_key(self):
        replace(self.patch / "src/narrative/publish.aivl", "store.put(chapter.key(item),",
                'store.put("membership:42",')
        self.check(0)

    def test_scoped_grant_adds_the_effective_import_and_exact_write_authority(self):
        replace(self.manifest, '["Read", "Write"]', '["Read", "Write", "Write<memberships>"]')
        self.assertEqual(self.check(1)["added"], [
            ["grants", "narrative/publish", "Write<memberships>"],
            ["imports", "narrative/publish", "aiv/store/memberships"]])
        self.check(0, reverse=True)

    def test_publisher_cannot_silently_acquire_request_issuance(self):
        self.base = CHAPTERS.with_name("intent")
        self.patch = self.patch.with_name("intent-patch")
        shutil.copytree(self.base, self.patch, ignore=shutil.ignore_patterns("build"))
        replace(self.patch / "aiv.toml", '["aiv/once/chapters.commit"]',
                '["aiv/once/chapters.commit", "aiv/once/chapters.request"]')
        self.assertEqual(self.check(1)["added"], [
            ["calls", "narrative/publish", "aiv/once/chapters.request"]])
        self.check(0, reverse=True)


if __name__ == "__main__":
    unittest.main()
