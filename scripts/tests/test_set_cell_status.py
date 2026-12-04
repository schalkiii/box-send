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

    def test_candidate_pending_is_written_and_backed_up(self):
        proc = self.run_script(
            "m:test",
            "audiences",
            "candidate_pending",
            "候选已提交",
            "https://audiences.me/details.php?id=753959",
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        data = json.loads(self.coverage.read_text(encoding="utf-8"))
        cell = data["contents"]["m:test"]["coverage"]["audiences"]
        self.assertEqual(cell["status"], "candidate_pending")
        self.assertEqual(cell["note"], "候选已提交")
        self.assertEqual(cell["url"], "https://audiences.me/details.php?id=753959")
        self.assertNotIn("reviewFixedAt", cell)
        backups = list(self.coverage.parent.glob("coverage.json.bak-*"))
        self.assertEqual(len(backups), 1)


if __name__ == "__main__":
    unittest.main()
