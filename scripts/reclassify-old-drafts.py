#!/usr/bin/env python3
"""把历史“批量测试清理/旧草稿”失败项从 failed 改成 skipped。

这些不是站点拒绝，只是早先批量演练留下的草稿；继续挂在 failed 里会掩盖真实失败。
只动 note 命中旧草稿字样的格子，一次备份，不改 URL。
"""
from __future__ import annotations

import json
import os
from pathlib import Path

from coverage_lock import (
    acquire_coverage_lock,
    atomic_write_text,
    backup_file,
    compact_json_text,
)

BASE = Path(os.environ["LOCALAPPDATA"]) / "BoxSend"
PATH = BASE / "coverage.json"
MARKERS = ("旧草稿", "清理", "批量测试", "程序化流程测试")


def main() -> int:
    acquire_coverage_lock(PATH)
    data = json.loads(PATH.read_text(encoding="utf-8"))
    changed = 0
    for key, entry in data.get("contents", {}).items():
        for site, cell in entry.get("coverage", {}).items():
            if cell.get("status") != "failed":
                continue
            note = str(cell.get("note", ""))
            if not any(m in note for m in MARKERS):
                continue
            cell["status"] = "skipped"
            cell["note"] = "早先批量演练留下的旧草稿，不是站点拒绝；要发需重新生成草稿"
            changed += 1
            print(f"{key} / {site}")
    if not changed:
        print("没有需要改的格子")
        return 0
    bak = backup_file(PATH, "bak")
    atomic_write_text(PATH, compact_json_text(data))
    print(f"改 {changed} 格；备份 {bak.name}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
