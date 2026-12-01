import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import android_prepare


class LibraryDownloadTests(unittest.TestCase):
    def test_collects_all_platform_artifacts_and_classifiers(self):
        manifest = {
            "libraries": [{
                "name": "example:base:1.0",
                "rules": [{"action": "allow", "os": {"name": "windows"}}],
                "downloads": {
                    "artifact": {
                        "path": "example/base/1.0/base-1.0.jar",
                        "url": "https://example.invalid/base.jar",
                        "sha1": "a" * 40, "size": 10,
                    },
                    "classifiers": {
                        "natives-linux": {
                            "path": "example/base/1.0/base-1.0-natives-linux.jar",
                            "url": "https://example.invalid/linux.jar",
                            "sha1": "b" * 40, "size": 20,
                        },
                        "natives-windows": {
                            "path": "example/base/1.0/base-1.0-natives-windows.jar",
                            "url": "https://example.invalid/windows.jar",
                            "sha1": "c" * 40, "size": 30,
                        },
                    },
                },
            }]
        }
        artifacts = android_prepare.library_download_artifacts(manifest)
        self.assertEqual(
            {item[1] for item in artifacts},
            {
                "example/base/1.0/base-1.0.jar",
                "example/base/1.0/base-1.0-natives-linux.jar",
                "example/base/1.0/base-1.0-natives-windows.jar",
            },
        )

    def test_rejects_conflicting_artifacts_for_same_path(self):
        manifest = {"libraries": [
            {"downloads": {"artifact": {
                "path": "same.jar", "url": "https://example.invalid/a", "sha1": "a" * 40,
            }}},
            {"downloads": {"artifact": {
                "path": "same.jar", "url": "https://example.invalid/b", "sha1": "b" * 40,
            }}},
        ]}
        with self.assertRaisesRegex(ValueError, "Conflicting library artifacts"):
            android_prepare.library_download_artifacts(manifest)

    def test_parallel_download_checks_declared_size(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "dependency.jar"

            def fake_download(url, destination, checksum):
                destination.parent.mkdir(parents=True, exist_ok=True)
                destination.write_bytes(b"four")

            with patch.object(android_prepare.lab, "download", side_effect=fake_download), \
                 patch.object(android_prepare.time, "sleep"):
                with self.assertRaisesRegex(ValueError, "Size mismatch"):
                    android_prepare.parallel_download([
                        ("https://example.invalid/dependency.jar", path, "a" * 40, 5)
                    ])


class PinnedManifestTests(unittest.TestCase):
    def test_downloads_from_engine_pinned_manifest(self):
        pinned = json_bytes = b'{"id":"26.3","libraries":[{"name":"pinned"}]}'
        checksum = android_prepare.hashlib.sha1(pinned).hexdigest()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            latest = root / "26.3.json"
            latest.write_text('{"id":"26.3","libraries":[{"name":"mutable"}]}')
            pinned_path = root / ".local" / "minecraft" / "26.3" / "manifest.json"

            def fake_download(url, destination, expected_sha1):
                self.assertIn(checksum, url)
                self.assertEqual(expected_sha1, checksum)
                destination.parent.mkdir(parents=True, exist_ok=True)
                destination.write_bytes(pinned)

            with patch.object(android_prepare, "ROOT", root), \\
                 patch.object(android_prepare.lab, "download", side_effect=fake_download):
                manifest = android_prepare.load_download_manifest(
                    "26.3", {"manifest_sha1": checksum}, latest
                )

            self.assertEqual(manifest["libraries"][0]["name"], "pinned")
            self.assertTrue(pinned_path.is_file())

    def test_rejects_pinned_manifest_for_another_version(self):
        pinned = b'{"id":"26.2"}'
        checksum = android_prepare.hashlib.sha1(pinned).hexdigest()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            latest = root / "26.3.json"
            latest.write_text('{"id":"26.3"}')

            def fake_download(url, destination, expected_sha1):
                destination.parent.mkdir(parents=True, exist_ok=True)
                destination.write_bytes(pinned)

            with patch.object(android_prepare, "ROOT", root), \\
                 patch.object(android_prepare.lab, "download", side_effect=fake_download):
                with self.assertRaisesRegex(ValueError, "expected '26.3'"):
                    android_prepare.load_download_manifest(
                        "26.3", {"manifest_sha1": checksum}, latest
                    )


if __name__ == "__main__":
    unittest.main()
