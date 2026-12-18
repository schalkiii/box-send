#!/usr/bin/env python3
r"""肉丝（PeerGo）上传接口只读检查：不提交，只核对会话、权限、分类和种子边界。

用法：
  python scripts\rousi-upload-check.py
  python scripts\rousi-upload-check.py --torrent 某个.torrent --screenshot 图1.jpg --screenshot 图2.jpg

肉丝上传页是纯前端 SPA，纯 HTTP 看不到表单控件；真正的提交接口是
`POST /api/v1/torrents`（multipart）。本脚本只做 GET 和本地文件检查，输出一份
提交前的字段预览；不会发 POST，也不会把 CSRF 写进输出。
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path
from typing import Any

import requests

BASE_URL = "https://rousi.pro"
HOST = "rousi.pro"
TORRENT_LIMIT = 16 * 1024 * 1024
SCREENSHOT_LIMIT = 6
IMAGE_SUFFIXES = {".jpg", ".jpeg", ".png", ".webp", ".gif"}


class BVal:
    """bencode 值和它在原始字节里的区间；info hash 必须按原始区间算。"""

    __slots__ = ("end", "start", "value")

    def __init__(self, value: Any, start: int, end: int) -> None:
        self.value = value
        self.start = start
        self.end = end


def bdecode(data: bytes, start: int = 0) -> BVal:
    if start >= len(data):
        raise ValueError("bencode 提前结束")
    tag = data[start : start + 1]
    if tag == b"i":
        end = data.index(b"e", start)
        return BVal(int(data[start + 1 : end]), start, end + 1)
    if tag == b"l":
        index = start + 1
        items: list[BVal] = []
        while data[index : index + 1] != b"e":
            item = bdecode(data, index)
            items.append(item)
            index = item.end
        return BVal(items, start, index + 1)
    if tag == b"d":
        index = start + 1
        items: dict[bytes, BVal] = {}
        while data[index : index + 1] != b"e":
            key = bdecode(data, index)
            if not isinstance(key.value, bytes):
                raise TypeError("字典键不是字节串")
            value = bdecode(data, key.end)
            items[key.value] = value
            index = value.end
        return BVal(items, start, index + 1)
    if tag.isdigit():
        colon = data.index(b":", start)
        length = int(data[start:colon])
        end = colon + 1 + length
        if end > len(data):
            raise ValueError("字节串长度越界")
        return BVal(data[colon + 1 : end], start, end)
    raise ValueError(f"不认识的 bencode 标记：{tag!r}")


def _dict_get(node: BVal | None, key: bytes) -> BVal | None:
    if node is None:
        return None
    value = node.value
    return value.get(key) if isinstance(value, dict) else None


def _total_size(info: dict[bytes, BVal]) -> int:
    length = _dict_get(BVal(info, 0, 0), b"length")
    if length is not None and isinstance(length.value, int):
        return length.value
    files = _dict_get(BVal(info, 0, 0), b"files")
    total = 0
    if files is not None and isinstance(files.value, list):
        for item in files.value:
            size = _dict_get(item, b"length")
            if size is not None and isinstance(size.value, int):
                total += size.value
    return total


def inspect_torrent(path: Path) -> dict[str, Any]:
    data = path.read_bytes()
    if len(data) > TORRENT_LIMIT:
        raise ValueError(f"种子超过肉丝 16 MiB 上限：{len(data):,} 字节")
    top = bdecode(data)
    if not isinstance(top.value, dict):
        raise TypeError("种子顶层不是字典")
    info_node = top.value.get(b"info")
    if info_node is None or not isinstance(info_node.value, dict):
        raise ValueError("种子里没有 info 字典")
    info = info_node.value
    pieces = _dict_get(info_node, b"pieces")
    private = _dict_get(info_node, b"private")
    meta_version = _dict_get(info_node, b"meta version")
    file_tree = _dict_get(info_node, b"file tree")
    name = _dict_get(info_node, b"name")
    piece_length = _dict_get(info_node, b"piece length")
    num_pieces = len(pieces.value) // 20 if pieces and isinstance(pieces.value, bytes) else 0
    raw_hash = hashlib.sha1(data[info_node.start : info_node.end]).hexdigest()
    warnings: list[str] = []
    if private is None or private.value != 1:
        warnings.append("info.private 不是 1；肉丝要求私有种子")
    if meta_version is not None and meta_version.value != 1:
        warnings.append(f"info['meta version']={meta_version.value}；肉丝要求纯 v1")
    if file_tree is not None:
        warnings.append("发现 file tree，属于 v2/hybrid；肉丝要求纯 v1")
    if num_pieces == 0:
        warnings.append("pieces 为空或长度不对")
    if not name or not isinstance(name.value, bytes):
        warnings.append("缺少 info.name")
    return {
        "path": str(path),
        "bytes": len(data),
        "name": name.value.decode("utf-8", "replace") if name and isinstance(name.value, bytes) else "",
        "size_bytes": _total_size(info),
        "num_pieces": num_pieces,
        "piece_length": piece_length.value if piece_length and isinstance(piece_length.value, int) else None,
        "private": bool(private and private.value == 1),
        "pure_v1": meta_version is None or meta_version.value == 1,
        "info_hash_v1": raw_hash,
        "warnings": warnings,
    }


def check_text_field(name: str, value: str, limit: int) -> list[str]:
    if not value.strip():
        return [f"{name} 为空"]
    size = len(value.encode("utf-8"))
    if size > limit:
        return [f"{name} 有 {size:,} 字节，超过肉丝上限 {limit:,} 字节"]
    return []


def inspect_screenshots(paths: list[Path]) -> tuple[list[dict[str, Any]], list[str]]:
    warnings: list[str] = []
    if not paths:
        return [], ["至少需要 1 张截图；肉丝上传表单要求 screenshots"]
    if len(paths) > SCREENSHOT_LIMIT:
        warnings.append(f"截图 {len(paths)} 张，超过肉丝上限 {SCREENSHOT_LIMIT} 张")
    result: list[dict[str, Any]] = []
    for path in paths:
        if not path.is_file():
            warnings.append(f"截图不存在：{path}")
            continue
        if path.suffix.lower() not in IMAGE_SUFFIXES:
            warnings.append(f"截图格式不支持：{path.name}；只收 jpeg/png/webp/gif")
        if path.stat().st_size <= 0:
            warnings.append(f"截图是空文件：{path.name}")
        result.append(
            {
                "path": str(path),
                "name": path.name,
                "bytes": path.stat().st_size,
                "mime": {
                    ".jpg": "image/jpeg",
                    ".jpeg": "image/jpeg",
                    ".png": "image/png",
                    ".webp": "image/webp",
                    ".gif": "image/gif",
                }.get(path.suffix.lower(), "application/octet-stream"),
            }
        )
    return result, warnings


def load_cookies(host: str) -> dict[str, str]:
    path = Path(os.environ["LOCALAPPDATA"]) / "BoxSend" / "cookies.json"
    data = json.loads(path.read_text(encoding="utf-8"))
    result: dict[str, str] = {}
    for key, entries in data.items():
        if key.lower().lstrip(".") != host:
            continue
        for entry in entries:
            if isinstance(entry, dict) and entry.get("name") and entry.get("value"):
                result[entry["name"]] = entry["value"]
    return result


def api_get(session: requests.Session, path: str) -> Any:
    response = session.get(f"{BASE_URL}{path}", timeout=(10, 30))
    response.raise_for_status()
    return response.json()


def build_plan(args: argparse.Namespace) -> tuple[dict[str, Any], list[str]]:
    warnings: list[str] = []
    session = requests.Session()
    session.headers["User-Agent"] = (
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
        "Chrome/132.0 Safari/537.36"
    )
    cookies = load_cookies(HOST)
    if not cookies:
        raise RuntimeError(f"cookies.json 里没有 {HOST} 的登录 Cookie")
    session.cookies.update(cookies)

    session_info = api_get(session, "/api/v1/session")
    csrf = session_info.get("csrf_token")
    if not csrf:
        raise RuntimeError("会话没有返回 csrf_token；登录态可能已失效")
    user = session_info.get("user") or {}

    capabilities = api_get(session, "/api/v1/me/capabilities").get("items", [])
    actions = {item.get("action") for item in capabilities if isinstance(item, dict)}
    can_submit = "torrent.submit" in actions
    if not can_submit:
        warnings.append("当前账号没有 torrent.submit 权限")
    if not user.get("email_verified", False):
        warnings.append("当前账号邮箱未验证")

    categories_payload = api_get(session, "/api/v1/categories")
    categories = (
        categories_payload.get("items", [])
        if isinstance(categories_payload, dict)
        else categories_payload
    )
    category_ids = {item.get("id") for item in categories if isinstance(item, dict)}
    if args.category not in category_ids:
        raise RuntimeError(f"分类 {args.category!r} 不在肉丝分类里：{sorted(category_ids)}")
    facets_payload = api_get(session, f"/api/v1/categories/{args.category}/facets")
    facets = (
        facets_payload.get("items", [])
        if isinstance(facets_payload, dict)
        else facets_payload
    )
    required_facets = [
        item.get("id") for item in facets if isinstance(item, dict) and item.get("required")
    ]
    selected: dict[str, list[str]] = {}
    for raw in args.facet:
        if "=" not in raw:
            raise RuntimeError(f"--facet 要用 key=value：{raw!r}")
        key, value = raw.split("=", 1)
        selected.setdefault(key, []).append(value)
    missing_facets = [key for key in required_facets if not selected.get(key)]
    if missing_facets:
        warnings.append(f"必填分类字段还没选：{', '.join(missing_facets)}")

    torrent_info: dict[str, Any] | None = None
    if args.torrent:
        torrent_info = inspect_torrent(Path(args.torrent))
        warnings.extend(f"种子：{item}" for item in torrent_info["warnings"])
    else:
        warnings.append("还没有选择 .torrent；肉丝的 torrent_file 必填")
    screenshots, shot_warnings = inspect_screenshots([Path(p) for p in args.screenshot])
    warnings.extend(shot_warnings)

    description = Path(args.description_file).read_text(encoding="utf-8") if args.description_file else "探针，不提交"
    media_info = Path(args.media_info_file).read_text(encoding="utf-8") if args.media_info_file else "探针，不提交"
    warnings.extend(check_text_field("title", args.title, 4 * 1024 * 1024))
    warnings.extend(check_text_field("subtitle", args.subtitle, 4 * 1024 * 1024))
    warnings.extend(check_text_field("description", description, 4 * 1024 * 1024))
    warnings.extend(check_text_field("media_info", media_info, 16 * 1024 * 1024))
    fields = {
        "category_id": args.category,
        "title": args.title,
        "subtitle": args.subtitle,
        "description": description,
        "media_info": media_info,
        "anonymous": "false",
        "facet_selections": json.dumps(selected, ensure_ascii=False, sort_keys=True),
    }
    plan = {
        "site": "rousi",
        "base": BASE_URL,
        "post": False,
        "session": {
            "user": user.get("username") or user.get("display_name"),
            "email_verified": bool(user.get("email_verified")),
            "csrf_present": True,
        },
        "capabilities": {"torrent.submit": can_submit},
        "categories": categories,
        "category": args.category,
        "facets": facets,
        "required_facets": required_facets,
        "selected_facets": selected,
        "torrent": torrent_info,
        "screenshots": screenshots,
        "fields": fields,
        "files": ["torrent_file", "screenshots"],
        "warnings": warnings,
    }
    return plan, warnings


def main() -> int:
    parser = argparse.ArgumentParser(description="肉丝 PeerGo 上传接口只读检查；不会提交")
    parser.add_argument("--category", default="movies", help="分类 id，默认 movies")
    parser.add_argument("--torrent", default="", help="本地 .torrent，检查 private/纯 v1/大小")
    parser.add_argument("--screenshot", action="append", default=[], help="本地截图，可重复")
    parser.add_argument("--title", default="只读检查", help="预览用标题")
    parser.add_argument("--subtitle", default="只读检查副标题", help="预览用副标题")
    parser.add_argument("--description-file", default="", help="预览用简介文件")
    parser.add_argument("--media-info-file", default="", help="预览用 MediaInfo 文件")
    parser.add_argument("--facet", action="append", default=[], help="分类字段 key=value，可重复")
    parser.add_argument("--json", action="store_true", help="输出完整 JSON")
    args = parser.parse_args()

    try:
        plan, warnings = build_plan(args)
    except (OSError, ValueError, RuntimeError, requests.RequestException) as exc:
        print(f"检查失败：{exc}", file=sys.stderr)
        return 1
    if args.json:
        print(json.dumps(plan, ensure_ascii=False, indent=2))
    else:
        print(f"会话：{plan['session']['user']}；邮箱已验证={plan['session']['email_verified']}")
        print(f"发种权限 torrent.submit={plan['capabilities']['torrent.submit']}")
        print(f"分类：{', '.join(item['id'] + '=' + item['name'] for item in plan['categories'])}")
        if plan["torrent"]:
            t = plan["torrent"]
            print(
                f"种子：{t['name']}；{t['bytes']:,} 字节；{t['num_pieces']} 片；"
                f"private={t['private']}；纯 v1={t['pure_v1']}"
            )
        print(f"截图：{len(plan['screenshots'])} 张")
        if warnings:
            print("待处理：")
            for item in warnings:
                print(f"  - {item}")
        else:
            print("检查通过；本脚本没有发 POST。")
    return 0 if not warnings else 1


if __name__ == "__main__":
    sys.exit(main())
