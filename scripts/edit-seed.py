#!/usr/bin/env python3
"""编辑 NexusPHP 已发布种子的标题/简介/技术信息/标签（只改表单，不动种子文件）。

用法：
  py -3 scripts/edit-seed.py --site cangbao --id 43994 --descr-file new.txt
  py -3 scripts/edit-seed.py --site panda --id 141276 --name "English Title" --descr-file new.txt --apply
  py -3 scripts/edit-seed.py --site qingwa --id 208692 --technical-info-file bdinfo.txt --audio-codec 7 --apply
  py -3 scripts/edit-seed.py --site qingwa --id 208575 --add-tag 8 --apply
  py -3 scripts/edit-seed.py --site lajidui --id 85084 --processing 11 --source 7 --team 13 --append-image https://img3.pixhost.to/images/7476/815956238_m_36d02007e802163c-1.jpg --apply

默认只读演练；`--apply` 才 POST takeedit.php。表单里除被指定的字段外，
其余 input/textarea/select 原样回填，避免误改分类/媒介/标签。
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import re
import time
from pathlib import Path
from urllib.parse import unquote, urljoin, urlparse

import requests

BASE = Path(os.environ["LOCALAPPDATA"]) / "BoxSend"
FIX_SCRIPT = Path(__file__).with_name("fix-bbcode-descr.py")
DESCR_FIELDS = ("descr", "release_desc", "description", "content")
_ASCII_LOWER = str.maketrans("ABCDEFGHIJKLMNOPQRSTUVWXYZ", "abcdefghijklmnopqrstuvwxyz")
TECH_WORDS = {
    "2160p", "1080p", "720p", "480p", "4k", "uhd", "web", "web-dl", "webrip",
    "bluray", "blu-ray", "bdrip", "hdtv", "x264", "x265", "h264", "h265",
    "hevc", "avc", "aac", "dts", "truehd", "remux", "proper", "repack",
    "complete", "internal", "diy", "10bit", "8bit",
}


def load_form_parser():
    spec = importlib.util.spec_from_file_location("boxsend_fix_descr", FIX_SCRIPT)
    mod = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(mod)
    return mod


def find_site_url(site: str) -> str:
    cfg = json.loads((BASE / "boxsend.json").read_text(encoding="utf-8"))
    for s in cfg.get("sourceSites", []):
        if s.get("id") == site:
            return s["url"].rstrip("/")
    raise SystemExit(f"配置里找不到站点 {site}")


def cookies_for(cookies: dict, host: str) -> list[dict]:
    """按 host 取 cookie：host 等于键，或是键的子域（与 bsend config.rs 的 cookie_header_for 语义一致）。"""
    h = host.lower()
    out: list[dict] = []
    for key, arr in cookies.items():
        k = key.lower().lstrip(".")
        if h == k or h.endswith("." + k):
            out.extend(arr)
    return out


def session_for(host: str) -> requests.Session:
    cookies = json.loads((BASE / "cookies.json").read_text(encoding="utf-8"))
    s = requests.Session()
    s.headers.update({"User-Agent": "Mozilla/5.0"})
    now = time.time()
    for c in cookies_for(cookies, host):
        exp = c.get("expirationDate")
        if exp is not None and exp > 0 and exp < now:
            continue
        if not c.get("value") and exp is None:
            continue
        s.cookies.set(c["name"], unquote(c.get("value", "")), domain=host)
    return s


def one_field(data: dict[str, str], prefix: str) -> str | None:
    """找前缀字段，优先 [4]（NexusPHP 影视分类）；找不到返回 None。"""
    exact = [k for k in data if k == prefix or k.startswith(prefix + "[")]
    if not exact:
        return None
    preferred = f"{prefix}[4]"
    return preferred if preferred in exact else exact[0]


def option_exists(page: str, field: str, value: str) -> bool:
    """确认下拉里真有这个 value，防把无效值写进表单。"""
    for block in re.findall(
        rf'<select[^>]*name="{re.escape(field)}"[^>]*>.*?</select>', page, re.IGNORECASE | re.DOTALL
    ):
        if re.search(rf'<option[^>]*value="{re.escape(str(value))}"', block, re.IGNORECASE):
            return True
    return False


def find_tag_field(page: str) -> str | None:
    """不同站标签字段名不一样（tags[] / tags[4][]），按实际表单字段写。"""
    for tag in re.findall(r"<input[^>]*>", page, re.IGNORECASE):
        m = re.search(r'name=["\']([^"\']*tags[^"\']*)["\']', tag, re.IGNORECASE)
        if m:
            return m.group(1)
    return None


def torrent_name_from_edit_page(page: str) -> str | None:
    """编辑页不显示标题输入框，但 takeedit 仍要 name；从页头标题剥掉国家/中文名。"""
    m = re.search(r"<td class=['\"]colhead['\"][^>]*>(.*?)</td>", page, re.IGNORECASE | re.DOTALL)
    if not m:
        return None
    title = re.sub(r"<[^>]+>", "", m.group(1)).strip()
    # 页头固定是 `[国家][中文名][发布名]`；只去掉前两段，不能把发布名也当括号段删掉。
    parts = re.match(r"^\s*\[[^\]]*\]\s*\[[^\]]*\]\s*(.+)$", title)
    if not parts:
        return title or None
    name = parts.group(1).strip()
    if name.startswith("[") and name.endswith("]"):
        name = name[1:-1].strip()
    return name or None


def fetch_category_fields(session, base_url: str, torrent_id: str, referer: str) -> dict[str, str]:
    """北洋园编辑页的分类字段是 JS 异步加载的；takeedit 会校验，必须一起回填。"""
    url = f"{base_url}/showcategorydetail.php?torid={torrent_id}"
    r = session.get(url, headers={"Referer": referer}, timeout=25)
    if r.status_code != 200:
        print(f"分类字段读取 HTTP {r.status_code}，跳过")
        return {}
    # 返回的是 `<tr>` 片段，不是完整表单，FormParser 不会收；直接按 input 标签取。
    wanted = ("cname", "ename", "district", "specificcat")
    out: dict[str, str] = {}
    for tag in re.findall(r"<input[^>]*>", r.text, re.IGNORECASE):
        name_m = re.search(r'name=["\']([^"\']+)', tag, re.IGNORECASE)
        if not name_m or name_m.group(1) not in wanted:
            continue
        value_m = re.search(r'value=["\']([^"\']*)', tag, re.IGNORECASE)
        out[name_m.group(1)] = value_m.group(1) if value_m else ""
    return out


def main_english_name(name: str) -> str | None:
    """从发布名推出年份前的英文片名；数字片名（1917/2012）也认。"""
    tokens = [t.strip("[]()") for t in re.split(r"[._\s]+", name) if t.strip("[]()")]
    out: list[str] = []
    for index, token in enumerate(tokens):
        low = token.lower()
        if re.fullmatch(r"(19|20)\d{2}", token):
            nxt = tokens[index + 1].lower() if index + 1 < len(tokens) else ""
            if out and nxt in TECH_WORDS:
                break
            out.append(token)
            continue
        if low in TECH_WORDS:
            break
        if re.search(r"[A-Za-z]", token):
            out.append(token)
    return " ".join(out) or None


def chinese_name_from_subtitle(subtitle: str) -> str | None:
    """副标题名称区第一段中文名；tjupt 的 cname 就是从这里来。"""
    head = re.split(r"[|｜]", subtitle, maxsplit=1)[0]
    # 剧集源站常写 `国产剧--伪装者[无台标完整版 全41集1080P]`：
    # `--` 前是分类、方括号里是版本说明，真正的中文名在中间。
    head = head.rsplit("--", 1)[-1]
    head = re.split(r"[\[【]", head, maxsplit=1)[0]
    for part in re.split(r"[/／、，,]", head):
        text = part.strip()
        if text and re.search(r"[\u4e00-\u9fff]", text):
            return text
    return None


def english_name_from_descr(descr: str) -> str | None:
    """从 `◎译名/◎中文名` 行取第一段英文名，避免用 `◎片名` 的另一译名。"""
    for line in descr.splitlines():
        line = line.strip().lstrip("●◎").strip()
        for label in ("译　　名", "译名", "中文名"):
            if not line.startswith(label):
                continue
            rest = line[len(label) :].lstrip(":：").strip()
            for part in re.split(r"[/／、，,]", rest):
                text = part.strip()
                if text and re.search(r"[A-Za-z]", text):
                    return text
    return None


def _ascii_lower(value: str) -> str:
    """与 Rust `to_ascii_lowercase` 一致：只折叠 ASCII 大小写。"""
    return value.translate(_ASCII_LOWER)


def subtitle_without_main_names(subtitle: str, names: list[str]) -> str:
    """副标题名称区去掉主标题已有的中英文名，保留别名和 `| 4K` 尾部。"""
    match = re.search(r"[|｜]", subtitle)
    head = subtitle[: match.start()] if match else subtitle
    tail = subtitle[match.start() :] if match else ""
    cleaned_names = [n.strip() for n in names if n.strip()]
    kept = []
    for part in re.split(r"[/／]", head):
        text = part.strip()
        if text and not any(_ascii_lower(text) == _ascii_lower(name) for name in cleaned_names):
            kept.append(text)
    if not kept:
        return tail.lstrip("|｜").strip()
    out = " / ".join(kept)
    if not tail.strip():
        return out
    return f"{out} {tail.lstrip()}"


def strip_tjupt_mediainfo(descr: str) -> str:
    """按 bsend `strip_tjupt_mediainfo` 同一规则删旧 MediaInfo 块并去掉首尾空白。"""
    out = descr
    while True:
        lower = _ascii_lower(out)
        start = lower.find("[mediainfo]")
        if start < 0:
            break
        close = lower.find("[/mediainfo]", start)
        if close < 0:
            break
        out = out[:start] + out[close + len("[/mediainfo]") :]
    while True:
        lower = _ascii_lower(out)
        start = lower.find("[quote][b]mediainfo[/b]")
        if start < 0:
            break
        close = lower.find("[/quote]", start)
        if close < 0:
            break
        out = out[:start] + out[close + len("[/quote]") :]
    return out.strip()


def embed_mediainfo(descr: str, mediainfo: str) -> str:
    """先删旧 MediaInfo 块，再按 bsend 同一格式插到第一张图之前。"""
    text = strip_tjupt_mediainfo(descr)
    block = f"[mediainfo]{mediainfo.strip()}[/mediainfo]"
    lower = _ascii_lower(text)
    positions = [p for p in (lower.find("[img"), lower.find("<img")) if p >= 0]
    if not positions:
        return text.rstrip() + "\n\n" + block
    at = min(positions)
    return text[:at].rstrip() + "\n\n" + block + "\n\n" + text[at:].lstrip()


def strip_encoded_params_section(descr: str) -> str:
    """删掉简介正文里的「编码参数」技术块，保留后面的截图和条目链接。

    AGSVPT 等站要求 MediaInfo 只放独立栏；从源站整体复制的简介常带
    「编码参数 / Quote: / ViDEO BiTRATE...」一整段，审核会判成正文含 MediaInfo。
    """
    out: list[str] = []
    skipping = False
    found = False
    for line in descr.splitlines(keepends=True):
        plain = line.strip()
        if not skipping and "编码参数" in plain and len(plain) <= 40:
            skipping = True
            found = True
            continue
        if skipping:
            low = plain.lower()
            is_heading = (
                any(marker in plain for marker in ("视频截图", "影片截图", "截图"))
                and len(plain) <= 40
            )
            if is_heading or low.startswith(("[img", "<img")):
                skipping = False
                out.append(line)
            continue
        out.append(line)
    if not found:
        return descr
    return "".join(out).strip()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--site", required=True)
    ap.add_argument("--id", required=True)
    ap.add_argument("--descr-file")
    ap.add_argument(
        "--strip-encoded-params",
        action="store_true",
        help="删掉简介正文里的「编码参数」技术块（AGSVPT 等要求 MediaInfo 只放独立栏）",
    )
    ap.add_argument(
        "--technical-info-file",
        "--bdinfo-file",
        dest="technical_info_file",
        help="写入 technical_info（站点显示为 MediaInfo/BDInfo 栏）；--bdinfo-file 是同一字段的别名",
    )
    ap.add_argument("--clear-technical-info", action="store_true", help="清空 technical_info 字段（有些站不收 MediaInfo）")
    ap.add_argument("--add-tag", action="append", default=[], metavar="VALUE", help="勾选一个标签值，可重复")
    ap.add_argument("--remove-tag", action="append", default=[], metavar="VALUE", help="取消一个标签值，可重复")
    ap.add_argument("--audio-codec", help="audiocodec_sel[4] 的选项值，例如 qingwa 的 Other=7")
    ap.add_argument("--source", help="source_sel[4] 的选项值")
    ap.add_argument("--processing", help="processing_sel[4] 的选项值，例如 lajidui 的 MP4=11")
    ap.add_argument("--team", help="team_sel[4] 的选项值，例如 lajidui 的 Other=5")
    ap.add_argument("--codec", help="codec_sel[4] 的选项值")
    ap.add_argument("--standard", help="standard_sel[4] 的选项值")
    ap.add_argument("--append-image", action="append", default=[], metavar="URL", help="把图片以 [img] 追加到简介末尾，可重复")
    ap.add_argument("--name")
    ap.add_argument("--subtitle")
    ap.add_argument(
        "--tjupt-finalize",
        action="store_true",
        help="按北洋园评论要求收尾：MediaInfo 写进简介并放截图前，副标题去掉主标题片名",
    )
    ap.add_argument(
        "--mediainfo-file",
        "--mediainfo-in-descr-file",
        dest="mediainfo_file",
        help="MediaInfo/BDInfo 文本；配合 --tjupt-finalize 写入简介的 [mediainfo] 块",
    )
    ap.add_argument(
        "--main-name",
        action="append",
        default=[],
        metavar="NAME",
        help="额外的主标题中英文名，用于副标题去重；可重复",
    )
    ap.add_argument(
        "--extra-field",
        action="append",
        default=[],
        metavar="NAME=VALUE",
        help="透传一个表单字段（站点 JS 异步注入、静态解析取不到的必填项用），可重复",
    )
    ap.add_argument("--proxy", help="HTTP 代理，例如 http://127.0.0.1:7890")
    ap.add_argument("--apply", action="store_true")
    args = ap.parse_args()

    base_url = find_site_url(args.site)
    detail_url = f"{base_url}/details.php?id={args.id}"
    edit_url = f"{base_url}/edit.php?id={args.id}"
    host = urlparse(base_url).hostname or ""
    s = session_for(host)
    if args.proxy:
        s.proxies.update({"http": args.proxy, "https": args.proxy})
    r = None
    for attempt in range(6):
        try:
            r = s.get(edit_url, headers={"Referer": detail_url}, timeout=25)
            print(f"编辑页 HTTP {r.status_code} len={len(r.text)}")
            if r.status_code == 200:
                break
        except Exception as e:  # noqa: BLE001 - 网络错误要保留重试机会
            print(f"编辑页读取失败（第 {attempt + 1} 次）：{type(e).__name__}: {str(e)[:100]}")
            time.sleep(4)
    if r is None or r.status_code != 200:
        return 1

    mod = load_form_parser()
    form = mod.FormParser()
    form.feed(r.text)
    if not form.found:
        print("没有 takeedit 表单（可能无编辑权限）")
        return 1
    data = dict(form.data)
    changed = []
    if args.site == "tjupt":
        # 北洋园编辑页的 cname/ename/district 是 JS 异步加载的，静态表单里没有；
        # 不只 --tjupt-finalize，任何 tjupt 编辑都要回填，否则 takeedit 报“有项目没有填写”。
        extra = fetch_category_fields(s, base_url, args.id, edit_url)
        for key, value in extra.items():
            data[key] = value
            changed.append(f"{key}（编辑页动态字段）")
    tag_field = find_tag_field(r.text)
    tags = list(form.tags)
    for tag in args.add_tag:
        if tag not in tags:
            tags.append(tag)
    for tag in args.remove_tag:
        if tag in tags:
            tags.remove(tag)
    # 始终回填已勾选的标签：否则只改简介/技术信息时，标签字段会从 POST 里消失。
    if tag_field and (form.tags or args.add_tag or args.remove_tag):
        data[tag_field] = tags
        if args.add_tag or args.remove_tag:
            changed.append(tag_field)
    if (args.add_tag or args.remove_tag) and not tag_field:
        print("编辑表单里没有标签复选框字段，无法改标签")
        return 1

    for label, prefix, value in (
        ("音频编码", "audiocodec_sel", args.audio_codec),
        ("片源类型", "source_sel", args.source),
        ("处理格式", "processing_sel", args.processing),
        ("制作组", "team_sel", args.team),
        ("视频编码", "codec_sel", args.codec),
        ("分辨率", "standard_sel", args.standard),
    ):
        if value is not None:
            key = one_field(data, prefix)
            if not key:
                print(f"编辑表单里没有 {label} 字段 {prefix}")
                return 1
            if not option_exists(r.text, key, value):
                print(f"{label} 字段 {key} 没有 value={value} 的选项，拒绝写入")
                return 1
            data[key] = value
            changed.append(f"{label}={value}")
    if args.name is not None:
        data["name"] = args.name
        changed.append("name")
    if args.subtitle is not None:
        data["small_descr"] = args.subtitle
        changed.append("small_descr")
    for pair in args.extra_field:
        if "=" not in pair:
            print(f"--extra-field 格式应为 NAME=VALUE：{pair}")
            return 1
        key, value = pair.split("=", 1)
        data[key] = value
        changed.append(key)
    if args.descr_file:
        new_descr = Path(args.descr_file).read_text(encoding="utf-8")
        field = next((f for f in DESCR_FIELDS if f in data), None)
        if not field:
            print("没有简介字段")
            return 1
        data[field] = new_descr
        changed.append(field)
    if args.strip_encoded_params:
        field = next((f for f in DESCR_FIELDS if f in data), None)
        if not field:
            print("没有简介字段，无法删「编码参数」")
            return 1
        cleaned = strip_encoded_params_section(str(data[field]))
        if cleaned != str(data[field]):
            data[field] = cleaned
            changed.append(f"{field}（删「编码参数」技术块）")
        else:
            print("简介里没有「编码参数」技术块，跳过")
    if args.technical_info_file:
        field = one_field(data, "technical_info") or next(
            (f for f in data if "technical_info" in f), None
        )
        if not field:
            print("没有 technical_info 字段")
            return 1
        tech = Path(args.technical_info_file).read_text(encoding="utf-8")
        if not tech.strip():
            print("技术信息文件是空的：不能把空 MediaInfo/BDInfo 提交上去")
            return 1
        data[field] = tech
        changed.append(field)
    elif args.clear_technical_info:
        for key in list(data):
            if "technical_info" in key:
                data[key] = ""
                changed.append(f"清空 {key}")
    if args.tjupt_finalize:
        field = next((f for f in DESCR_FIELDS if f in data), None)
        if not field:
            print("没有简介字段，无法按北洋园要求收尾")
            return 1
        if not args.mediainfo_file:
            print("--tjupt-finalize 需要 --mediainfo-file，不能凭标题编 MediaInfo")
            return 1
        mediainfo = Path(args.mediainfo_file).read_text(encoding="utf-8")
        if not mediainfo.strip():
            print("MediaInfo 文件是空的，拒绝提交空块")
            return 1
        names = list(args.main_name)
        subtitle = str(data.get("small_descr", ""))
        descr_old = str(data.get(field, ""))
        if not str(data.get("name", "")).strip():
            page_name = torrent_name_from_edit_page(r.text)
            if page_name:
                data["name"] = page_name
                changed.append("name（编辑页不显示，按页头标题回填）")
        for name in (
            chinese_name_from_subtitle(subtitle),
            english_name_from_descr(descr_old),
        ):
            if name:
                names.append(name)
        for key in ("cname", "ename", "name"):
            value = str(data.get(key, "")).strip()
            if value:
                names.extend(x.strip() for x in re.split(r"[/／]", value) if x.strip())
                if key == "ename":
                    en = main_english_name(value)
                    if en:
                        names.append(en)
        en = main_english_name(str(data.get("name", "")))
        if en:
            names.append(en)
        names = list(dict.fromkeys(n for n in names if n))
        data["small_descr"] = subtitle_without_main_names(subtitle, names)
        data[field] = embed_mediainfo(str(data.get(field, "")), mediainfo)
        changed.extend(["small_descr 去掉重复片名", f"{field} 补 [mediainfo] 并放截图前"])
        print(f"北洋园副标题：{data['small_descr']}")
        descr_now = str(data[field])
        media_at = descr_now.lower().find("[mediainfo]")
        image_positions = [p for p in (descr_now.find("[img"), descr_now.lower().find("<img")) if p >= 0]
        image_at = min(image_positions) if image_positions else -1
        print(f"MediaInfo 位置={media_at} 第一张图位置={image_at}")
    if args.append_image:
        field = next((f for f in DESCR_FIELDS if f in data), None)
        if not field:
            print("没有简介字段，无法追加图片")
            return 1
        cur = str(data.get(field, ""))
        added = []
        for url in (u.strip() for u in args.append_image):
            if not url or url in cur:
                continue
            sep = "" if not cur or cur.endswith("\n") else "\n"
            cur += f"{sep}[img]{url}[/img]\n"
            added.append(url)
        if added:
            data[field] = cur
            changed.append(f"{field} 追加图片 {len(added)} 张")
        else:
            print("追加图片全部已在简介里，未改动")

    print("将修改：" + ", ".join(changed))
    print(f"简介长度：{len(data.get('descr', ''))} 字节")
    tech_len = next(
        (len(v) for k, v in data.items() if "technical_info" in k), 0
    )
    print(f"技术信息长度：{tech_len} 字节")
    if not args.apply:
        print("只读演练完成；加 --apply 才提交")
        return 0

    resp = s.post(
        urljoin(edit_url, "takeedit.php"),
        data=data,
        headers={"Referer": edit_url, "Origin": base_url},
        allow_redirects=False,
        timeout=30,
    )
    debug_dir = BASE / "upload-debug" / "edit-seed"
    debug_dir.mkdir(parents=True, exist_ok=True)
    raw_path = debug_dir / f"{args.site}-{args.id}-response.html"
    raw_path.write_text(resp.text, encoding="utf-8")
    print(f"takeedit HTTP {resp.status_code} location={resp.headers.get('Location') or '-'} body={len(resp.text)} saved={raw_path}")
    if resp.status_code not in (301, 302, 303):
        # 有的站返回 200 + 空回包也算成功；若正文含明确错误则判失败
        for bad in ("错误", "失败", "无权", "不能", "拒绝", "Invalid", "Error"):
            if bad in resp.text:
                print(f"takeedit 回包含失败提示「{bad}」，请人工核对 {raw_path}")
                return 1
        print("takeedit 未返回跳转，按站点 200 空回包处理；请人工核对详情页")
        return 0
    follow = urljoin(edit_url, resp.headers.get("Location", detail_url))
    detail = s.get(follow, headers={"Referer": edit_url}, timeout=30)
    print(f"详情页 HTTP {detail.status_code} len={len(detail.text)}")
    if detail.status_code != 200:
        return 1
    # 常见失败文案
    for bad in ("错误", "失败", "无权", "不能", "拒绝"):
        if f">{bad}<" in detail.text or f">{bad} " in detail.text:
            print(f"详情页含失败提示「{bad}」，请人工核对")
            return 1
    print("提交完成；详情页已可访问")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
