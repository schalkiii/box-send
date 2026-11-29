#!/usr/bin/env python3
"""和 bsend 共用 coverage.json 的跨进程写锁。

Rust 端锁文件是数据目录下的 `bsend-state.lock`；这里用同一个名字，
避免手工脚本在 followup / autopost 写覆盖记录时插进去整份覆盖。
进程退出由 atexit 释放；超过 2 小时未更新的锁视为崩溃残留，自动接管。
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

    def acquire(self) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        deadline = time.time() + self.wait_secs
        while True:
            try:
                fd = os.open(self.path, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
                try:
                    os.write(fd, f"pid={os.getpid()}\n".encode("ascii"))
                finally:
                    os.close(fd)
                return
            except FileExistsError:
                try:
                    age = time.time() - self.path.stat().st_mtime
                except FileNotFoundError:
                    continue
                if age > STALE_SECS:
                    try:
                        self.path.unlink()
                    except FileNotFoundError:
                        pass
                    continue
                if time.time() >= deadline:
                    raise SystemExit(
                        f"已有长任务在跑（锁文件 {self.path}）。"
                        "确认没有 bsend/GUI 进程后删除该文件再重试"
                    )
                time.sleep(0.5)

    def release(self) -> None:
        try:
            self.path.unlink()
        except FileNotFoundError:
            pass


def acquire_coverage_lock(coverage_path: Path, wait_secs: float = 20.0) -> CoverageLock:
    lock = CoverageLock(coverage_path, wait_secs)
    lock.acquire()
    atexit.register(lock.release)
    return lock
