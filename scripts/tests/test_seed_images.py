from __future__ import annotations

import importlib.util
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

SCRIPT = SCRIPTS / "seed-images.py"
SPEC = importlib.util.spec_from_file_location("seed_images", SCRIPT)
assert SPEC and SPEC.loader
seed_images = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(seed_images)


class BasePathTest(unittest.TestCase):
    def test_missing_localappdata_falls_back_to_home(self) -> None:
        with mock.patch.dict(os.environ, {}, clear=False):
            os.environ.pop("LOCALAPPDATA", None)
            self.assertEqual(seed_images.default_base().name, "BoxSend")


class FitUploadSizeTest(unittest.TestCase):
    def test_manual_oversize_error_suggests_shrink_flag(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "4k.png"
            with path.open("wb") as handle:
                handle.truncate(seed_images.upload_limit("pixhost") + 1)
            with self.assertRaises(ValueError) as raised:
                seed_images.fit_upload_size(
                    Path("ffmpeg"), path, "pixhost", allow_shrink=False
                )
            self.assertIn("--shrink-oversize", str(raised.exception))


if __name__ == "__main__":
    unittest.main()
