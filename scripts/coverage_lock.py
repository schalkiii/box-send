#!/usr/bin/env python3
"""和 bsend 共用 coverage.json 的跨进程写锁。

Rust 端锁文件是数据目录下的 `bsend-state.lock`；这里用同一个名字，
避免手工脚本在 followup / autopost 写覆盖记录时插进去整份覆盖。
进程退出由 atexit 释放；持锁期间每 60 秒刷新一次锁文件时间，
避免超过 2 小时的长任务被误判成崩溃残留。超过 2 小时未更新、或锁里记录的进程已不存在时
视为崩溃残留，自动接管；进程号可能被复用，所以仍活着时保守等待满 2 小时（与 Rust `lock.rs` 一致）。
锁文件同时写 pid 和一次性 token；释放时只删自己 token 的那把，避免旧进程误删接管者的新锁。
接管、释放和心跳刷新都由 `.takeover` 边车锁串行化：心跳必须在边车锁内复核 token 再刷新时间，
否则旧持有者可能在接管者换锁后把新锁续命（与 Rust `lock.rs` 的 `touch_owned` 对齐）。
边车锁存在时接管/释放失败关闭，避免两个进程同时清理旧边车后都进入临界区；心跳只跳过本轮。
"""

from __future__ import annotations

import atexit
import json
import os
import shutil
import subprocess
import sys
import threading
import time
from contextlib import contextmanager
from pathlib import Path

STALE_SECS = 2 * 3600
HEARTBEAT_SECS = 60.0


class GuardBusy(Exception):
    """边车锁正被别的线程/进程占用；接管与释放失败关闭，心跳跳过本轮。"""

    def __init__(self, guard_path: Path) -> None:
        super().__init__(f"锁接管边车已存在：{guard_path}")
        self.guard_path = guard_path


def compact_json_text(data: object) -> str:
    """把 JSON 写成紧凑明文，和 Rust 的 coverage.json 落盘格式保持一致。"""
    return json.dumps(data, ensure_ascii=False, separators=(",", ":"))


def atomic_write_text(path: Path, text: str, newline: str = "") -> None:
    """Write text to a same-directory temporary file, then replace target."""
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f"{path.name}.tmp-{os.getpid()}-{time.time_ns()}")
    try:
        with open(tmp, "w", encoding="utf-8", newline=newline) as handle:
            handle.write(text)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp, path)
    except BaseException:
        tmp.unlink(missing_ok=True)
        raise


def backup_file(path: Path, label: str = "bak") -> Path:
    """Copy path to a unique same-directory backup, never reusing a name."""
    stamp = time.strftime("%Y%m%d-%H%M%S")
    base = path.with_name(f"{path.name}.{label}-{stamp}")
    candidate = base
    counter = 1
    while candidate.exists():
        candidate = path.with_name(f"{base.name}-{counter}")
        counter += 1
    try:
        shutil.copy2(path, candidate)
    except BaseException:
        candidate.unlink(missing_ok=True)
        raise
    return candidate


def lock_owner_pid(path: Path) -> int | None:
    try:
        content = path.read_text(encoding="ascii")
    except (OSError, UnicodeDecodeError):
        return None
    for line in content.splitlines():
        text = line.strip()
        if text.startswith("pid="):
            try:
                return int(text[4:].strip())
            except ValueError:
                return None
    return None


def process_is_alive(pid: int) -> bool:
    """查不到就按还活着处理，绝不误抢别人的锁（与 Rust lock.rs 一致）。"""
    if sys.platform == "win32":
        try:
            output = subprocess.check_output(
                ["tasklist", "/FI", f"PID eq {pid}", "/NH", "/FO", "CSV"],
                text=True,
                errors="replace",
                timeout=10,
            )
        except (OSError, subprocess.SubprocessError):
            return True
        return f'"{pid}"' in output
    if sys.platform == "linux":
        return Path(f"/proc/{pid}").exists()
    return True


def _is_stale(path: Path, alive=None) -> bool:
    if alive is None:
        alive = process_is_alive
    try:
        age = time.time() - path.stat().st_mtime
    except FileNotFoundError:
        return False
    if age > STALE_SECS:
        return True
    pid = lock_owner_pid(path)
    if pid is not None and pid != os.getpid() and pid > 0:
        return not alive(pid)
    return False


