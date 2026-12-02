#!/usr/bin/env python3
r"""把 coverage.json 里的旧覆盖状态名改成新名字（默认演练，--apply 才写）。

旧名 -> 新名：
  verifying      -> published_checking_seed
  review_pending -> manual_check_pending
  pending_review -> published_awaiting_review
  review_rejected -> published_review_rejected

只改 `contents.*.coverage.*.status`，不动 note、URL、hash 和时间。
写入前备份成 coverage.json.before-status-rename-<时间>，并和 bsend 共用写锁。
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import time
from collections import Counter
from pathlib import Path

from coverage_lock import acquire_coverage_lock

DEFAULT_PATH = Path(os.environ["LOCALAPPDATA"]) / "BoxSend" / "coverage.json"

RENAME = {
    "verifying": "published_checking_seed",
    "review_pending": "manual_check_pending",
    "pending_review": "published_awaiting_review",
    "review_rejected": "published_review_rejected",
}


def statuses(data: dict) -> Counter[tuple[str, str]]:
    counts: Counter[tuple[str, str]] = Counter()
    for entry in data.get("contents", {}).values():
        for cell in entry.get("coverage", {}).values():
            old = cell.get("status")
            if old in RENAME:
                counts[(old, RENAME[old])] += 1
    return counts


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--path", type=Path, default=DEFAULT_PATH)
    ap.add_argument("--apply", action="store_true", help="真的写回；不加只演练")
    args = ap.parse_args()
    path: Path = args.path

    data = json.loads(path.read_text(encoding="utf-8"))
    counts = statuses(data)
    total = sum(counts.values())
    if not counts:
        print("没有需要改名的旧状态")
        return 0
    for (old, new), count in sorted(counts.items()):
        print(f"{old} -> {new}: {count}")
    print(f"合计 {total} 格")
    if not args.apply:
        print("演练结束；加 --apply 才写回")
        return 0

    acquire_coverage_lock(path)
    # 拿锁后重读，避免演练和写回之间 bsend 又写了新内容。
    data = json.loads(path.read_text(encoding="utf-8"))
    counts = statuses(data)
    bak = path.with_name(f"coverage.json.before-status-rename-{time.strftime('%Y%m%d-%H%M%S')}")
    shutil.copy2(path, bak)
    for entry in data.get("contents", {}).values():
        for cell in entry.get("coverage", {}).values():
            old = cell.get("status")
            if old in RENAME:
                cell["status"] = RENAME[old]
    tmp = path.with_suffix(".json.tmp-status-rename")
    tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="")
    os.replace(tmp, path)
    print(f"写回完成；备份 {bak.name}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
