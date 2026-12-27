import json
import re
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

import release as r


class Publisher(unittest.TestCase):
    def test_versions(self):
        for version in ("0.0.1", "1.2.3-alpha.1", "1.2.3-rc.0"):
            self.assertRegex(version, f"^{r.VERSION}$")
        for version in ("v1.2.3", "1.2.3+build", "1.0.0-01", "1.2", "01.2.3"):
            self.assertIsNone(re.fullmatch(r.VERSION, version))

    def test_identity_and_state(self):
        owner = dict(id=r.OWNER, login="crisprintsstuff")
        repo = dict(full_name=r.REPO, id=r.TOOL["repo_id"], owner=owner, private=False)
        r.publisher(repo)
        for change in (dict(id=1), dict(private=True), dict(owner=dict(id=r.BOT))):
            with self.assertRaises(ValueError):
                r.publisher(repo | change)
        for preview in (True, False):
            release = dict(id=1, author=owner, draft=False, prerelease=preview,
                           tag_name="v1.0.0", assets=[])
            self.assertEqual(r.release_assets(release, "v1.0.0", 1), {})
            for change in (dict(draft=True), dict(id=2), dict(author=dict(id=r.BOT))):
                with self.assertRaises(ValueError):
                    r.release_assets(release | change, "v1.0.0", 1)

    def test_existing_assets(self):
        asset = dict(state="uploaded", size=20, digest="sha256:abc", uploader=dict(id=r.BOT))
        self.assertTrue(r.matches(asset, 20, "abc"))
        for change in (dict(state="new"), dict(size=2), dict(digest=None),
                       dict(digest="sha256:def"), dict(uploader=dict(id=1))):
            self.assertFalse(r.matches(asset | change, 20, "abc"))

    def test_worker_and_archive_hashes(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(r, "DIST", Path(tmp)):
            worker = Path(tmp) / "worker"
            worker.write_bytes(b"abc")
            target = r.TARGETS[0]
            manifest = dict(format_version=1, tool_id="oxydesigner", version="1.0.0",
                            target=target, protocol="v1", min_portal="0.0.1-alpha.1",
                            entrypoint="bin/worker", size=3, sha256=r.digest(worker))
            path = r.archive("1.0.0", target)
            for data in (b"abc", b"xyz"):
                with zipfile.ZipFile(path, "w") as z:
                    z.writestr("manifest.json", json.dumps(manifest))
                    z.writestr("bin/worker", data)
                if data == b"abc":
                    r.verify(worker, "1.0.0", target, manifest)
                    self.assertEqual(path.with_suffix(".sha256").read_text(), r.digest(path))
                    manifest_wrong = manifest | dict(min_portal="0.1.0")
                    with self.assertRaises(ValueError):
                        r.verify(worker, "1.0.0", target, manifest_wrong)
                else:
                    with self.assertRaises(ValueError):
                        r.verify(worker, "1.0.0", target, manifest)
