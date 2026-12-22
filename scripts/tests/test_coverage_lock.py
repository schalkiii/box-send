#!/usr/bin/env python3
"""coverage_lock.py 的行为测试：真实建锁、跨进程互斥、陈旧锁接管、释放。"""

from __future__ import annotations

import importlib
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

coverage_lock = importlib.import_module("coverage_lock")


TAKEOVER_CHILD_CODE = """
import json
import sys
import time
from pathlib import Path

coverage = Path(sys.argv[1])
ready = Path(sys.argv[2])
start = Path(sys.argv[3])
finish = Path(sys.argv[4])
sys.path.insert(0, sys.argv[5])
from coverage_lock import acquire_coverage_lock

ready.write_text("ready", encoding="ascii")
deadline = time.time() + 5
while not start.exists() and time.time() < deadline:
    time.sleep(0.01)

lock = None
try:
    lock = acquire_coverage_lock(coverage, wait_secs=1)
    print(json.dumps({"acquired": True, "token": lock.token}), flush=True)
    deadline = time.time() + 5
    while not finish.exists() and time.time() < deadline:
        time.sleep(0.01)
except SystemExit as exc:
    print(json.dumps({"acquired": False, "error": str(exc)}), flush=True)
finally:
    if lock is not None:
        lock.release()
"""


