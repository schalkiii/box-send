#!/usr/bin/env python3
"""和 bsend 共用 coverage.json 的跨进程写锁。

Rust 端锁文件是数据目录下的 `bsend-state.lock`；这里用同一个名字，
避免手工脚本在 followup / autopost 写覆盖记录时插进去整份覆盖。
进程退出由 atexit 释放；超过 2 小时未更新的锁视为崩溃残留，自动接管。
锁文件同时写 pid 和一次性 token；释放时只删自己 token 的那把，避免旧进程误删接管者的新锁。
接管由 `.takeover` 边车锁串行化，拿到边车锁后再次确认主锁仍陈旧才改名；
边车锁存在时失败关闭，避免两个进程同时清理旧边车后都进入临界区。
"""

from __future__ import annotations

import atexit
import os
import time
from contextlib import contextmanager
from pathlib import Path

STALE_SECS = 2 * 3600


def _is_stale(path: Path) -> bool:
    try:
        return time.time() - path.stat().st_mtime > STALE_SECS
    except FileNotFoundError:
        return False


class CoverageLock:
    def __init__(self, coverage_path: Path, wait_secs: float = 20.0) -> None:
        self.path = coverage_path.with_name("bsend-state.lock")
        self.wait_secs = wait_secs
        self.token = f"{os.getpid()}-{time.time_ns()}"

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
                return
            except FileExistsError:
                try:
                    age = time.time() - self.path.stat().st_mtime
                except FileNotFoundError:
                    continue
                if age > STALE_SECS and (
                    self._take_over_stale() or not self.path.exists()
                ):
                    continue
                if time.time() >= deadline:
                    raise SystemExit(
                        f"已有长任务在跑（锁文件 {self.path}）。"
                        "确认没有 bsend/GUI 进程后删除该文件再重试"
                    )
                time.sleep(0.5)

    @contextmanager
    def _mutation_guard(self):
        guard_path = self.path.with_name(f"{self.path.name}.takeover")
        guard_token = f"{self.token}-guard"
        try:
            fd = os.open(guard_path, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
        except FileExistsError:
            raise SystemExit(
                f"锁接管边车已存在（{guard_path}）。确认没有 bsend/脚本进程后，"
                "先删除该边车再重试；程序不自动删除，避免误删新持有者的锁"
            )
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
        try:
            yield
        finally:
            try:
                content = guard_path.read_text(encoding="ascii")
            except FileNotFoundError:
                content = ""
            if any(
                line.strip() == f"token={guard_token}"
                for line in content.splitlines()
            ):
                guard_path.unlink(missing_ok=True)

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
    coverage_path: Path, wait_secs: float = 20.0
) -> CoverageLock:
    lock = CoverageLock(coverage_path, wait_secs)
    lock.acquire()
    atexit.register(lock.release)
    return lock