class CoverageLock:
    def __init__(
        self,
        coverage_path: Path,
        wait_secs: float = 20.0,
        heartbeat_secs: float = HEARTBEAT_SECS,
    ) -> None:
        self.path = coverage_path.with_name("bsend-state.lock")
        self.wait_secs = wait_secs
        self.heartbeat_secs = heartbeat_secs
        self.token = f"{os.getpid()}-{time.time_ns()}"
        self._heartbeat_stop = threading.Event()
        self._heartbeat_thread: threading.Thread | None = None

    def acquire(self) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        deadline = time.time() + self.wait_secs
        while True:
            try:
                fd = os.open(self.path, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
                try:
                    body = f"pid={os.getpid()}\ntoken={self.token}\n"
                    os.write(fd, body.encode("ascii"))
                finally:
                    os.close(fd)
                self._start_heartbeat()
                return
            except FileExistsError:
                if not self.path.exists():
                    continue
                if _is_stale(self.path) and (
                    self._take_over_stale() or not self.path.exists()
                ):
                    continue
                if time.time() >= deadline:
                    raise SystemExit(
                        f"已有长任务在跑（锁文件 {self.path}）。"
                        "确认没有 bsend/GUI 进程后删除该文件再重试"
                    )
                time.sleep(0.5)

    def _start_heartbeat(self) -> None:
        if self.heartbeat_secs <= 0:
            return
        self._heartbeat_stop.clear()
        self._heartbeat_thread = threading.Thread(
            target=self._heartbeat_loop,
            name="bsend-lock-heartbeat",
            daemon=True,
        )
        self._heartbeat_thread.start()

    def _heartbeat_loop(self) -> None:
        # 和接管/释放共用边车锁：复核 token 与刷新时间必须在同一临界区里，
        # 锁被接管后立即停手，不能给新持有者续命。
        while not self._heartbeat_stop.wait(self.heartbeat_secs):
            if not self._heartbeat_tick():
                return

    def _heartbeat_tick(self) -> bool:
        """在边车锁内复核 token 并刷新主锁时间；返回是否仍持有主锁。"""
        try:
            guard_token = self._acquire_mutation_guard()
        except GuardBusy:
            # 边车正被释放/接管占用：跳过本轮，不能视为失锁，也不能强刷。
            return True
        try:
            if not self._has_token():
                return False
            os.utime(self.path, None)
            return True
        except FileNotFoundError:
            return False
        except OSError:
            # 临时文件系统错误不能让持锁线程崩掉；下一轮再试。
            return True
        finally:
            self._release_mutation_guard(guard_token)

    def _stop_heartbeat(self) -> None:
        self._heartbeat_stop.set()
        thread = self._heartbeat_thread
        if thread is not None and thread.is_alive():
            thread.join(timeout=max(1.0, self.heartbeat_secs * 2))
        self._heartbeat_thread = None

    def _acquire_mutation_guard(self) -> str:
        guard_path = self.path.with_name(f"{self.path.name}.takeover")
        guard_token = f"{self.token}-guard"
        try:
            fd = os.open(guard_path, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
        except FileExistsError:
            raise GuardBusy(guard_path) from None
        try:
            body = f"pid={os.getpid()}\ntoken={guard_token}\n".encode("ascii")
            try:
                written = os.write(fd, body)
            finally:
                os.close(fd)
            if written != len(body):
                raise OSError("边车锁 token 写入不完整")
        except BaseException:
            guard_path.unlink(missing_ok=True)
            raise
        return guard_token

    def _release_mutation_guard(self, guard_token: str) -> None:
        guard_path = self.path.with_name(f"{self.path.name}.takeover")
        try:
            content = guard_path.read_text(encoding="ascii")
        except FileNotFoundError:
            content = ""
        if any(
            line.strip() == f"token={guard_token}"
            for line in content.splitlines()
        ):
            guard_path.unlink(missing_ok=True)

    @contextmanager
    def _mutation_guard(self):
        try:
            guard_token = self._acquire_mutation_guard()
        except GuardBusy as exc:
            raise SystemExit(
                f"锁接管边车已存在（{exc.guard_path}）。确认没有 bsend/脚本进程后，"
                "先删除该边车再重试；程序不自动删除，避免误删新持有者的锁"
            ) from None
        try:
            yield
        finally:
            self._release_mutation_guard(guard_token)

    def _has_token(self) -> bool:
        try:
            content = self.path.read_text(encoding="ascii")
        except FileNotFoundError:
            return False
        return any(
            line.strip() == f"token={self.token}"
            for line in content.splitlines()
        )

    def _take_over_stale(self) -> bool:
        """在边车锁保护下重新确认陈旧状态，返回是否实际移走了旧锁。"""
        with self._mutation_guard():
            # 首次判断后，别的进程可能已经接管并建好新锁；不能继续抢。
            if not _is_stale(self.path):
                return False
            stale = self.path.with_name(
                f"{self.path.name}.stale-{self.token}"
            )
            try:
                os.rename(self.path, stale)
            except FileNotFoundError:
                return False
            stale.unlink(missing_ok=True)
            return True

    def release(self) -> None:
        self._stop_heartbeat()
        # 释放与接管共用边车锁；锁可能已被换成别人的，先复核 token 再改名。
        if not self.path.exists():
            return
        try:
            with self._mutation_guard():
                if not self._has_token():
                    return
                stale = self.path.with_name(
                    f"{self.path.name}.stale-{self.token}"
                )
                try:
                    os.rename(self.path, stale)
                except FileNotFoundError:
                    return
                stale.unlink(missing_ok=True)
        except FileNotFoundError:
            # 临时目录已清理时 atexit 不再尝试建边车。
            return


def acquire_coverage_lock(
    coverage_path: Path,
    wait_secs: float = 20.0,
    heartbeat_secs: float = HEARTBEAT_SECS,
) -> CoverageLock:
    lock = CoverageLock(coverage_path, wait_secs, heartbeat_secs)
    lock.acquire()
    atexit.register(lock.release)
    return lock
