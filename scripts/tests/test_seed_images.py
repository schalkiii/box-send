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


class ResolveTargetContentsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.idx = {
            "contents": {
                "m:a": {"name": "白色巨塔 第一季"},
                "m:b": {"name": "白色巨塔 第二季"},
                "m:c": {"name": "别的剧"},
            }
        }

    def test_for_name_alone_picks_first_match_as_primary(self) -> None:
        content, targets = seed_images.resolve_target_contents(
            "", [], "白色巨塔", self.idx
        )
        self.assertEqual(content, "m:a")
        self.assertEqual(targets, ["m:a", "m:b"])

    def test_content_and_for_name_dedupe_without_losing_order(self) -> None:
        content, targets = seed_images.resolve_target_contents(
            "m:b", ["m:c"], "白色巨塔", self.idx
        )
        self.assertEqual(content, "m:b")
        self.assertEqual(targets, ["m:b", "m:c", "m:a"])

    def test_for_name_without_match_is_an_error(self) -> None:
        with self.assertRaises(SystemExit) as raised:
            seed_images.resolve_target_contents("", [], "不存在", self.idx)
        self.assertIn("没有名字含", str(raised.exception))

    def test_no_content_and_no_for_name_is_an_error(self) -> None:
        with self.assertRaises(SystemExit) as raised:
            seed_images.resolve_target_contents("", [], "", self.idx)
        self.assertIn("--for-name", str(raised.exception))


if __name__ == "__main__":
    unittest.main()
