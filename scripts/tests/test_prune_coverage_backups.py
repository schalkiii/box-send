#!/usr/bin/env python3
"""prune-coverage-backups.py：默认演练不删盘、只清自动命名旧备份。"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "prune-coverage-backups.py"


class PruneCoverageBackupsTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.coverage = self.dir / "coverage.json"
        self.coverage.write_text('{"contents":{}}', encoding="utf-8")

    def add_backup(self, stamp: str, days_ago: float, size: int = 100) -> Path:
        path = self.dir / f"coverage.json.bak-{stamp}"
        path.write_bytes(b"x" * size)
        mtime = time.time() - days_ago * 86400
        os.utime(path, (mtime, mtime))
        return path

    def run_script(self, *args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [sys.executable, str(SCRIPT), "--dir", str(self.dir), *args],
            text=True,
            capture_output=True,
            check=False,
        )

    def run_json(self, *args: str) -> tuple[int, dict]:
        result = self.run_script("--json", *args)
        self.assertTrue(result.stdout.strip(), result.stderr)
        return result.returncode, json.loads(result.stdout)

    def test_dry_run_lists_prunable_without_deleting(self) -> None:
        backups = [
            self.add_backup("20261220-010000", 3),
            self.add_backup("20261221-010000", 2),
            self.add_backup("20261222-010000", 1),
            self.add_backup("20261223-010000", 0.1),
        ]
        code, body = self.run_json("--keep", "2")
        self.assertEqual(code, 0)
        self.assertFalse(body["apply"])
        self.assertEqual(body["prunable"], 2)
        self.assertEqual(
            sorted(item["name"] for item in body["prunableItems"]),
            ["coverage.json.bak-20261220-010000", "coverage.json.bak-20261221-010000"],
        )
        self.assertEqual(body["deleted"], [])
        self.assertEqual(body["existing"]["total"], 4)
        self.assertEqual(body["existing"]["auto"], 4)
        for path in backups:
            self.assertTrue(path.exists(), "演练不能删任何文件")
        self.assertTrue(self.coverage.exists())

    def test_apply_deletes_only_beyond_keep(self) -> None:
        old1 = self.add_backup("20261220-010000", 3)
        old2 = self.add_backup("20261221-010000", 2)
        keep1 = self.add_backup("20261222-010000", 1)
        keep2 = self.add_backup("20261223-010000", 0.1)
        code, body = self.run_json("--keep", "2", "--apply")
        self.assertEqual(code, 0)
        self.assertTrue(body["apply"])
        self.assertEqual(
            sorted(body["deleted"]),
            ["coverage.json.bak-20261220-010000", "coverage.json.bak-20261221-010000"],
        )
        self.assertEqual(body["failed"], [])
        self.assertFalse(old1.exists())
        self.assertFalse(old2.exists())
        self.assertTrue(keep1.exists())
        self.assertTrue(keep2.exists())
        self.assertTrue(self.coverage.exists(), "只清备份，不能碰 coverage.json")

    def test_older_than_keeps_recent_leftovers(self) -> None:
        self.add_backup("20261222-200000", 0.1)
        self.add_backup("20261222-190000", 0.2)
        self.add_backup("20261222-180000", 0.3)
        recent_leftover = self.add_backup("20261222-170000", 1)
        old = self.add_backup("20261212-170000", 10)
        code, body = self.run_json("--keep", "3", "--older-than", "7", "--apply")
        self.assertEqual(code, 0)
        self.assertEqual(body["keptByCount"], 3)
        self.assertEqual(body["keptByAge"], 1)
        self.assertEqual(body["prunable"], 1)
        self.assertEqual(body["deleted"], ["coverage.json.bak-20261212-170000"])
        self.assertFalse(old.exists())
        self.assertTrue(recent_leftover.exists(), "未超过时间门槛的不能删")

    def test_named_backups_are_protected_by_default(self) -> None:
        named = self.add_backup("20261123-reattach", 30)
        old_auto = self.add_backup("20261220-010000", 3)
        new_auto = self.add_backup("20261223-010000", 0.1)
        code, body = self.run_json("--keep", "1", "--apply")
        self.assertEqual(code, 0)
        self.assertEqual(body["namedProtected"], 1)
        self.assertEqual(body["deleted"], ["coverage.json.bak-20261220-010000"])
        self.assertTrue(named.exists(), "手工命名备份默认不能删")
        self.assertTrue(new_auto.exists())
        self.assertFalse(old_auto.exists())

    def test_include_named_allows_pruning_named_backups(self) -> None:
        named = self.add_backup("20261123-reattach", 30)
        new_auto = self.add_backup("20261223-010000", 0.1)
        code, body = self.run_json("--keep", "1", "--include-named", "--apply")
        self.assertEqual(code, 0)
        self.assertEqual(body["namedProtected"], 0)
        self.assertEqual(body["deleted"], ["coverage.json.bak-20261123-reattach"])
        self.assertFalse(named.exists())
        self.assertTrue(new_auto.exists())

    def test_default_keep_is_twenty(self) -> None:
        for i in range(25):
            self.add_backup(f"20261201-{i:06d}", days_ago=25 - i)
        code, body = self.run_json()
        self.assertEqual(code, 0)
        self.assertEqual(body["keep"], 20)
        self.assertEqual(body["keptByCount"], 20)
        self.assertEqual(body["prunable"], 5)

    def test_refuses_directory_without_coverage_json(self) -> None:
        other = Path(self.tmp.name) / "wrong"
        other.mkdir()
        backup = other / "coverage.json.bak-20261220-010000"
        backup.write_bytes(b"x")
        result = subprocess.run(
            [sys.executable, str(SCRIPT), "--dir", str(other), "--apply"],
            text=True,
            capture_output=True,
            check=False,
        )
        self.assertEqual(result.returncode, 2)
        self.assertIn("coverage.json", result.stdout)
        self.assertTrue(backup.exists(), "指错目录时不能删任何东西")

    def test_rejects_negative_options(self) -> None:
        self.assertEqual(self.run_script("--keep", "-1").returncode, 2)
        self.assertEqual(self.run_script("--older-than", "-1").returncode, 2)

    def test_human_output_switches_verb_after_apply(self) -> None:
        self.add_backup("20261220-010000", 3)
        self.add_backup("20261223-010000", 0.1)
        dry = self.run_script("--keep", "1")
        self.assertEqual(dry.returncode, 0)
        self.assertIn("预计删除 1 份", dry.stdout)
        self.assertIn("--apply", dry.stdout)
        real = self.run_script("--keep", "1", "--apply")
        self.assertEqual(real.returncode, 0)
        self.assertIn("已删除 1 份", real.stdout)
        self.assertNotIn("另 1 份", real.stdout)


if __name__ == "__main__":
    unittest.main()
