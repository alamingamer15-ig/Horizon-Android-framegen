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


if __name__ == "__main__":
    unittest.main()
