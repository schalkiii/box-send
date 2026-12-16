#!/usr/bin/env python3
"""set-cell-note.py：只改目标格 note，坏输入不写盘、不误改后面的格子。"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "set-cell-note.py"

ORIGINAL = """{
  "version": 1,
  "otherTop": "keep-one",
  "contents": {
    "m:test": {
      "name": "Test",
      "coverage": {
        "qilin": {
          "status": "published_awaiting_review",
          "note": "旧说明 \\"带引号\\"",
          "url": "https://example.test/details.php?id=1"
        },
        "missing": {
          "status": "gap"
        },
        "later": {
          "status": "miss",
          "note": "后面的格子"
        }
      }
    }
  },
  "otherTop": "keep-two"
}
"""


class SetCellNoteTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.coverage = self.root / "BoxSend" / "coverage.json"
        self.coverage.parent.mkdir(parents=True)
        self.coverage.write_text(ORIGINAL, encoding="utf-8", newline="")

    def run_script(self, *args: str) -> subprocess.CompletedProcess[str]:
        env = os.environ.copy()
        env["LOCALAPPDATA"] = str(self.root)
        return subprocess.run(
            [sys.executable, str(SCRIPT), *args],
            text=True,
            capture_output=True,
            env=env,
            check=False,
        )

    def assert_rejected(
        self, args: tuple[str, ...], returncode: int, needle: str
    ) -> None:
        before = self.coverage.read_bytes()
        proc = self.run_script(*args)
        self.assertEqual(proc.returncode, returncode, proc.stderr)
        self.assertIn(needle, proc.stdout + proc.stderr)
        self.assertEqual(self.coverage.read_bytes(), before)
        self.assertEqual(list(self.coverage.parent.glob("coverage.json.bak-*")), [])
        self.assertFalse((self.coverage.parent / "bsend-state.lock").exists())

    def test_wrong_arg_count_exits_2_without_backup_or_write(self):
        self.assert_rejected(("m:test",), 2, "用法")

    def test_unknown_content_key_exits_1_without_backup_or_write(self):
        self.assert_rejected(("m:missing", "qilin", "新说明"), 1, "找不到内容键")

    def test_unknown_site_exits_1_without_backup_or_write(self):
        self.assert_rejected(("m:test", "no_such_site", "新说明"), 1, "找不到站点格")

    def test_missing_note_does_not_edit_later_cell_note(self):
        self.assert_rejected(("m:test", "missing", "误改"), 1, "找不到 note 字段")

    def test_replaces_target_note_only_and_preserves_raw_layout(self):
        before = self.coverage.read_bytes()
        new_note = '新说明 "引号" \\ 路径\n第二行'
        proc = self.run_script("m:test", "qilin", new_note)
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("写回完成", proc.stdout)
        self.assertIn("复核:", proc.stdout)

        raw = self.coverage.read_text(encoding="utf-8")
        data = json.loads(raw)
        coverage = data["contents"]["m:test"]["coverage"]
        self.assertEqual(coverage["qilin"]["note"], new_note)
        self.assertEqual(coverage["qilin"]["status"], "published_awaiting_review")
        self.assertEqual(coverage["later"]["note"], "后面的格子")
        self.assertNotIn("note", coverage["missing"])
        self.assertEqual(raw.count('"otherTop"'), 2)
        self.assertIn('"otherTop": "keep-one"', raw)
        self.assertIn('"otherTop": "keep-two"', raw)
        self.assertIn("\\n第二行", raw)
        self.assertNotIn("\n第二行", raw)

        backups = list(self.coverage.parent.glob("coverage.json.bak-*"))
        self.assertEqual(len(backups), 1)
        self.assertEqual(backups[0].read_bytes(), before)
        self.assertFalse((self.coverage.parent / "bsend-state.lock").exists())

    def test_two_edits_keep_both_backups_and_no_temp_file(self):
        before = self.coverage.read_bytes()
        first = self.run_script("m:test", "qilin", "第一次")
        self.assertEqual(first.returncode, 0, first.stderr)
        second = self.run_script("m:test", "qilin", "第二次")
        self.assertEqual(second.returncode, 0, second.stderr)

        backups = sorted(self.coverage.parent.glob("coverage.json.bak-*"))
        self.assertEqual(len(backups), 2)
        self.assertEqual([p.read_bytes() for p in backups].count(before), 1)
        self.assertIn("第二次", self.coverage.read_text(encoding="utf-8"))
        self.assertEqual(
            list(self.coverage.parent.glob("coverage.json.tmp-*")), []
        )
        self.assertFalse((self.coverage.parent / "bsend-state.lock").exists())


if __name__ == "__main__":
    unittest.main()