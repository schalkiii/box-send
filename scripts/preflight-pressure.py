#!/usr/bin/env python3
"""批量发种前只读检查本机内存和 qB 响应，给出建议的 scanConcurrency。

只看不写：不改 qB 全局参数、不改 BoxSend 配置。内存或 qB 响应不理想时，
建议把 `assist.scanConcurrency` 降下来，或者把这一轮批量拆小。
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import time
from pathlib import Path

import requests

BASE = Path(os.environ.get("LOCALAPPDATA") or Path.home() / "AppData/Local") / "BoxSend"
UA = "BoxSend-pressure-check/1.0"


class MemoryStatusEx(ctypes.Structure):
    _fields_ = [
        ("dwLength", ctypes.c_ulong),
        ("dwMemoryLoad", ctypes.c_ulong),
        ("ullTotalPhys", ctypes.c_ulonglong),
        ("ullAvailPhys", ctypes.c_ulonglong),
        ("ullTotalPageFile", ctypes.c_ulonglong),
        ("ullAvailPageFile", ctypes.c_ulonglong),
        ("ullTotalVirtual", ctypes.c_ulonglong),
        ("ullAvailVirtual", ctypes.c_ulonglong),
        ("ullAvailExtendedVirtual", ctypes.c_ulonglong),
    ]


def available_memory_gb() -> float | None:
    """返回可用物理内存 GB；不支持的平台返回 None。"""
    if os.name == "nt":
        status = MemoryStatusEx()
        status.dwLength = ctypes.sizeof(MemoryStatusEx)
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status)):
            return status.ullAvailPhys / (1024**3)
        return None
    meminfo = Path("/proc/meminfo")
    if meminfo.is_file():
        for line in meminfo.read_text(encoding="ascii", errors="replace").splitlines():
            if line.startswith("MemAvailable:"):
                parts = line.split()
                if len(parts) >= 2:
                    return int(parts[1]) / (1024**2)
    return None


def qb_latency_ms(base: str, username: str, password: str, timeout: float = 8.0) -> float:
    """登录后读一次 qB 版本和一条种子，返回总耗时毫秒。"""
    session = requests.Session()
    session.headers.update({"User-Agent": UA})
    started = time.monotonic()
    session.post(
        base.rstrip("/") + "/api/v2/auth/login",
        data={"username": username, "password": password},
        timeout=timeout,
    ).raise_for_status()
    session.get(base.rstrip("/") + "/api/v2/app/version", timeout=timeout).raise_for_status()
    session.get(
        base.rstrip("/") + "/api/v2/torrents/info",
        params={"limit": 1},
        timeout=timeout,
    ).raise_for_status()
    return (time.monotonic() - started) * 1000


def suggest_concurrency(
    base: int,
    free_gb: float | None,
    qb_ms: float | None,
    *,
    min_free_gb: float = 2.0,
    max_qb_ms: float = 2000.0,
    max_concurrency: int = 12,
) -> tuple[int, list[str]]:
    suggested = max(1, min(base, max_concurrency))
    reasons: list[str] = []
    if free_gb is not None and free_gb < min_free_gb:
        suggested = max(1, suggested // 2)
        reasons.append(f"可用内存 {free_gb:.1f} GB 低于 {min_free_gb:.1f} GB")
    if qb_ms is not None and qb_ms > max_qb_ms:
        suggested = max(1, suggested // 2)
        reasons.append(f"qB 响应 {qb_ms:.0f} ms 高于 {max_qb_ms:.0f} ms")
    if not reasons:
        reasons.append("内存和 qB 响应正常")
    return suggested, reasons


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--config", default=str(BASE / "boxsend.json"))
    ap.add_argument("--base-concurrency", type=int, default=6, help="当前配置的 scanConcurrency")
    ap.add_argument("--min-free-gb", type=float, default=2.0)
    ap.add_argument("--max-qb-ms", type=float, default=2000.0)
    ap.add_argument("--max-concurrency", type=int, default=12)
    ap.add_argument("--skip-qb", action="store_true", help="只查内存，不登录 qB")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    free_gb = available_memory_gb()
    qb_ms: float | None = None
    warning = ""
    if not args.skip_qb:
        try:
            cfg = json.loads(Path(args.config).read_text(encoding="utf-8"))
            downloader = cfg["downloader"]
            qb_ms = qb_latency_ms(
                str(downloader["url"]),
                str(downloader["username"]),
                str(downloader["password"]),
            )
        except Exception as exc:  # noqa: BLE001 - 只读检查失败不应中断批量
            warning = f"qB 检查失败：{exc}"
    suggested, reasons = suggest_concurrency(
        args.base_concurrency,
        free_gb,
        qb_ms,
        min_free_gb=args.min_free_gb,
        max_qb_ms=args.max_qb_ms,
        max_concurrency=args.max_concurrency,
    )
    payload = {
        "ok": not warning and suggested >= args.base_concurrency,
        "free_memory_gb": None if free_gb is None else round(free_gb, 2),
        "qb_latency_ms": None if qb_ms is None else round(qb_ms, 1),
        "base_concurrency": args.base_concurrency,
        "suggested_concurrency": suggested,
        "reasons": reasons,
        "warning": warning,
    }
    if args.json:
        print(json.dumps(payload, ensure_ascii=False))
    else:
        print(f"可用内存：{payload['free_memory_gb']} GB")
        print(f"qB 响应：{payload['qb_latency_ms']} ms")
        print(f"建议 scanConcurrency：{suggested}（当前 {args.base_concurrency}）")
        for reason in reasons:
            print(f"  - {reason}")
        if warning:
            print(f"  - {warning}")
    return 0 if payload["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
