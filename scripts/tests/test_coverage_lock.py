#!/usr/bin/env python3
"""coverage_lock.py 的行为测试：真实建锁、跨进程互斥、陈旧锁接管、释放。"""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

import coverage_lock  # noqa: E402


class CoverageLockTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="bsend-lock-test-")
        self.addCleanup(self._tmp.cleanup)
        self.coverage = Path(self._tmp.name) / "coverage.json"
        self.coverage.write_text("{}", encoding="utf-8")
        self.lock_path = self.coverage.with_name("bsend-state.lock")

    def test_acquire_writes_pid_and_release_removes_lock(self) -> None:
        lock = coverage_lock.acquire_coverage_lock(self.coverage, wait_secs=0)
        try:
            self.assertTrue(self.lock_path.exists())
            body = self.lock_path.read_text(encoding="utf-8")
            self.assertIn("pid=", body)
            self.assertIn("token=", body)
        finally:
            lock.release()
        self.assertFalse(self.lock_path.exists())
        # 重复释放不能报错，atexit 会再调一次
        lock.release()

    def test_release_does_not_remove_a_lock_replaced_by_another_owner(self) -> None:
        lock = coverage_lock.acquire_coverage_lock(self.coverage, wait_secs=0)
        self.lock_path.write_text("pid=999\ntoken=other-owner\n", encoding="utf-8")
        lock.release()
        self.assertTrue(self.lock_path.exists(), "旧持有者不能删掉接管者的新锁")

    def test_second_process_reports_running_task(self) -> None:
        holder_code = (
            "import sys, time\n"
            f"sys.path.insert(0, {str(SCRIPTS)!r})\n"
            "from pathlib import Path\n"
            "from coverage_lock import acquire_coverage_lock\n"
            f"lock = acquire_coverage_lock(Path({str(self.coverage)!r}), 3)\n"
            "print('held', flush=True)\n"
            "time.sleep(30)\n"
        )
        proc = subprocess.Popen(
            [sys.executable, "-c", holder_code],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            deadline = time.time() + 5
            while time.time() < deadline and not self.lock_path.exists():
                time.sleep(0.02)
            if not self.lock_path.exists():
                proc.kill()
                _, stderr = proc.communicate(timeout=5)
                self.fail(f"持锁子进程没有启动：{stderr}")
            with self.assertRaises(SystemExit) as ctx:
                coverage_lock.acquire_coverage_lock(self.coverage, wait_secs=0)
            self.assertIn("已有长任务在跑", str(ctx.exception))
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=5)

    def test_stale_lock_is_taken_over(self) -> None:
        self.lock_path.write_text("pid=99999\n", encoding="utf-8")
        old = time.time() - coverage_lock.STALE_SECS - 60
        os.utime(self.lock_path, (old, old))
        lock = coverage_lock.acquire_coverage_lock(self.coverage, wait_secs=0)
        try:
            self.assertTrue(self.lock_path.exists())
            self.assertIn("pid=", self.lock_path.read_text(encoding="utf-8"))
            leftovers = list(self.lock_path.parent.glob("bsend-state.lock.stale-*"))
            self.assertEqual(leftovers, [], "接管后不能留下陈旧锁临时文件")
        finally:
            lock.release()


if __name__ == "__main__":
    unittest.main()
