#!/usr/bin/env python3
"""set-cell-status.py：候选状态可写、dry-run 不碰盘。"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "set-cell-status.py"


class SetCellStatusTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.coverage = self.root / "BoxSend" / "coverage.json"
        self.coverage.parent.mkdir(parents=True)
        self.original = {
            "contents": {
                "m:test": {
                    "name": "Test.Release",
                    "coverage": {
                        "audiences": {
                            "status": "posted_unresolved",
                            "note": "旧记录",
                            "url": "https://audiences.me/details.php?id=1",
                        }
                    },
                }
            }
        }
        self.coverage.write_text(
            json.dumps(self.original, ensure_ascii=False), encoding="utf-8"
        )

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

    def test_dry_run_reports_without_writing_or_backup(self):
        before = self.coverage.read_bytes()
        proc = self.run_script(
            "m:test",
            "audiences",
            "candidate_pending",
            "候选已提交",
            "https://audiences.me/details.php?id=753959",
            "--dry-run",
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("[dry-run]", proc.stdout)
        self.assertEqual(self.coverage.read_bytes(), before)
        self.assertEqual(list(self.coverage.parent.glob("coverage.json.bak-*")), [])

    def test_dry_run_does_not_wait_for_or_touch_other_writers_lock(self):
        lock = self.coverage.parent / "bsend-state.lock"
        lock_body = "pid=999999\ntoken=other-writer\n"
        lock.write_text(lock_body, encoding="ascii")
        before = self.coverage.read_bytes()
        proc = self.run_script(
            "m:test",
            "audiences",
            "candidate_pending",
            "候选已提交",
            "--dry-run",
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("[dry-run]", proc.stdout)
        self.assertEqual(self.coverage.read_bytes(), before)
        self.assertEqual(lock.read_text(encoding="ascii"), lock_body)
        self.assertEqual(list(self.coverage.parent.glob("coverage.json.bak-*")), [])

    def test_candidate_pending_is_written_and_backed_up(self):
        proc = self.run_script(
            "m:test",
            "audiences",
            "candidate_pending",
            "候选已提交",
            "https://audiences.me/details.php?id=753959",
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        text = self.coverage.read_text(encoding="utf-8")
        data = json.loads(text)
        self.assertEqual(
            text, json.dumps(data, ensure_ascii=False, separators=(",", ":"))
        )
        cell = data["contents"]["m:test"]["coverage"]["audiences"]
        self.assertEqual(cell["status"], "candidate_pending")
        self.assertEqual(cell["note"], "候选已提交")
        self.assertEqual(cell["url"], "https://audiences.me/details.php?id=753959")
        self.assertNotIn("reviewFixedAt", cell)
        backups = list(self.coverage.parent.glob("coverage.json.bak-*"))
        self.assertEqual(len(backups), 1)

    def test_two_edits_keep_both_backups_and_no_temp_file(self):
        first = self.run_script(
            "m:test", "audiences", "candidate_pending", "第一次"
        )
        self.assertEqual(first.returncode, 0, first.stderr)
        second = self.run_script(
            "m:test", "audiences", "assisted", "第二次"
        )
        self.assertEqual(second.returncode, 0, second.stderr)

        backups = sorted(self.coverage.parent.glob("coverage.json.bak-*"))
        self.assertEqual(len(backups), 2)
        self.assertEqual(
            list(self.coverage.parent.glob("coverage.json.tmp-*")), []
        )
        self.assertFalse((self.coverage.parent / "bsend-state.lock").exists())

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

    def test_unknown_status_exits_2_without_backup_or_write(self):
        self.assert_rejected(
            ("m:test", "audiences", "not_a_real_status", "错误输入"),
            2,
            "未知状态",
        )

    def test_missing_required_args_exits_2_without_backup_or_write(self):
        self.assert_rejected(("m:test", "audiences"), 2, "usage:")

    def test_unknown_content_key_exits_1_without_backup_or_write(self):
        self.assert_rejected(
            ("m:missing", "audiences", "candidate_pending", "候选已提交"),
            1,
            "找不到内容键",
        )

    def test_unknown_site_cell_exits_1_without_backup_or_write(self):
        self.assert_rejected(
            ("m:test", "missing_site", "candidate_pending", "候选已提交"),
            1,
            "找不到站点格",
        )

    def test_review_reason_kept_for_awaiting_review_and_cleared_after(self):
        proc = self.run_script(
            "m:test",
            "audiences",
            "published_awaiting_review",
            "已重交",
            "https://audiences.me/details.php?id=2",
            "",
            "--review-reason",
            "审核不通过，原因：封面位置错误",
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        cell = json.loads(self.coverage.read_text(encoding="utf-8"))[
            "contents"
        ]["m:test"]["coverage"]["audiences"]
        self.assertEqual(cell["status"], "published_awaiting_review")
        self.assertIsInstance(cell["reviewFixedAt"], int)
        self.assertEqual(cell["reviewFixedReason"], "审核不通过，原因：封面位置错误")

        proc = self.run_script(
            "m:test",
            "audiences",
            "assisted",
            "已辅种",
            "https://audiences.me/details.php?id=3",
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        cell = json.loads(self.coverage.read_text(encoding="utf-8"))[
            "contents"
        ]["m:test"]["coverage"]["audiences"]
        self.assertEqual(cell["status"], "assisted")
        self.assertNotIn("reviewFixedAt", cell)
        self.assertNotIn("reviewFixedReason", cell)


if __name__ == "__main__":
    unittest.main()
