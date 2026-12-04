#!/usr/bin/env python3
r"""改覆盖记录里某一格的状态、URL 和说明（先备份，失败不写回）。

用法：
  py -3 scripts\set-cell-status.py <内容键> <站点> <状态> "<说明>" ["<详情页 URL>"] ["<目标种 hash>"] [--review-reason "<旧退审文案第一句>"]

状态必须是 index.rs 里的值，例如 other_version / assisted / skipped /
manual_check_pending / published_awaiting_review。旧名 review_pending / pending_review
仍可用，脚本会归一成新名字再写。只动指定站点格，不改其他内容。
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import sys
import time
from pathlib import Path

from coverage_lock import acquire_coverage_lock

P = Path(os.environ["LOCALAPPDATA"]) / "BoxSend" / "coverage.json"
VALID = {
    "seeding",
    "assisted",
    "reseeded",
    "published_checking_seed",
    "manual_check_pending",
    "other_version",
    "same_hash_skip",
    "rejected",
    "miss",
    "wait_source",
    "failed",
    "reseed_draft",
    "skipped",
    "pending_offers",
    "candidate_pending",
    "published_awaiting_review",
    "published_review_rejected",
    "gone_from_site",
}
ALIASES = {
    "verifying": "published_checking_seed",
    "review_pending": "manual_check_pending",
    "pending_review": "published_awaiting_review",
    "review_rejected": "published_review_rejected",
}


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("key")
    ap.add_argument("site")
    ap.add_argument("status")
    ap.add_argument("note")
    ap.add_argument("url", nargs="?", default="")
    ap.add_argument("verify_hash", nargs="?", default="")
    ap.add_argument(
        "--review-reason",
        default="",
        help="重交时页面上那条旧退审文案的第一句；回访看到同一句就只当旧横幅",
    )
    ap.add_argument(
        "--dry-run",
        action="store_true",
        help="只打印将要写入的格子，不备份、不写回",
    )
    args = ap.parse_args()
    key, site, status, note = args.key, args.site, args.status, args.note
    status = ALIASES.get(status, status)
    url, verify_hash = args.url, args.verify_hash
    if status not in VALID:
        print(f"未知状态 {status}")
        return 2

    data = json.loads(P.read_text(encoding="utf-8"))
    entry = data.get("contents", {}).get(key)
    if not entry:
        print(f"找不到内容键 {key}")
        return 1
    cell = entry.get("coverage", {}).get(site)
    if not cell:
        print(f"{key} 下找不到站点格 {site}")
        return 1

    bak = P.with_name(f"coverage.json.bak-{time.strftime('%Y%m%d-%H%M%S')}")
    if not args.dry_run:
        shutil.copy2(P, bak)

    cell["status"] = status
    cell["at"] = int(time.time())
    cell["note"] = note
    # 人工把退审种子改完重交、记成等审核时，留一个时间戳：
    # 青蛙这类站的历史退审横幅不会立刻消失，回访在宽限期内不要把它打回“审核没过”。
    # 同时记下旧文案第一句：之后看到同一句只当旧横幅，换了新原因才打回。
    if status == "published_awaiting_review":
        cell["reviewFixedAt"] = int(time.time())
        if args.review_reason:
            cell["reviewFixedReason"] = args.review_reason
        else:
            cell.pop("reviewFixedReason", None)
    else:
        cell.pop("reviewFixedAt", None)
        cell.pop("reviewFixedReason", None)
    if url:
        cell["url"] = url
    if verify_hash:
        cell["verifyHash"] = verify_hash
    if args.dry_run:
        print(f"[dry-run] 将写回：{key} / {site} -> {status}（未备份、未写盘）")
        print(json.dumps(cell, ensure_ascii=False))
        return 0
    P.write_text(
        json.dumps(data, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline="",
    )
    print(f"写回完成：{key} / {site} -> {status}；备份 {bak.name}")
    print(json.dumps(cell, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    acquire_coverage_lock(P)
    sys.exit(main())
