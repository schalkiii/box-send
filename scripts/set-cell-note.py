#!/usr/bin/env python3
r"""按区间改覆盖记录里某一格的 note（不整份重写，保持原换行与重复键原样）。

用法： py -3 scripts\set-cell-note.py m:5826983b00126e58 qilin "新说明"
"""

from __future__ import annotations

import json
import os
import shutil
import sys
import time
from pathlib import Path

from coverage_lock import acquire_coverage_lock

P = Path(os.environ["LOCALAPPDATA"]) / "BoxSend" / "coverage.json"


def _skip_ws(raw: str, pos: int, end: int) -> int:
    while pos < end and raw[pos].isspace():
        pos += 1
    return pos


def _object_end(raw: str, open_brace: int, end: int) -> int:
    """返回从 open_brace 开始的 JSON 对象结束位置（闭括号后一位），找不到返回 -1。"""
    depth = 0
    in_string = False
    pos = open_brace
    while pos < end:
        ch = raw[pos]
        if in_string:
            if ch == "\\":
                pos += 2
                continue
            if ch == '"':
                in_string = False
        elif ch == '"':
            in_string = True
        elif ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return pos + 1
        pos += 1
    return -1


def _find_object_after_key(
    raw: str, quoted_key: str, start: int, end: int
) -> tuple[int, int] | None:
    """在 [start, end) 里找 `"key": { ... }`，返回对象开闭区间。"""
    pos = start
    while pos < end:
        idx = raw.find(quoted_key, pos, end)
        if idx < 0:
            return None
        cursor = _skip_ws(raw, idx + len(quoted_key), end)
        if cursor < end and raw[cursor] == ":":
            cursor = _skip_ws(raw, cursor + 1, end)
            if cursor < end and raw[cursor] == "{":
                obj_end = _object_end(raw, cursor, end)
                if obj_end > 0:
                    return cursor, obj_end
        pos = idx + 1
    return None


def _find_string_value_span(
    raw: str, quoted_key: str, start: int, end: int
) -> tuple[int, int] | None:
    """在 [start, end) 里找 `"key": "value"`，返回值字符串引号起止区间。"""
    pos = start
    while pos < end:
        idx = raw.find(quoted_key, pos, end)
        if idx < 0:
            return None
        cursor = _skip_ws(raw, idx + len(quoted_key), end)
        if cursor < end and raw[cursor] == ":":
            cursor = _skip_ws(raw, cursor + 1, end)
            if cursor < end and raw[cursor] == '"':
                q0 = cursor
                q1 = q0 + 1
                while q1 < end:
                    if raw[q1] == "\\":
                        q1 += 2
                        continue
                    if raw[q1] == '"':
                        return q0, q1 + 1
                    q1 += 1
                return None
        pos = idx + 1
    return None


def main() -> int:
    if len(sys.argv) != 4:
        print("用法：set-cell-note.py <内容键> <站点> <新 note>")
        return 2
    key, site, note = sys.argv[1], sys.argv[2], sys.argv[3]
    raw = P.read_text(encoding="utf-8", newline="")
    entry = _find_object_after_key(raw, json.dumps(key, ensure_ascii=False), 0, len(raw))
    if entry is None:
        print(f"找不到内容键 {key}")
        return 1
    entry_start, entry_end = entry
    cell = _find_object_after_key(
        raw, json.dumps(site, ensure_ascii=False), entry_start, entry_end
    )
    if cell is None or cell[0] > entry_start + 200000:
        print(f"{key} 下找不到站点格 {site}")
        return 1
    cell_start, cell_end = cell
    span = _find_string_value_span(raw, '"note"', cell_start, cell_end)
    if span is None:
        print("找不到 note 字段")
        return 1
    q0, q1 = span
    old = raw[q0:q1]

    bak = P.with_name(f"coverage.json.bak-{time.strftime('%Y%m%d-%H%M%S')}")
    shutil.copy2(P, bak)

    new = json.dumps(note, ensure_ascii=False)
    raw2 = raw[:q0] + new + raw[q1:]
    P.write_text(raw2, encoding="utf-8", newline="")
    print("旧 note:", old)
    print("新 note:", new)
    print(f"写回完成，{len(raw)} -> {len(raw2)} 字节；备份 {bak.name}")

    data = json.loads(P.read_text(encoding="utf-8", errors="replace"))
    cell = data["contents"][key]["coverage"][site]
    print("复核:", json.dumps(cell, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    acquire_coverage_lock(P)
    sys.exit(main())