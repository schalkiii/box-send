#!/usr/bin/env python3
"""和 bsend 共用 coverage.json 的跨进程写锁。

Rust 端锁文件是数据目录下的 `bsend-state.lock`；这里用同一个名字，
避免手工脚本在 followup / autopost 写覆盖记录时插进去整份覆盖。
进程退出由 atexit 释放；超过 2 小时未更新的锁视为崩溃残留，自动接管。
锁文件同时写 pid 和一次性 token；释放时只删自己 token 的那把，避免旧进程误删接管者的新锁。
陈旧锁先原子改名再重试创建，两个进程同时接管时只有一个能改名成功，不会互删新锁。
"""

from __future__ import annotations

import atexit
import os
import time
from pathlib import Path

STALE_SECS = 2 * 3600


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
                if age > STALE_SECS:
                    self._take_over_stale()
                    continue
                if time.time() >= deadline:
                    raise SystemExit(
                        f"已有长任务在跑（锁文件 {self.path}）。"
                        "确认没有 bsend/GUI 进程后删除该文件再重试"
                    )
                time.sleep(0.5)

    def _take_over_stale(self) -> None:
        """把陈旧锁原子改名到唯一名字，再删除改名后的文件。

        改名是抢占点：同一把陈旧锁只有一个进程能改名成功。另一个进程
        会看到文件已消失或新锁已建立，不会把接管者刚建的新锁删掉。
        """
        stale = self.path.with_name(f"{self.path.name}.stale-{self.token}")
        try:
            os.rename(self.path, stale)
        except FileNotFoundError:
            return
        try:
            stale.unlink()
        except FileNotFoundError:
            pass

    def release(self) -> None:
        # 锁可能已经被当残留接管、换成别人的锁；只删自己 token 的那把
        try:
            content = self.path.read_text(encoding="ascii")
        except FileNotFoundError:
            return
        want = f"token={self.token}"
        if not any(line.strip() == want for line in content.splitlines()):
            return
        try:
            self.path.unlink()
        except FileNotFoundError:
            pass


def acquire_coverage_lock(coverage_path: Path, wait_secs: float = 20.0) -> CoverageLock:
    lock = CoverageLock(coverage_path, wait_secs)
    lock.acquire()
    atexit.register(lock.release)
    return lock
