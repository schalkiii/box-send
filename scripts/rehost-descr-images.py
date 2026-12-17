#!/usr/bin/env python3
"""把简介里的图片逐张下载并转存到 pixhost，输出替换后的简介。

只改图片链接，不动排版。任何一张下载或转存失败都不写输出文件，
避免留下半套图又发出去。

用法：
  py -3 scripts/rehost-descr-images.py --descr-file in.txt --out-file out.txt
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path
from urllib.parse import urlsplit

import requests
from bsend_media import detect_image_type, ensure_upload_size, upload_pixhost_bytes

UA = (
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/124.0 Safari/537.36"
)

BB = re.compile(r"(\[img(?:=[^\]]*)?\])([^\[\]]+)(\[/img\])", re.IGNORECASE)
HTML = re.compile(r'(<img\b[^>]*?\bsrc=")([^"]+)(")', re.IGNORECASE)


def images(text: str) -> list[str]:
    found: list[tuple[int, str]] = []
    for m in BB.finditer(text):
        found.append((m.start(), m.group(2)))
    for m in HTML.finditer(text):
        found.append((m.start(), m.group(2)))
    found.sort(key=lambda item: item[0])
    seen, out = set(), []
    for _, raw in found:
        u = raw.strip()
        if u.lower().startswith(("http://", "https://")) and u not in seen:
            seen.add(u)
            out.append(u)
    return out


def is_pixhost_url(url: str) -> bool:
    try:
        host = (urlsplit(url).hostname or "").lower()
    except ValueError:
        return False
    return any(
        host == base or host.endswith("." + base)
        for base in ("pixhost.to", "pixhost.cc")
    )


def fetch(url: str, referer: str) -> bytes:
    headers = {"User-Agent": UA}
    if referer:
        headers["Referer"] = referer
    r = requests.get(url, headers=headers, timeout=60)
    r.raise_for_status()
    ct = (r.headers.get("Content-Type") or "").lower()
    if ct and not (ct.startswith("image/") or ct == "application/octet-stream"):
        raise RuntimeError(f"不是图片：{ct}")
    if len(r.content) < 1024:
        raise RuntimeError(f"图片太小：{len(r.content)} 字节")
    if detect_image_type(r.content) is None:
        raise RuntimeError("下载内容不是可识别的图片（文件头不对）")
    return r.content


def upload_pixhost(data: bytes, name: str) -> str:
    return upload_pixhost_bytes(data, name, ua=UA)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--descr-file", required=True)
    ap.add_argument("--out-file", required=True)
    ap.add_argument("--referer", default="")
    args = ap.parse_args()

    text = Path(args.descr_file).read_bytes().decode("utf-8")
    urls = images(text)
    if not urls:
        print("简介里没有图片")
        return 2

    mapping: dict[str, str] = {}
    for i, url in enumerate(urls, 1):
        if is_pixhost_url(url):
            print(f"[{i}/{len(urls)}] 已是 pixhost，跳过 {url}")
            continue
        print(f"[{i}/{len(urls)}] 下载 {url}")
        data = fetch(url, args.referer)
        ensure_upload_size(len(data), "pixhost", f"简介第 {i} 张图")
        print(f"        {len(data)} 字节，转存 pixhost")
        new = upload_pixhost(data, f"descr-{i}.jpg")
        mapping[url] = new
        print(f"        -> {new}")

    out = text
    for old, new in mapping.items():
        out = out.replace(old, new)
    left = [u for u in images(out) if not is_pixhost_url(u)]
    out_path = Path(args.out_file)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(out, encoding="utf-8", newline="")
    print(f"替换 {len(mapping)} 张；剩余非 pixhost {len(left)} 张 -> {args.out_file}")
    for u in left:
        print(f"  残留 {u}")
    return 0 if not left else 1


if __name__ == "__main__":
    sys.exit(main())