def wait_for(predicate, timeout: float = 5.0) -> bool:
    deadline = time.time() + timeout
    while time.time() < deadline:
        if predicate():
            return True
        time.sleep(0.01)
    return predicate()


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

    def test_heartbeat_refreshes_held_lock_and_stops_after_takeover(self) -> None:
        lock = coverage_lock.acquire_coverage_lock(
            self.coverage, wait_secs=0, heartbeat_secs=0.05
        )
        try:
            before = self.lock_path.stat().st_mtime_ns
            self.assertTrue(
                wait_for(
                    lambda: self.lock_path.stat().st_mtime_ns > before,
                    timeout=2,
                ),
                "持锁期间心跳应刷新锁文件时间",
            )
            self.lock_path.write_text(
                "pid=999\ntoken=other-owner\n", encoding="ascii"
            )
            # 给正在跑的那一次心跳留出收尾时间，再取稳定后的时间戳。
            time.sleep(0.2)
            replaced = self.lock_path.stat().st_mtime_ns
            time.sleep(0.3)
            self.assertEqual(
                self.lock_path.stat().st_mtime_ns,
                replaced,
                "锁被接管后，旧持有者的心跳不能给新锁续命",
            )
        finally:
            lock.release()

    def test_heartbeat_refresh_is_serialized_with_takeover(self) -> None:
        lock = coverage_lock.acquire_coverage_lock(
            self.coverage, wait_secs=0, heartbeat_secs=0
        )
        old = time.time() - coverage_lock.STALE_SECS - 60
        os.utime(self.lock_path, (old, old))
        before = self.lock_path.stat().st_mtime_ns
        entered = threading.Event()
        resume = threading.Event()
        real_has_token = lock._has_token

        def paused_has_token() -> bool:
            entered.set()
            if not resume.wait(timeout=5):
                raise TimeoutError("测试没有恢复心跳线程")
            return real_has_token()

        with patch.object(lock, "_has_token", side_effect=paused_has_token):
            worker = threading.Thread(target=lock._heartbeat_tick)
            worker.start()
            try:
                self.assertTrue(entered.wait(timeout=5), "心跳没有进入 token 复核")
                with self.assertRaises(SystemExit):
                    lock._take_over_stale()
                self.assertEqual(
                    self.lock_path.read_text(encoding="ascii"),
                    f"pid={os.getpid()}\ntoken={lock.token}\n",
                    "心跳持有边车锁期间接管不得改主锁",
                )
            finally:
                resume.set()
                worker.join(timeout=5)
        self.assertGreater(
            self.lock_path.stat().st_mtime_ns,
            before,
            "心跳恢复后应刷新自己的锁",
        )
        lock.release()

    def test_heartbeat_skips_when_guard_busy_and_resumes(self) -> None:
        lock = coverage_lock.acquire_coverage_lock(
            self.coverage, wait_secs=0, heartbeat_secs=0
        )
        old = time.time() - coverage_lock.STALE_SECS - 60
        os.utime(self.lock_path, (old, old))
        before = self.lock_path.stat().st_mtime_ns
        with lock._mutation_guard():
            self.assertTrue(lock._heartbeat_tick(), "边车忙不能当成失锁")
            self.assertEqual(
                self.lock_path.stat().st_mtime_ns,
                before,
                "边车被占用时心跳必须跳过本轮，不能强刷",
            )
        self.assertTrue(lock._heartbeat_tick())
        self.assertGreater(
            self.lock_path.stat().st_mtime_ns,
            before,
            "边车释放后心跳应恢复正常刷新",
        )
        lock.release()

    def test_release_keeps_lock_replaced_by_another_owner(self) -> None:
        lock = coverage_lock.acquire_coverage_lock(self.coverage, wait_secs=0)
        self.lock_path.write_text(
            "pid=999\ntoken=other-owner\n", encoding="utf-8"
        )
        lock.release()
        self.assertTrue(self.lock_path.exists(), "旧持有者不能删掉接管者的新锁")

    def test_release_and_takeover_are_serialized(self) -> None:
        lock = coverage_lock.acquire_coverage_lock(self.coverage, wait_secs=0)
        entered = threading.Event()
        resume = threading.Event()
        real_has_token = lock._has_token

        def paused_has_token() -> bool:
            entered.set()
            if not resume.wait(timeout=5):
                raise TimeoutError("测试没有恢复释放线程")
            return real_has_token()

        with (
            patch.object(lock, "_has_token", side_effect=paused_has_token),
            ThreadPoolExecutor(max_workers=1) as pool,
        ):
            worker = pool.submit(lock.release)
            try:
                self.assertTrue(
                    entered.wait(timeout=5), "释放线程没有进入 token 复核"
                )
                with self.assertRaises(SystemExit):
                    lock._take_over_stale()
                self.assertTrue(
                    real_has_token(), "接管不得在释放持锁期间改主锁"
                )
            finally:
                resume.set()
            worker.result(timeout=5)
        self.assertFalse(self.lock_path.exists())
        self.assertFalse(
            self.lock_path.with_name("bsend-state.lock.takeover").exists()
        )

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
            [sys.executable, "-B", "-u", "-c", holder_code],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            deadline = time.time() + 15
            while time.time() < deadline and not self.lock_path.exists():
                if proc.poll() is not None:
                    _, stderr = proc.communicate()
                    self.fail(
                        f"持锁子进程提前退出（exit={proc.returncode}）：{stderr}"
                    )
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
            if proc.stderr is not None:
                proc.stderr.close()

    def test_dead_owner_pid_is_stale_before_age_timeout(self) -> None:
        self.lock_path.write_text(
            "pid=99999\ntoken=crashed\n", encoding="ascii"
        )
        # 锁刚写过、远没到 2 小时：只有 PID 死亡这一条线索。
        self.assertTrue(
            coverage_lock._is_stale(
                self.lock_path, alive=lambda _: False
            )
        )
        self.assertFalse(
            coverage_lock._is_stale(self.lock_path, alive=lambda _: True)
        )

        self.lock_path.write_text(
            f"pid={os.getpid()}\ntoken=self\n", encoding="ascii"
        )
        self.assertFalse(
            coverage_lock._is_stale(
                self.lock_path, alive=lambda _: False
            ),
            "自己的 PID 不能按进程存活线索接管",
        )
        self.lock_path.write_text("token=no-pid\n", encoding="ascii")
        self.assertFalse(
            coverage_lock._is_stale(
                self.lock_path, alive=lambda _: False
            ),
            "读不出 PID 时不能猜成陈旧锁",
        )

    def test_acquire_takes_over_lock_from_dead_pid_before_timeout(self) -> None:
        self.lock_path.write_text(
            "pid=99999\ntoken=crashed\n", encoding="ascii"
        )
        with patch("coverage_lock.process_is_alive", return_value=False):
            lock = coverage_lock.acquire_coverage_lock(
                self.coverage, wait_secs=0
            )
            try:
                self.assertIn(
                    f"token={lock.token}",
                    self.lock_path.read_text(encoding="ascii"),
                )
            finally:
                lock.release()
        self.assertFalse(self.lock_path.exists())

        # 同一份新鲜锁，若 PID 仍活着则必须保守等待，不能抢。
        self.lock_path.write_text(
            "pid=99999\ntoken=runner\n", encoding="ascii"
        )
        with (
            patch("coverage_lock.process_is_alive", return_value=True),
            self.assertRaises(SystemExit),
        ):
            coverage_lock.acquire_coverage_lock(self.coverage, wait_secs=0)
        self.assertEqual(
            self.lock_path.read_text(encoding="ascii"),
            "pid=99999\ntoken=runner\n",
        )

    def test_process_is_alive_fails_closed_on_windows_and_linux(self) -> None:
        with (
            patch("coverage_lock.sys.platform", "win32"),
            patch(
                "coverage_lock.subprocess.check_output",
                return_value='"python.exe","1234","0"',
            ) as run,
        ):
            self.assertTrue(coverage_lock.process_is_alive(1234))
            self.assertFalse(coverage_lock.process_is_alive(9999))
            self.assertIn("PID eq 1234", run.call_args_list[0].args[0][2])
        with (
            patch("coverage_lock.sys.platform", "win32"),
            patch(
                "coverage_lock.subprocess.check_output",
                side_effect=OSError("tasklist missing"),
            ),
        ):
            self.assertTrue(
                coverage_lock.process_is_alive(1234),
                "探测失败时必须按还活着处理",
            )
        with (
            patch("coverage_lock.sys.platform", "linux"),
            patch("coverage_lock.Path.exists", return_value=True),
        ):
            self.assertTrue(coverage_lock.process_is_alive(1234))
        with patch("coverage_lock.sys.platform", "darwin"):
            self.assertTrue(coverage_lock.process_is_alive(1234))

    def test_stale_lock_is_taken_over(self) -> None:
        self.lock_path.write_text("pid=99999\n", encoding="utf-8")
        old = time.time() - coverage_lock.STALE_SECS - 60
        os.utime(self.lock_path, (old, old))
        lock = coverage_lock.acquire_coverage_lock(self.coverage, wait_secs=0)
        try:
            self.assertTrue(self.lock_path.exists())
            self.assertIn("pid=", self.lock_path.read_text(encoding="utf-8"))
            leftovers = list(
                self.lock_path.parent.glob("bsend-state.lock.stale-*")
            )
            self.assertEqual(leftovers, [], "接管后不能留下陈旧锁临时文件")
            self.assertFalse(
                self.lock_path.with_name("bsend-state.lock.takeover").exists()
            )
        finally:
            lock.release()
        self.assertFalse(self.lock_path.exists())

    def test_takeover_rechecks_and_keeps_fresh_lock(self) -> None:
        self.lock_path.write_text("pid=99999\n", encoding="utf-8")
        old = time.time() - coverage_lock.STALE_SECS - 60
        os.utime(self.lock_path, (old, old))
        takeover_path = self.lock_path.with_name("bsend-state.lock.takeover")
        # 用当前进程 PID 表示“新持有者仍活着”；伪造的死 PID 会被 PID 存活判定当成陈旧锁，
        # 和 Rust lock.rs 的 takeover_rechecks_staleness_and_keeps_fresh_lock 夹具一致。
        fresh_body = f"pid={os.getpid()}\ntoken=fresh-owner\n"
        real_open = os.open

        def open_guard_after_new_lock(path, flags, *args, **kwargs):
            if Path(path) == takeover_path:
                self.lock_path.write_text(fresh_body, encoding="ascii")
            return real_open(path, flags, *args, **kwargs)

        with patch(
            "coverage_lock.os.open", side_effect=open_guard_after_new_lock
        ):
            lock = coverage_lock.CoverageLock(self.coverage, wait_secs=0)
            with self.assertRaises(SystemExit):
                lock.acquire()

        self.assertEqual(
            self.lock_path.read_text(encoding="ascii"), fresh_body
        )
        self.assertFalse(takeover_path.exists())
        self.assertEqual(
            list(self.lock_path.parent.glob("bsend-state.lock.stale-*")), []
        )

    def test_recent_takeover_guard_belongs_to_another_process(self) -> None:
        stale_body = "pid=99999\ntoken=stale-owner\n"
        self.lock_path.write_text(stale_body, encoding="ascii")
        old = time.time() - coverage_lock.STALE_SECS - 60
        os.utime(self.lock_path, (old, old))
        takeover_path = self.lock_path.with_name("bsend-state.lock.takeover")
        takeover_path.write_text("pid=88888\n", encoding="ascii")

        lock = coverage_lock.CoverageLock(self.coverage, wait_secs=0)
        with self.assertRaises(SystemExit):
            lock.acquire()

        self.assertEqual(
            self.lock_path.read_text(encoding="ascii"), stale_body
        )
        self.assertEqual(
            takeover_path.read_text(encoding="ascii"), "pid=88888\n"
        )
        self.assertEqual(
            list(self.lock_path.parent.glob("bsend-state.lock.stale-*")), []
        )

    def test_stale_takeover_guard_fails_closed_without_deletion(self) -> None:
        self.lock_path.write_text("pid=99999\n", encoding="utf-8")
        old = time.time() - coverage_lock.STALE_SECS - 60
        os.utime(self.lock_path, (old, old))
        takeover_path = self.lock_path.with_name("bsend-state.lock.takeover")
        takeover_path.write_text("pid=88888\n", encoding="ascii")
        guard_old = time.time() - 61
        os.utime(takeover_path, (guard_old, guard_old))

        with self.assertRaises(SystemExit) as ctx:
            coverage_lock.acquire_coverage_lock(self.coverage, wait_secs=0)

        self.assertIn("接管边车已存在", str(ctx.exception))
        self.assertEqual(
            takeover_path.read_text(encoding="ascii"), "pid=88888\n"
        )
        self.assertEqual(
            self.lock_path.read_text(encoding="utf-8"), "pid=99999\n"
        )
        self.assertEqual(
            list(self.lock_path.parent.glob("bsend-state.lock.stale-*")), []
        )

    def test_concurrent_takeovers_leave_one_owner_no_sidecars(self) -> None:
        self.lock_path.write_text("pid=99999\n", encoding="utf-8")
        old = time.time() - coverage_lock.STALE_SECS - 60
        os.utime(self.lock_path, (old, old))
        start = self.lock_path.with_name("start-takeover")
        finish = self.lock_path.with_name("finish-takeover")
        processes = []
        outputs = {}
        ready_paths = []
        for index in range(2):
            ready = self.lock_path.with_name(f"ready-takeover-{index}")
            ready_paths.append(ready)
            processes.append(subprocess.Popen(
                [
                    sys.executable, "-B", "-u", "-c", TAKEOVER_CHILD_CODE,
                    str(self.coverage), str(ready), str(start), str(finish),
                    str(SCRIPTS),
                ],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            ))

        try:
            self.assertTrue(
                wait_for(lambda: all(path.exists() for path in ready_paths))
            )
            start.touch()
            self.assertTrue(
                wait_for(
                    lambda: any(proc.poll() is not None for proc in processes),
                    timeout=3,
                ),
                "拿到锁的进程应保持持有，另一个进程应及时退出",
            )
            finish.touch()

            payloads = []
            for index, proc in enumerate(processes):
                stdout, stderr = proc.communicate(timeout=5)
                outputs[index] = (stdout, stderr)
                self.assertEqual(proc.returncode, 0, stderr)
                payloads.append(json.loads(stdout))
            self.assertEqual(
                sorted(item["acquired"] for item in payloads), [False, True]
            )
        finally:
            finish.touch(exist_ok=True)
            for proc in processes:
                if proc.poll() is None:
                    proc.terminate()
            for index, proc in enumerate(processes):
                if index in outputs:
                    continue
                try:
                    proc.communicate(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.communicate(timeout=5)
            self.assertFalse(self.lock_path.exists())
            self.assertFalse(
                self.lock_path.with_name("bsend-state.lock.takeover").exists()
            )
            self.assertEqual(
                list(
                    self.lock_path.parent.glob("bsend-state.lock.stale-*")
                ),
                []
            )


class AtomicWriteAndBackupTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="bsend-write-test-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        self.path = self.root / "coverage.json"

    def test_atomic_write_leaves_original_when_replace_fails(self) -> None:
        self.path.write_text('{"old": true}\n', encoding="utf-8")
        with (
            patch.object(
                coverage_lock.os, "replace", side_effect=OSError("disk full")
            ),
            self.assertRaises(OSError),
        ):
            coverage_lock.atomic_write_text(self.path, '{"new": true}\n')
        self.assertEqual(
            self.path.read_text(encoding="utf-8"), '{"old": true}\n'
        )
        self.assertEqual(list(self.root.glob("coverage.json.tmp-*")), [])

    def test_atomic_write_replaces_and_cleans_temp_file(self) -> None:
        self.path.write_text('{"old": true}\n', encoding="utf-8")
        coverage_lock.atomic_write_text(self.path, '{"new": true}\n')
        self.assertEqual(
            self.path.read_text(encoding="utf-8"), '{"new": true}\n'
        )
        self.assertEqual(list(self.root.glob("coverage.json.tmp-*")), [])

    def test_backup_file_never_overwrites_same_second_backup(self) -> None:
        self.path.write_text("before\n", encoding="utf-8")
        with patch.object(
            coverage_lock.time, "strftime", return_value="20261216-120000"
        ):
            first = coverage_lock.backup_file(self.path, "bak")
            self.path.write_text("after\n", encoding="utf-8")
            second = coverage_lock.backup_file(self.path, "bak")
        self.assertNotEqual(first, second)
        self.assertEqual(first.read_text(encoding="utf-8"), "before\n")
        self.assertEqual(second.read_text(encoding="utf-8"), "after\n")
        self.assertEqual(
            second.name, "coverage.json.bak-20261216-120000-1"
        )


if __name__ == "__main__":
    unittest.main()
