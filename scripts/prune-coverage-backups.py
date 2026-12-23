#!/usr/bin/env python3
r"""清理覆盖记录旁边的旧备份 `coverage.json.bak-*`（默认只演练，不删除）。

背景：`set-cell-status.py`、`set-cell-note.py`、`migrate-coverage-status-names.py`
等脚本每次改写 `coverage.json` 前都会另存一份同目录备份，名字形如
`coverage.json.bak-YYYYmmdd-HHMMSS`；备份只增不减，长期运行会堆到上百份。
本脚本只按「保留最新 N 份 + 可选的时间门槛」清理这种自动命名备份，
手工命名的备份（如 `coverage.json.bak-20261123-reattach`）默认不动。

用法：
  py -3 scripts\prune-coverage-backups.py                 # 演练：只打印将删哪些
  py -3 scripts\prune-coverage-backups.py --keep 20 --older-than 7
  py -3 scripts\prune-coverage-backups.py --apply         # 真正删除
  py -3 scripts\prune-coverage-backups.py --json          # 给脚本消费

只删 `coverage.json.bak-*` 普通文件，不碰 `coverage.json` 本身，也不碰符号链接或目录。
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import time
from dataclasses import dataclass
from pathlib import Path

# 自动备份名由 coverage_lock.backup_file 生成：`<原名>.bak-<YYYYmmdd-HHMMSS>`，
# 同秒重名再追加 `-1`、`-2`……；其余带自定义标签的备份视为手工命名。
AUTO_BACKUP_RE = re.compile(r"^coverage\.json\.bak-\d{8}-\d{6}(-\d+)?$")
BACKUP_GLOB = "coverage.json.bak-*"


@dataclass
class BackupFile:
    path: Path
    size: int
    mtime: float

    @property
    def name(self) -> str:
        return self.path.name


def default_data_dir() -> Path | None:
    base = os.environ.get("LOCALAPPDATA")
    if not base:
        return None
    return Path(base) / "BoxSend"


def collect_backups(dir_path: Path) -> tuple[list[BackupFile], list[BackupFile]]:
    """扫描目录，返回（自动命名备份，手工命名备份），各自按修改时间从新到旧排序。"""
    auto: list[BackupFile] = []
    named: list[BackupFile] = []
    for path in dir_path.glob(BACKUP_GLOB):
        if path.is_symlink() or not path.is_file():
            continue
        try:
            st = path.stat()
        except OSError:
            continue
        entry = BackupFile(path=path, size=st.st_size, mtime=st.st_mtime)
        if AUTO_BACKUP_RE.match(path.name):
            auto.append(entry)
        else:
            named.append(entry)
    auto.sort(key=_sort_key, reverse=True)
    named.sort(key=_sort_key, reverse=True)
    return auto, named


def _sort_key(entry: BackupFile) -> tuple[float, str]:
    return (entry.mtime, entry.name)


@dataclass
class PrunePlan:
    kept_by_count: list[BackupFile]
    kept_by_age: list[BackupFile]
    named_protected: list[BackupFile]
    prunable: list[BackupFile]


def plan_prune(
    auto: list[BackupFile],
    named: list[BackupFile],
    keep: int,
    older_than_days: float,
    include_named: bool,
    now: float,
) -> PrunePlan:
    """决定保留/删除哪些备份。`keep` 份最新的永远保留；其余还要满足时间门槛才删。"""
    pool = list(auto) + (list(named) if include_named else [])
    pool.sort(key=_sort_key, reverse=True)
    kept_by_count = pool[:keep]
    rest = pool[keep:]
    if older_than_days > 0:
        cutoff = now - older_than_days * 86400
        kept_by_age = [b for b in rest if b.mtime >= cutoff]
        prunable = [b for b in rest if b.mtime < cutoff]
    else:
        kept_by_age = []
        prunable = list(rest)
    return PrunePlan(
        kept_by_count=kept_by_count,
        kept_by_age=kept_by_age,
        named_protected=[] if include_named else list(named),
        prunable=prunable,
    )


def human_size(num_bytes: int) -> str:
    """把字节数写成易读单位（1024 进制）；0 写 `0 B`。"""
    if num_bytes <= 0:
        return "0 B"
    value = float(num_bytes)
    for unit in ("B", "KB", "MB", "GB", "TB"):
        if value < 1024 or unit == "TB":
            if unit == "B":
                return f"{int(value)} B"
            return f"{value:.1f} {unit}"
        value /= 1024
    return f"{num_bytes} B"  # pragma: no cover - 循环内必返回


def format_mtime(mtime: float) -> str:
    return time.strftime("%Y-%m-%d %H:%M", time.localtime(mtime))


def delete_backups(prunable: list[BackupFile]) -> tuple[list[str], list[dict[str, str]]]:
    deleted: list[str] = []
    failed: list[dict[str, str]] = []
    for entry in prunable:
        try:
            entry.path.unlink()
            deleted.append(entry.name)
        except FileNotFoundError:
            # 并行清理或人工删掉了同一条：结果一致，不算失败。
            deleted.append(entry.name)
        except OSError as exc:
            failed.append({"name": entry.name, "error": str(exc)})
    return deleted, failed


def build_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(
        description="清理 coverage.json 旁边的旧备份（默认演练，不删除）"
    )
    ap.add_argument(
        "--dir",
        default="",
        help=r"BoxSend 数据目录；默认 %%LOCALAPPDATA%%\BoxSend",
    )
    ap.add_argument(
        "--keep",
        type=int,
        default=20,
        help="无条件保留最新的 N 份（默认 20；0 表示不按份数保留）",
    )
    ap.add_argument(
        "--older-than",
        type=int,
        default=0,
        dest="older_than",
        help="只清理超过 N 天没改过的备份（默认 0 = 不按时间限制）",
    )
    ap.add_argument(
        "--include-named",
        action="store_true",
        help="连手工命名的 coverage.json.bak-* 一起按同样规则清理（默认不碰）",
    )
    ap.add_argument("--apply", action="store_true", help="真正删除；不带只演练")
    ap.add_argument("--json", action="store_true", help="输出 JSON")
    return ap


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.keep < 0:
        print("--keep 不能是负数")
        return 2
    if args.older_than < 0:
        print("--older-than 不能是负数")
        return 2

    dir_path = Path(args.dir) if args.dir else default_data_dir()
    if dir_path is None:
        print("没有 LOCALAPPDATA 环境变量：请用 --dir 指定 BoxSend 数据目录")
        return 2
    if not dir_path.is_dir():
        print(f"数据目录不存在：{dir_path}")
        return 2
    if not (dir_path / "coverage.json").is_file():
        print(f"目录里没有 coverage.json，可能指错了数据目录：{dir_path}；拒绝清理备份")
        return 2

    auto, named = collect_backups(dir_path)
    now = time.time()
    plan = plan_prune(
        auto=auto,
        named=named,
        keep=args.keep,
        older_than_days=float(args.older_than),
        include_named=args.include_named,
        now=now,
    )
    prunable = plan.prunable
    kept_by_age = plan.kept_by_age
    named_protected = plan.named_protected
    kept_by_count = plan.kept_by_count
    all_backups = auto + named
    total_bytes = sum(b.size for b in all_backups)
    prunable_bytes = sum(b.size for b in prunable)
    named_bytes = sum(b.size for b in named)

    deleted: list[str] = []
    failed: list[dict[str, str]] = []
    if args.apply and prunable:
        deleted, failed = delete_backups(prunable)

    exit_code = 1 if failed else 0
    if args.json:
        body = {
            "dir": str(dir_path),
            "keep": args.keep,
            "olderThanDays": args.older_than,
            "includeNamed": args.include_named,
            "apply": args.apply,
            "existing": {
                "total": len(all_backups),
                "auto": len(auto),
                "named": len(named),
                "bytes": total_bytes,
                "namedBytes": named_bytes,
            },
            "keptByCount": len(kept_by_count),
            "keptByAge": len(kept_by_age),
            "namedProtected": len(named_protected),
            "prunable": len(prunable),
            "prunableBytes": prunable_bytes,
            "prunableItems": [
                {
                    "name": b.name,
                    "sizeBytes": b.size,
                    "modifiedAt": format_mtime(b.mtime),
                }
                for b in prunable
            ],
            "deleted": deleted,
            "failed": failed,
        }
        print(json.dumps(body, ensure_ascii=False, indent=2))
        return exit_code

    print(f"数据目录：{dir_path}")
    print(
        f"覆盖备份共 {len(all_backups)} 份（自动命名 {len(auto)}、手工命名 {len(named)}），"
        f"合计 {human_size(total_bytes)}；手工命名备份占 {human_size(named_bytes)}"
    )
    rules = [f"保留最新 {args.keep} 份"]
    if args.older_than > 0:
        rules.append(f"其余只删超过 {args.older_than} 天的")
    if not args.include_named:
        rules.append("手工命名的不动（需要时加 --include-named）")
    print("规则：" + "；".join(rules))
    if not prunable:
        print("没有可清理的旧备份")
        return exit_code
    verb = "已删除" if args.apply else "预计删除"
    print(
        f"{verb} {len(prunable)} 份旧备份，释放 {human_size(prunable_bytes)}"
        + ("" if args.apply else "；加 --apply 才真正删除")
    )
    for entry in prunable[:10]:
        print(f"  {entry.name}（{human_size(entry.size)}，{format_mtime(entry.mtime)}）")
    if len(prunable) > 10:
        print(f"  另 {len(prunable) - 10} 份看 --json")
    for item in failed:
        print(f"删除失败：{item['name']}：{item['error']}")
    return exit_code


if __name__ == "__main__":
    sys.exit(main())
