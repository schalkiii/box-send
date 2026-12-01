#!/usr/bin/env python3
"""调用本地 BDInfo 扫蓝光目录或 ISO，输出最长播放列表的 BDInfo 报告。

BDInfoCLI（https://github.com/tetrahydroc/BDInfoCLI，LGPL-2.1）只作为外部
exe 调用，不把它的代码或二进制打进 BoxSend。若要把 exe 一起分发，需同时
附上 LGPL-2.1 许可证和源码获取方式。

用法：
  py -3 scripts/bdinfo.py --path "D:\\BDMV" --out bdinfo.txt
  py -3 scripts/bdinfo.py --path "D:\\movie.iso" --json
  py -3 scripts/bdinfo.py --path "D:\\BDMV" --playlist 00800.MPLS
  py -3 scripts/bdinfo.py --path "D:\\BDMV" --bdinfo "C:\\Tools\\BDInfo.exe" --dry-run
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

PLAYLIST = re.compile(r"^PLAYLIST:\s*(\S+)", re.IGNORECASE)
LENGTH = re.compile(
    r"^Length:\s*(\d+):([0-5]\d):([0-5]\d(?:\.\d+)?)(?:\s|$)", re.IGNORECASE
)
SIZE = re.compile(r"^Size:\s*([\d,]+)\s+bytes", re.IGNORECASE)
BDINFO_EXE = "BDInfo.exe" if os.name == "nt" else "BDInfo"
CANDIDATES = [
    Path("C:/Tools/BDInfo/BDInfo.exe"),
    Path("C:/CommonTools/BDInfo/BDInfo.exe"),
    Path("C:/CommonTools/BDInfoCLI/BDInfo.exe"),
]


def find_bdinfo(explicit: str = "") -> Path:
    if explicit:
        path = Path(explicit)
        if path.is_file():
            return path.resolve()
        raise SystemExit(f"--bdinfo 指向的文件不存在：{path}")
    env = os.environ.get("BDINFO")
    if env and Path(env).is_file():
        return Path(env).resolve()
    found = shutil.which(BDINFO_EXE) or shutil.which("BDInfo")
    if found:
        return Path(found).resolve()
    for path in CANDIDATES:
        if path.is_file():
            return path.resolve()
    raise SystemExit(
        "找不到 BDInfo；用 --bdinfo 指定 BDInfo.exe，"
        "或设置 BDINFO 环境变量。下载见 https://github.com/tetrahydroc/BDInfoCLI/releases"
    )


def resolve_source(value: str) -> Path:
    path = Path(value)
    if path.is_file():
        if path.suffix.lower() != ".iso":
            raise SystemExit(f"BDInfo 只接受 ISO 或蓝光目录：{path}")
        return path.resolve()
    if not path.is_dir():
        raise SystemExit(f"路径不存在：{path}")
    path = path.resolve()
    if (path / "BDMV").is_dir():
        return path
    if path.name.upper() == "BDMV" and (path / "PLAYLIST").is_dir():
        return path.parent
    if (path / "PLAYLIST").is_dir():
        return path.parent
    raise SystemExit(f"目录里没有 BDMV/PLAYLIST：{path}")


def parse_length(line: str) -> float:
    match = LENGTH.match(line.strip())
    if not match:
        return 0.0
    hours, minutes, seconds = match.groups()
    return int(hours) * 3600 + int(minutes) * 60 + float(seconds)


def parse_size(line: str) -> int:
    match = SIZE.match(line.strip())
    if not match:
        return 0
    try:
        return int(match.group(1).replace(",", ""))
    except ValueError:
        return 0


def playlist_blocks(report: str) -> tuple[list[str], list[dict[str, object]]]:
    """返回 (前缀行, 播放列表块)；块里有 playlist、length、size、lines。"""
    prefix: list[str] = []
    blocks: list[dict[str, object]] = []
    current: dict[str, object] | None = None

    def save() -> None:
        nonlocal current
        if current is None:
            return
        lines = current.get("lines") or []
        length = 0.0
        size = 0
        for line in lines:
            length = max(length, parse_length(str(line)))
            size = max(size, parse_size(str(line)))
        current["length"] = length
        current["size"] = size
        blocks.append(current)
        current = None

    for line in report.replace("\r\n", "\n").replace("\r", "\n").split("\n"):
        match = PLAYLIST.match(line)
        if match:
            save()
            current = {
                "playlist": match.group(1),
                "length": 0.0,
                "size": 0,
                "lines": [line],
            }
            continue
        if current is None:
            prefix.append(line)
        else:
            lines = current["lines"]
            assert isinstance(lines, list)
            lines.append(line)
    save()
    return prefix, blocks


def select_longest_playlist_block(report: str) -> str:
    """保留时长最长的播放列表块；时长相同取体积更大的。找不到就原样返回。"""
    prefix, blocks = playlist_blocks(report)
    if not blocks:
        return report
    best = max(blocks, key=lambda item: (item["length"], item["size"]))
    lines = [*prefix, *(best["lines"] if isinstance(best["lines"], list) else [])]
    return "\n".join(lines).rstrip() + "\n"


def build_command(exe: Path, source: Path, workdir: Path, playlist: str) -> list[str]:
    args = [str(exe)]
    if playlist:
        args.extend(["-m", playlist])
    else:
        args.append("-w")
    args.extend([str(source), str(workdir)])
    return args


def run_bdinfo(
    exe: Path,
    source: Path,
    workdir: Path,
    playlist: str = "",
    timeout: int = 1800,
) -> tuple[str, Path]:
    command = build_command(exe, source, workdir, playlist)
    print("执行：" + subprocess.list2cmdline(command), file=sys.stderr)
    result = subprocess.run(
        command,
        cwd=str(workdir),
        capture_output=True,
        text=True,
        timeout=timeout,
        check=False,
    )
    reports = sorted(
        workdir.glob("BDINFO*.txt"), key=lambda p: p.stat().st_mtime_ns, reverse=True
    )
    if not reports:
        detail = (result.stderr or result.stdout or "")[-1200:]
        raise SystemExit(f"BDInfo 没生成报告（退出码 {result.returncode}）\n{detail}")
    report = reports[0].read_text(encoding="utf-8", errors="replace")
    return report, reports[0]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--path", required=True, help="蓝光根目录（含 BDMV）或 .iso 文件")
    ap.add_argument("--out", help="报告输出文件；不传则打印到标准输出")
    ap.add_argument("--playlist", default="", help="只扫指定播放列表，例如 00800.MPLS")
    ap.add_argument("--bdinfo", default="", help="BDInfo.exe 路径")
    ap.add_argument("--timeout", type=int, default=1800, help="扫描超时秒数（默认 1800）")
    ap.add_argument("--json", action="store_true", help="输出 JSON 摘要")
    ap.add_argument("--dry-run", action="store_true", help="只打印将要执行的命令")
    args = ap.parse_args()

    source = resolve_source(args.path)
    exe = find_bdinfo(args.bdinfo)
    with tempfile.TemporaryDirectory(prefix="bsend-bdinfo-") as tmp:
        workdir = Path(tmp)
        command = build_command(exe, source, workdir, args.playlist)
        if args.dry_run:
            print(subprocess.list2cmdline(command))
            return 0
        report, _report_path = run_bdinfo(
            exe, source, workdir, args.playlist, args.timeout
        )
        selected = select_longest_playlist_block(report)
        _prefix, blocks = playlist_blocks(selected)
        best = max(blocks, key=lambda item: (item["length"], item["size"])) if blocks else {}
        raw_out = ""
        if args.out:
            out = Path(args.out)
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_text(selected, encoding="utf-8", newline="\n")
            raw_out = str(out.with_name(out.stem + ".raw.txt"))
            Path(raw_out).write_text(report, encoding="utf-8", newline="\n")
        if args.json:
            print(
                json.dumps(
                    {
                        "ok": True,
                        "source": str(source),
                        "bdinfo": str(exe),
                        "raw_report": raw_out,
                        "playlist": best.get("playlist", ""),
                        "length_seconds": best.get("length", 0),
                        "size_bytes": best.get("size", 0),
                        "out": str(args.out) if args.out else "",
                    },
                    ensure_ascii=False,
                )
            )
        elif not args.out:
            sys.stdout.write(selected)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
