#!/usr/bin/env python3
"""migrate-coverage-status-names.py：演练不写盘，写回原子替换且备份可回放。"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "migrate-coverage-status-names.py"


class MigrateStatusNamesTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        self.coverage = self.root / "coverage.json"
        self.original = {
            "contents": {
                "m:test": {
                    "coverage": {
                        "a": {"status": "verifying", "note": "keep"},
                        "b": {"status": "assisted", "note": "keep too"},
                    }
                }
            }
        }
        self.coverage.write_text(
            json.dumps(self.original, ensure_ascii=False), encoding="utf-8"
        )

    def run_script(self, *args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [sys.executable, str(SCRIPT), "--path", str(self.coverage), *args],
            text=True,
            capture_output=True,
            check=False,
        )

    def test_dry_run_does_not_write_or_backup(self) -> None:
        before = self.coverage.read_bytes()
        proc = self.run_script()
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("演练结束", proc.stdout)
        self.assertEqual(self.coverage.read_bytes(), before)
        self.assertEqual(list(self.root.glob("coverage.json.before-status-rename-*")), [])

    def test_apply_rewrites_and_keeps_backup(self) -> None:
        proc = self.run_script("--apply")
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("写回完成", proc.stdout)
        text = self.coverage.read_text(encoding="utf-8")
        data = json.loads(text)
        self.assertEqual(
            text, json.dumps(data, ensure_ascii=False, separators=(",", ":"))
        )
        cells = data["contents"]["m:test"]["coverage"]
        self.assertEqual(cells["a"]["status"], "published_checking_seed")
        self.assertEqual(cells["a"]["note"], "keep")
        self.assertEqual(cells["b"], {"status": "assisted", "note": "keep too"})
        backups = list(self.root.glob("coverage.json.before-status-rename-*"))
        self.assertEqual(len(backups), 1)
        self.assertEqual(
            json.loads(backups[0].read_text(encoding="utf-8")), self.original
        )
        self.assertEqual(list(self.root.glob("coverage.json.tmp-*")), [])
        self.assertFalse((self.root / "bsend-state.lock").exists())


if __name__ == "__main__":
    unittest.main()