#!/usr/bin/env python3
r"""给“源站简介没有图”的种子补图：本机视频抽帧（可选豆瓣海报），上传图床，
写入 screenshot-overrides.json。程序发布时会自动把这些图追加到简介末尾。

用法：
  # 指定内容键和本地视频（可多条；每条取一帧，或单条按比例取多帧）
  py -3 scripts/seed-images.py --content m:5ddeceab290355c3 ^
      --video "K:\...\S01.E01...mkv" --video "K:\...\S07.E01...mkv" ^
      --video "K:\...\S10.E01...mkv" --count 3 --uploader pixhost

  # 不知内容键时，可先用 --find-url 在 coverage.json 里找
  py -3 scripts/seed-images.py --find-url "https://carpt.net/details.php?id=532"

  # 有豆瓣条目时，加 --douban；脚本自动取条目海报后再从视频抽帧
  py -3 scripts/seed-images.py --content m:... --video ... --douban 2030879

  # 已有海报原图时，也可直接给 --poster-url
  py -3 scripts/seed-images.py --content m:... --video ... --poster-url "https://img9.doubanio.com/..."

  # 同一部剧有多个内容键（HDTV / WEB-DL 分开算）时，把同一批图写到多个键；
  # 也可以按内容名子串自动找齐。
  py -3 scripts/seed-images.py --content m:... --video ... --also-content m:...
  py -3 scripts/seed-images.py --content m:... --video ... --for-name "白色巨塔"

  # 只看会抽哪几帧、不上传
  py -3 scripts/seed-images.py --content m:... --video ... --dry-run

说明：
  - 默认上传 pixhost.to（UBITS 明确接受；tey 也可用）。imgbox 作为可选备选；
    gifyu 作为超过 10MB 的 4K 大图备用，直连被挡时用 --proxy。
  - 截图默认最大宽度 3840，4K 片源保留 4K，1080p 不放大；--max-width 0 保留原分辨率。
  - 上传前会按图床单图上限检查字节数，超限直接报错，不会进入重试；
    手工运行加 `--shrink-oversize` 才会转 JPG/逐级降宽。
  - 豆影默认走免 Key 网页接口；配了 BOX_SEND_DOUBANINFO_KEY 才走带 Key 的 JSON 接口。
    豆影取不到海报时再退回豆瓣。
  - `--replace --keep-poster` 只换截图段，保留简介第一张图（通常是海报）。
  - 抽帧用本机 ffmpeg；脚本按常见 MoviePilot 路径找，找不到时用 FFMPEG 环境变量。
  - 默认自动挑帧：先抽候选，再按亮度、对比度、锐度和色彩打分，避开黑场和纯色。
  - 默认 JPG；`--format png` 输出真 PNG。HDR/杜比视界自动映射到 SDR。
  - `--burn-subtitles` 会挑一条中文文本字幕烧进截图；图形字幕（PGS/VobSub）先不处理。
  - 写入前会保留 screenshot-overrides.json 里其他内容键。
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import requests
from bsend_media import (
    DEFAULT_FRAME_MAX_WIDTH,
    UPLOAD_CACHE_TTL_DAYS,
    FrameCandidate,
    UploadCacheEntry,
    candidate_fractions,
    choose_chinese_subtitle,
    detect_image_type,
    doubaninfo_poster_from_text,
    ensure_upload_size,
    file_sha256,
    frame_scale_filter,
    frame_stats,
    is_hdr_stream,
    is_video_file_name,
    load_upload_cache_entries,
    pick_spread_candidates,
    prune_upload_cache,
    render_sheet,
    request_with_retry,
    save_upload_cache,
    score_frame,
    select_main_videos,
    subtitle_filter,
    upload_cache_key,
    upload_cache_lock,
    upload_gifyu_file,
    upload_limit,
    upload_pixhost_file,
    write_json_atomic,
)


def default_base() -> Path:
    """运行数据目录；没有 LOCALAPPDATA（Linux CI）时退回用户目录，导入不报错。"""
    local = os.environ.get("LOCALAPPDATA")
    if local:
        return Path(local) / "BoxSend"
    if os.name == "nt":
        return Path.home() / "AppData" / "Local" / "BoxSend"
    return Path.home() / ".local" / "share" / "BoxSend"


BASE = default_base()
REPO = Path(__file__).resolve().parent
OUT = Path(tempfile.gettempdir()) / "bsend-seed-images"
UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:132.0) Gecko/20100101 Firefox/132.0"
DOUBANINFO_API = "https://doubaninfo.com/api.php"
DOUBANINFO_JSON_API = "https://doubaninfo.com/api/v1_douban.php"
FFMPEG_CANDIDATES = [
    Path("C:/CommonTools/MoviePilot-v3/runtime/ffmpeg/ffmpeg.exe"),
]


def find_ffmpeg() -> tuple[Path, Path]:
    env = os.environ.get("FFMPEG")
    if env:
        p = Path(env)
        probe = p.with_name("ffprobe.exe" if p.suffix.lower() == ".exe" else "ffprobe")
        if p.is_file() and probe.is_file():
            return p, probe
    ffmpeg = shutil.which("ffmpeg")
    ffprobe = shutil.which("ffprobe")
    if ffmpeg and ffprobe:
        return Path(ffmpeg), Path(ffprobe)
    for p in FFMPEG_CANDIDATES:
        probe = p.with_name("ffprobe.exe")
        if p.is_file() and probe.is_file():
            return p, probe
    raise SystemExit("找不到 ffmpeg/ffprobe；设置 FFMPEG 环境变量指向 ffmpeg.exe")


def probe_video(ffprobe: Path, video: Path) -> dict:
    p = subprocess.run(
        [
            str(ffprobe),
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            str(video),
        ],
        capture_output=True,
        text=True,
        timeout=120,
        check=False,
    )
    if p.returncode != 0:
        raise RuntimeError(f"ffprobe 失败：{video}\n{p.stderr[-800:]}")
    try:
        return json.loads(p.stdout or "{}")
    except json.JSONDecodeError as exc:
        raise RuntimeError(f"ffprobe 返回不是 JSON：{video}") from exc


def duration_of(probe: dict) -> float:
    try:
        return float((probe.get("format") or {}).get("duration") or 0)
    except (TypeError, ValueError):
        return 0.0


def tonemap_filters(hdr: bool, mode: str) -> list[str]:
    if not hdr or mode == "off":
        return []
    return [
        "libplacebo=tonemapping=bt.2390:colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv",
        (
            "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,"
            "tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p"
        ),
    ]


def _run_ffmpeg(args: list[str], timeout: int) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        args,
        capture_output=True,
        text=True,
        timeout=timeout,
        check=False,
    )


def extract_candidate(
    ffmpeg: Path, video: Path, at: float, hdr: bool, tonemap: str
) -> bytes:
    """抽一张 320x180 RGB 小图，用于打分；失败时抛错由调用方跳过。"""
    base = [
        str(ffmpeg),
        "-hide_banner",
        "-loglevel",
        "error",
        "-ss",
        f"{at:.3f}",
        "-i",
        str(video),
        "-frames:v",
        "1",
        "-pix_fmt",
        "rgb24",
        "-f",
        "rawvideo",
        "-",
    ]
    chains = [
        [*tonemap_filters(hdr, tonemap), "scale=320:180:flags=fast_bilinear"],
        ["scale=320:180:flags=fast_bilinear"],
    ]
    expected = 320 * 180 * 3
    last = ""
    for chain in chains:
        cmd = list(base)
        insert_at = cmd.index("-f")
        cmd[insert_at:insert_at] = ["-vf", ",".join(chain)]
        p = subprocess.run(
            cmd,
            capture_output=True,
            timeout=180,
            check=False,
        )
        if p.returncode == 0 and len(p.stdout) >= expected:
            return p.stdout[:expected]
        last = p.stderr.decode("utf-8", errors="replace")[-500:]
    raise RuntimeError(f"候选帧抽取失败：{last}")


def extract_frame(
    ffmpeg: Path,
    video: Path,
    at: float,
    out: Path,
    *,
    fmt: str,
    hdr: bool,
    tonemap: str,
    subtitle: str = "",
    max_width: int = DEFAULT_FRAME_MAX_WIDTH,
) -> str:
    out.parent.mkdir(parents=True, exist_ok=True)
    chains: list[tuple[str, str]] = []

    def add(label: str, tonemap_filter: str, burn: bool) -> None:
        parts = [tonemap_filter] if tonemap_filter else []
        parts.append(frame_scale_filter(max_width))
        if burn and subtitle:
            # -ss 在输入前会把时间戳归零；字幕滤镜按原片时间取字幕，需要把 PTS 加回去。
            parts.append(f"setpts=PTS+{at:.6f}/TB")
            parts.append(subtitle)
        chain = ",".join(parts)
        if all(chain != existing for _, existing in chains):
            chains.append((label, chain))

    for index, filter_value in enumerate(tonemap_filters(hdr, tonemap)):
        add(("libplacebo", "zscale")[min(index, 1)], filter_value, True)
    add("plain", "", True)

    codec = (
        ["-c:v", "png", "-compression_level", "6", "-pix_fmt", "rgb24"]
        if fmt == "png"
        else ["-c:v", "mjpeg", "-q:v", "2", "-pix_fmt", "yuvj420p"]
    )
    last = ""
    for label, chain in chains:
        p = _run_ffmpeg(
            [
                str(ffmpeg),
                "-hide_banner",
                "-loglevel",
                "error",
                "-ss",
                f"{at:.3f}",
                "-i",
                str(video),
                "-frames:v",
                "1",
                "-vf",
                chain,
                *codec,
                "-an",
                "-sn",
                "-y",
                str(out),
            ],
            timeout=300,
        )
        if p.returncode == 0 and out.is_file() and out.stat().st_size > 0:
            return label
        last = p.stderr[-800:]
    raise RuntimeError(f"抽帧失败：{video} @ {at:.1f}s\n{last}")


FIT_WIDTHS = (3840, 3200, 2560, 1920, 1600, 1280, 1024, 800, 640)


def transcode_jpg(ffmpeg: Path, src: Path, dst: Path, width: int) -> None:
    """把一张图转成 JPG；width 为 0 时只按原尺寸转码，不主动放大。"""
    chain = (
        "scale=trunc(iw/2)*2:trunc(ih/2)*2:flags=lanczos"
        if width <= 0
        else f"scale='min(iw,{width})':-2:flags=lanczos"
    )
    dst.parent.mkdir(parents=True, exist_ok=True)
    p = subprocess.run(
        [
            str(ffmpeg),
            "-hide_banner",
            "-loglevel",
            "error",
            "-i",
            str(src),
            "-frames:v",
            "1",
            "-vf",
            chain,
            "-q:v",
            "3",
            "-pix_fmt",
            "yuvj420p",
            "-y",
            str(dst),
        ],
        capture_output=True,
        timeout=300,
        check=False,
    )
    if p.returncode != 0 or not dst.is_file() or dst.stat().st_size == 0:
        detail = p.stderr.decode("utf-8", errors="replace")[-500:]
        raise RuntimeError(f"转 JPG 失败：{src.name} -> {dst.name}\n{detail}")


def fit_upload_size(
    ffmpeg: Path, path: Path, uploader: str, *, allow_shrink: bool
) -> Path:
    """把超过图床上限的图转 JPG 并逐级降宽；只有自动模式允许改图。"""
    limit = upload_limit(uploader)
    if path.stat().st_size <= limit:
        return path
    if not allow_shrink:
        try:
            ensure_upload_size(path.stat().st_size, uploader, path.name)
        except ValueError as exc:
            raise ValueError(
                f"{exc}；手工运行可加 --shrink-oversize 自动转 JPG/逐级降宽"
            ) from exc
        return path
    print(
        f"  {path.name} 为 {path.stat().st_size:,} 字节，超过 {uploader} 上限 "
        f"{limit:,} 字节，自动转 JPG/降宽",
        file=sys.stderr,
    )
    made: list[Path] = []
    try:
        source = path
        if path.suffix.lower() not in (".jpg", ".jpeg"):
            jpg = path.with_suffix(".jpg")
            transcode_jpg(ffmpeg, path, jpg, 0)
            made.append(jpg)
            if jpg.stat().st_size <= limit:
                return jpg
            source = jpg
        for width in FIT_WIDTHS:
            out = path.with_name(f"{path.stem}-{width}.jpg")
            transcode_jpg(ffmpeg, source, out, width)
            made.append(out)
            if out.stat().st_size <= limit:
                for extra in made:
                    if extra != out:
                        extra.unlink(missing_ok=True)
                return out
        raise ValueError(
            f"{path.name} 转 JPG 并降到 {FIT_WIDTHS[-1]} 宽后仍超过 "
            f"{uploader} 上限 {limit:,} 字节；请降低 --max-width 或换图床"
        )
    except Exception:
        for extra in made:
            extra.unlink(missing_ok=True)
        raise


def upload_imgbox(path: Path) -> str:
    spec = importlib.util.spec_from_file_location("imgbox_upload", REPO / "imgbox-upload.py")
    mod = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(mod)
    s, csrf = mod.create_session()
    gallery = mod.create_gallery(s, csrf)
    data = mod.upload(s, csrf, gallery, [path])
    files = data.get("files") or []
    if not files:
        raise RuntimeError(f"imgbox 没有返回文件：{data}")
    return files[0].get("original_url") or files[0].get("url")


def upload(path: Path, uploader: str, proxy: str = "") -> str:
    if uploader == "pixhost":
        return upload_pixhost_file(path, ua=UA)
    if uploader == "gifyu":
        return upload_gifyu_file(path, ua=UA, proxy=proxy)
    return upload_imgbox(path)


def upload_with_fallback(
    path: Path, uploader: str, proxy: str = "", fallback: str = ""
) -> tuple[str, str]:
    """先走主图床；主图床失败时再走备用图床，返回 (直链, 实际图床)。"""
    try:
        return upload(path, uploader, proxy), uploader
    except (requests.RequestException, RuntimeError, ValueError) as exc:
        if not fallback or fallback == uploader:
            raise
        print(
            f"{uploader} 上传失败（{exc}），改用备用图床 {fallback}",
            file=sys.stderr,
        )
        return upload(path, fallback, proxy), fallback


DOUBAN_API = "https://m.douban.com/rexxar/api/v2/{kind}/{subject}"
DOUBAN_HEADERS = {
    "User-Agent": "Mozilla/5.0 (iPhone; CPU iPhone OS 16_0 like Mac OS X) "
                  "AppleWebKit/605.1.15 Mobile/15E148",
    "Referer": "https://m.douban.com/",
}


def douban_subject_id(value: str) -> str:
    m = re.search(r"/subject/(\d+)", value) or re.search(r"(\d{4,})", value)
    if not m:
        raise SystemExit(f"认不出豆瓣条目：{value}；请传条目 id 或 subject URL")
    return m.group(1)


def doubaninfo_poster(value: str, key: str, api: str, json_api: str) -> str:
    """用豆影取海报。有 Key 先走 JSON 接口，Key 失效/额度用完/没图时退回免 Key 网页接口。"""
    subject = douban_subject_id(value)
    if key:
        try:
            response = request_with_retry(
                "GET",
                json_api,
                params={"url": subject},
                headers={"User-Agent": UA, "X-API-KEY": key},
                timeout=30,
            )
            if response.status_code == 200:
                poster = doubaninfo_poster_from_text(response.text)
                if poster:
                    return poster
                print("豆影带 Key 接口没有返回海报，改用免 Key 网页接口", file=sys.stderr)
            else:
                print(
                    f"豆影带 Key 接口 HTTP {response.status_code}，改用免 Key 网页接口",
                    file=sys.stderr,
                )
        except (requests.RequestException, RuntimeError) as exc:
            print(f"豆影带 Key 接口失败（{exc}），改用免 Key 网页接口", file=sys.stderr)
    response = request_with_retry(
        "POST",
        api,
        data={"url": subject, "douban": "1"},
        headers={
            "User-Agent": UA,
            "Referer": "https://doubaninfo.com/",
            "X-Requested-With": "XMLHttpRequest",
        },
        timeout=30,
    )
    if response.status_code != 200:
        raise RuntimeError(f"豆影 HTTP {response.status_code}")
    poster = doubaninfo_poster_from_text(response.text)
    if not poster:
        raise RuntimeError("豆影没有返回海报")
    return poster


def douban_poster(value: str) -> str:
    """从豆瓣移动接口取条目海报原图。电影和剧集各试一次，只取 pic.large。"""
    subject = douban_subject_id(value)
    key = os.environ.get("BOX_SEND_DOUBANINFO_KEY", "").strip()
    api = (
        os.environ.get("BOX_SEND_DOUBANINFO_API", "").strip()
        or DOUBANINFO_API
    )
    json_api = (
        os.environ.get("BOX_SEND_DOUBANINFO_JSON_API", "").strip()
        or DOUBANINFO_JSON_API
    )
    try:
        return doubaninfo_poster(subject, key, api, json_api)
    except (RuntimeError, requests.RequestException) as exc:
        print(f"豆影海报取不到，改用豆瓣：{exc}", file=sys.stderr)
    last = ""
    for kind in ("movie", "tv"):
        url = DOUBAN_API.format(kind=kind, subject=subject)
        r = requests.get(url, headers=DOUBAN_HEADERS, timeout=30)
        if r.status_code != 200:
            last = f"{kind}: HTTP {r.status_code}"
            continue
        try:
            data = r.json()
        except ValueError:
            last = f"{kind}: 返回不是 JSON"
            continue
        pic = data.get("pic") or {}
        poster = pic.get("large") if isinstance(pic, dict) else ""
        poster = poster or data.get("cover_url") or ""
        if poster:
            return poster
        last = f"{kind}: 没有 pic.large/cover_url"
    raise SystemExit(f"豆瓣条目 {subject} 取不到海报（{last}）")


def resolve_content_key(source_url: str) -> str:
    # coverage 里只存站点键，不存详情 URL；用 bsend 的自动审计/转种日志反查
    for name in ("auto-audit.jsonl", "reseed-log.jsonl"):
        p = BASE / name
        if not p.exists():
            continue
        for line in p.read_text(encoding="utf-8").splitlines():
            try:
                row = json.loads(line)
            except json.JSONDecodeError:
                continue
            if source_url in json.dumps(row, ensure_ascii=False):
                for k in ("content_key", "contentKey", "key"):
                    if row.get(k):
                        return str(row[k])
    raise SystemExit("在审计/转种日志里找不到这个详情 URL 对应的内容键；请直接传 --content")


def resolve_target_contents(
    content: str,
    also_content: list[str],
    for_name: str,
    idx: dict,
) -> tuple[str, list[str]]:
    """把 --content / --also-content / --for-name 合成一个去重后的目标键列表。
    返回 (主内容键, 目标键列表)；只给 --for-name 时，用第一个匹配键做 qB 视频查找。
    """
    targets: list[str] = [content] if content else []
    targets.extend(also_content)
    if for_name:
        matched = [
            key
            for key, entry in (idx.get("contents") or {}).items()
            if for_name in str(entry.get("name", ""))
        ]
        if not matched:
            raise SystemExit(f"coverage.json 里没有名字含「{for_name}」的内容键")
        if not content:
            content = matched[0]
        targets.extend(matched)
    if not content:
        raise SystemExit("必须给 --content、--find-url 或 --for-name")
    return content, list(dict.fromkeys(targets))


def qb_videos(content_key: str) -> list[Path]:
    """从 qB 里找该内容键对应的全部视频文件（取一个已完成的种子）。"""
    cfg = json.loads((BASE / "boxsend.json").read_text(encoding="utf-8"))["downloader"]
    base = cfg["url"].rstrip("/")
    s = requests.Session()
    s.headers.update({"User-Agent": UA})
    s.post(
        base + "/api/v2/auth/login",
        data={"username": cfg["username"], "password": cfg["password"]},
        timeout=30,
    ).raise_for_status()
    idx = json.loads((BASE / "coverage.json").read_text(encoding="utf-8"))
    entry = idx["contents"].get(content_key)
    if not entry:
        raise SystemExit(f"coverage.json 里没有内容键 {content_key}")
    for h in entry.get("torrents", {}):
        info = s.get(base + "/api/v2/torrents/info", params={"hashes": h}, timeout=30).json()
        if not info or float(info[0].get("progress") or 0) < 0.999:
            continue
        files = s.get(base + "/api/v2/torrents/files", params={"hash": h}, timeout=60).json()
        vids = [
            f
            for f in files
            if is_video_file_name(f.get("name", ""))
            and int(f.get("size") or 0) > 0
        ]
        paths = [
            Path(info[0]["save_path"]) / Path(v["name"].replace("/", os.sep))
            for v in vids
        ]
        existing = [path for path in paths if path.is_file()]
        if existing:
            return existing
    raise SystemExit("qB 里没找到这个内容键的完整视频；请用 --video 指定")


def save_poster(data: bytes, out: Path, label: str) -> Path:
    detected = detect_image_type(data)
    if detected is None:
        raise SystemExit(f"{label}不是可识别的图片（文件头不对）")
    ext = detected[1]
    path = Path(str(out) + ext)
    path.write_bytes(data)
    return path


def parse_fractions(value: str) -> list[float]:
    try:
        items = [float(part.strip()) for part in value.split(",") if part.strip()]
    except ValueError as exc:
        raise SystemExit(f"--fractions 不是数字列表：{value}") from exc
    if not items:
        raise SystemExit("--fractions 不能为空")
    for item in items:
        if not 0 <= item <= 1:
            raise SystemExit(f"--fractions 必须在 0 到 1 之间：{item}")
    return items


def choose_single_video_frames(
    ffmpeg: Path,
    video: Path,
    dur: float,
    count: int,
    candidates: int,
    hdr: bool,
    tonemap: str,
) -> list[FrameCandidate]:
    fractions = candidate_fractions(count, candidates)
    scored: list[FrameCandidate] = []
    for fraction in fractions:
        at = dur * fraction
        try:
            pixels = extract_candidate(ffmpeg, video, at, hdr, tonemap)
            stats = frame_stats(pixels, 320, 180)
            scored.append(FrameCandidate(at=at, score=score_frame(stats)))
        except Exception as exc:  # noqa: BLE001 - 单帧失败不应让整批截图失败
            print(f"  跳过 {at:.1f}s：{exc}", file=sys.stderr)
    if not scored:
        raise SystemExit(f"所有候选帧都抽不出来：{video}")
    picked = pick_spread_candidates(scored, count, max(2.0, dur * 0.12))
    if len(picked) < count:
        print(f"  只挑到 {len(picked)} 帧，少于要求的 {count} 帧", file=sys.stderr)
    return picked


def choose_multi_video_frames(
    ffmpeg: Path,
    videos: list[Path],
    probes: list[dict],
    hdr_flags: list[bool],
    count: int,
    tonemap: str,
) -> list[FrameCandidate]:
    picked: list[FrameCandidate] = []
    for index, video in enumerate(videos[:count]):
        dur = duration_of(probes[index])
        if dur <= 0:
            raise SystemExit(f"读不到视频时长：{video}")
        fractions = candidate_fractions(1, 3)
        best: FrameCandidate | None = None
        for fraction in fractions:
            at = dur * fraction
            try:
                pixels = extract_candidate(ffmpeg, video, at, hdr_flags[index], tonemap)
                score = score_frame(frame_stats(pixels, 320, 180))
            except Exception as exc:  # noqa: BLE001
                print(f"  跳过 {video.name} @ {at:.1f}s：{exc}", file=sys.stderr)
                continue
            if best is None or score > best.score:
                best = FrameCandidate(at=at, score=score)
        if best is None:
            raise SystemExit(f"所有候选帧都抽不出来：{video}")
        picked.append(best)
    return picked


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--content", help="coverage.json 的内容键，例如 m:5dde...")
    ap.add_argument("--also-content", action="append", default=[], help="同一批图也写入这些内容键（可重复）")
    ap.add_argument("--for-name", help="按 coverage.json 内容名子串匹配，把同一批图写入所有匹配内容键")
    ap.add_argument("--find-url", help="按详情 URL 在审计/转种日志里反查内容键")
    ap.add_argument("--video", action="append", help="本地视频路径，可重复；不传则从 qB 找")
    ap.add_argument("--count", type=int, default=3, help="抽几张截图（默认 3）")
    ap.add_argument("--candidates", type=int, default=0, help="单条视频先抽多少张候选来打分（默认按张数自动）")
    ap.add_argument("--fractions", default="", help="手动指定时间比例，逗号分隔；不给则自动挑帧")
    ap.add_argument("--format", choices=["png", "jpg"], default="jpg", help="截图真实格式（默认 jpg）")
    ap.add_argument(
        "--max-width",
        type=int,
        default=DEFAULT_FRAME_MAX_WIDTH,
        help="截图最大宽度：默认 3840（4K 片源保留 4K，1080p 不放大）；0 表示保留原分辨率",
    )
    ap.add_argument("--tonemap", choices=["auto", "off"], default="auto", help="HDR/杜比视界是否映射到 SDR")
    ap.add_argument("--burn-subtitles", action="store_true", help="把一条中文文本字幕烧进截图")
    ap.add_argument("--poster-url", help="海报原图 URL（豆瓣图会带 Referer 下载）")
    ap.add_argument("--poster-file", help="本机已有海报文件，直接上传，不再下载")
    ap.add_argument("--douban", help="豆瓣条目 id 或 subject URL；自动取条目海报")
    ap.add_argument("--uploader", choices=["pixhost", "imgbox", "gifyu"], default="pixhost")
    ap.add_argument(
        "--fallback-uploader",
        choices=["pixhost", "imgbox", "gifyu"],
        default="",
        help="主图床失败时改用的备用图床；留空表示不换",
    )
    ap.add_argument(
        "--proxy",
        default=os.environ.get("BOX_SEND_IMAGE_PROXY", ""),
        help="上传代理，例如 http://127.0.0.1:7890；gifyu 直连被挡时用",
    )
    ap.add_argument(
        "--replace",
        action="store_true",
        help="提交时先剪掉源简介全部图片，只用这批图（源图本机能开、目标站打不开时用）",
    )
    ap.add_argument(
        "--keep-poster",
        action="store_true",
        help="配合 --replace：保留简介第一张图（通常是海报），只替换后面的截图",
    )
    ap.add_argument(
        "--auto",
        action="store_true",
        help="标记为自动截图清单；发种流程发现图片仍不足时会重抽覆盖。手工清单不要加",
    )
    ap.add_argument(
        "--shrink-oversize",
        action="store_true",
        help="手工运行时也允许把超过图床上限的图转 JPG/逐级降宽；默认直接报错，避免悄悄改图",
    )
    ap.add_argument(
        "--upload-cache",
        default="",
        help="上传结果缓存路径；默认放在截图清单同目录的 screenshot-uploads.json",
    )
    ap.add_argument(
        "--upload-cache-days",
        type=int,
        default=UPLOAD_CACHE_TTL_DAYS,
        help=f"上传缓存保留天数；默认 {UPLOAD_CACHE_TTL_DAYS} 天，0 表示不按时间清理",
    )
    ap.add_argument(
        "--refresh-uploads",
        action="store_true",
        help="忽略上传缓存，重新上传全部图片",
    )
    ap.add_argument("--out", default=str(BASE / "screenshot-overrides.json"))
    ap.add_argument("--sheet", help="把抽出的图写成一张本地 HTML 预览页（素材工作台）")
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()
    if args.keep_poster and not args.replace:
        raise SystemExit("--keep-poster 要和 --replace 一起用")
    if args.upload_cache_days < 0:
        raise SystemExit("--upload-cache-days 不能是负数")

    content = args.content or (resolve_content_key(args.find_url) if args.find_url else "")
    idx = {}
    if args.for_name:
        idx_path = BASE / "coverage.json"
        try:
            idx = json.loads(idx_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            raise SystemExit(f"读不了 {idx_path}：{exc}") from exc
    content, targets = resolve_target_contents(
        content, args.also_content, args.for_name or "", idx
    )

    explicit = bool(args.video)
    videos = [Path(v) for v in args.video] if args.video else qb_videos(content)
    if not explicit:
        videos = select_main_videos(videos, max(1, args.count))
    videos = videos[: max(1, args.count)] if explicit else videos
    missing = [str(v) for v in videos if not v.is_file()]
    if missing:
        raise SystemExit("视频不存在：" + ", ".join(missing))
    if not videos:
        raise SystemExit("没有可抽帧的视频")

    ffmpeg, ffprobe = find_ffmpeg()
    probes = [probe_video(ffprobe, video) for video in videos]
    durations = [duration_of(probe) for probe in probes]
    if any(duration <= 0 for duration in durations):
        raise SystemExit("读不到视频时长：" + ", ".join(str(v) for v, d in zip(videos, durations) if d <= 0))
    hdr_flags = [any(
        is_hdr_stream(stream)
        for stream in (probe.get("streams") or [])
        if stream.get("codec_type") == "video"
    ) for probe in probes]

    OUT.mkdir(parents=True, exist_ok=True)
    safe = content.replace(":", "_")
    suffix = ".png" if args.format == "png" else ".jpg"

    poster_url = args.poster_url
    if args.douban:
        try:
            poster_url = douban_poster(args.douban)
        except SystemExit as exc:
            print(f"豆瓣海报取不到，继续只用视频截图：{exc}", file=sys.stderr)
            poster_url = ""
    if args.poster_file and poster_url:
        raise SystemExit("--poster-file 和 --poster-url/--douban 只能选一个")
    poster: Path | None = None
    if args.poster_file:
        src = Path(args.poster_file)
        if not src.is_file() or src.stat().st_size == 0:
            raise SystemExit(f"海报文件不存在或为空：{src}")
        poster = save_poster(src.read_bytes(), OUT / f"{safe}-poster", "海报")
    elif poster_url:
        r = requests.get(
            poster_url,
            headers={"User-Agent": UA, "Referer": "https://movie.douban.com/"},
            timeout=60,
        )
        r.raise_for_status()
        if not r.content:
            raise SystemExit("海报下载为空")
        poster = save_poster(r.content, OUT / f"{safe}-poster", "海报")

    subtitle_filters: list[str] = [""] * len(videos)
    if args.burn_subtitles:
        for index, probe in enumerate(probes):
            chosen = choose_chinese_subtitle(probe.get("streams") or [])
            if chosen is None:
                print(f"  {videos[index].name} 没找到中文文本字幕，跳过烧录", file=sys.stderr)
                continue
            ordinal, stream = chosen
            subtitle_filters[index] = subtitle_filter(videos[index], ordinal)
            title = (stream.get("tags") or {}).get("title") or stream.get("codec_name") or "字幕"
            print(f"  {videos[index].name} 烧录字幕：{title}", file=sys.stderr)

    plan: list[dict[str, object]] = []
    if args.fractions:
        fractions = parse_fractions(args.fractions)
        if len(videos) == 1:
            chosen_frames = [
                FrameCandidate(at=durations[0] * fraction, score=0.0)
                for fraction in fractions[: max(1, args.count)]
            ]
        else:
            chosen_frames = [
                FrameCandidate(at=durations[index] * fractions[0], score=0.0)
                for index in range(min(len(videos), max(1, args.count)))
            ]
    elif len(videos) == 1:
        chosen_frames = choose_single_video_frames(
            ffmpeg,
            videos[0],
            durations[0],
            max(1, args.count),
            args.candidates or max(9, max(1, args.count) * 3),
            hdr_flags[0],
            args.tonemap,
        )
    else:
        chosen_frames = choose_multi_video_frames(
            ffmpeg,
            videos,
            probes,
            hdr_flags,
            max(1, args.count),
            args.tonemap,
        )

    shots: list[Path] = []
    if poster is not None:
        shots.append(poster)
    video_index = 0
    for index, frame in enumerate(chosen_frames, 1):
        if len(videos) > 1:
            video_index = min(index - 1, len(videos) - 1)
        else:
            video_index = 0
        out = OUT / f"{safe}-{index}{suffix}"
        sub = subtitle_filters[video_index] if video_index < len(subtitle_filters) else ""
        chain = extract_frame(
            ffmpeg,
            videos[video_index],
            frame.at,
            out,
            fmt=args.format,
            hdr=hdr_flags[video_index],
            tonemap=args.tonemap,
            subtitle=sub,
            max_width=args.max_width,
        )
        if hdr_flags[video_index] and args.tonemap == "auto" and chain == "plain":
            print(
                f"  {videos[video_index].name} HDR 映射失败，已退回普通缩放",
                file=sys.stderr,
            )
        shots.append(out)
        plan.append(
            {
                "video": str(videos[video_index]),
                "at": round(frame.at, 3),
                "score": round(frame.score, 4),
                "hdr": hdr_flags[video_index],
                "subtitles": bool(sub),
                "chain": chain,
            }
        )

    print(f"内容键 {content}；生成 {len(shots)} 张素材：", file=sys.stderr)
    for p in shots:
        print(f"  {p} ({p.stat().st_size} 字节)", file=sys.stderr)

    oversize: list[str] = []
    fitted: list[Path] = []
    for p in shots:
        try:
            fitted.append(
                fit_upload_size(
                    ffmpeg,
                    p,
                    args.uploader,
                    allow_shrink=args.auto or args.shrink_oversize,
                )
            )
        except (ValueError, RuntimeError) as exc:
            oversize.append(str(exc))
            fitted.append(p)
    shots = fitted
    if oversize:
        print("上传前检查不通过：", file=sys.stderr)
        for item in oversize:
            print(f"  {item}", file=sys.stderr)
        if not args.dry_run:
            raise SystemExit("图片超过图床上限，未上传；按上面的提示缩图后重跑")
    else:
        print(
            f"上传前检查通过：每张都不超过 {upload_limit(args.uploader):,} 字节",
            file=sys.stderr,
        )

    sheet_path = ""
    if args.sheet:
        sheet = Path(args.sheet)
        sheet.parent.mkdir(parents=True, exist_ok=True)
        sheet.write_text(render_sheet(content, shots, plan), encoding="utf-8")
        sheet_path = str(sheet)
        print(f"素材预览页：{sheet}", file=sys.stderr)
    if args.dry_run:
        print(
            json.dumps(
                {
                    "ok": True,
                    "dry_run": True,
                    "content": content,
                    "contents": targets,
                    "local": [str(p) for p in shots],
                    "plan": plan,
                    "format": args.format,
                    "max_width": args.max_width,
                    "oversize": oversize,
                    "auto": args.auto,
                    "sheet": sheet_path,
                },
                ensure_ascii=False,
            )
        )
        return 0

    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    cache_path = Path(args.upload_cache) if args.upload_cache else out.parent / "screenshot-uploads.json"
    try:
        load_upload_cache_entries(cache_path)
    except (ValueError, TypeError) as exc:
        backup = cache_path.with_name(cache_path.name + ".corrupt")
        try:
            cache_path.replace(backup)
        except OSError:
            backup = None
        print(
            f"上传缓存损坏，已改用空缓存继续：{exc}"
            + (f"（旧文件备份到 {backup}）" if backup else ""),
            file=sys.stderr,
        )

    urls: list[str] = []
    reused = 0
    for p in shots:
        digest = file_sha256(p)
        keys = [upload_cache_key(args.uploader, digest)]
        if args.fallback_uploader and args.fallback_uploader != args.uploader:
            keys.append(upload_cache_key(args.fallback_uploader, digest))
        cached = ""
        uploaded = ""
        # 锁要包住“查缓存 → 上传 → 写缓存”：两个进程同时看到未命中时，
        # 后拿到锁的会先看到前一个刚写的直链，不再重复上传同一张图。
        with upload_cache_lock(cache_path):
            try:
                cache = load_upload_cache_entries(cache_path)
            except (ValueError, TypeError) as exc:
                raise SystemExit(f"上传缓存读不了，拒绝覆盖：{exc}") from exc
            cache, removed = prune_upload_cache(cache, args.upload_cache_days)
            if removed:
                try:
                    save_upload_cache(cache_path, cache)
                except OSError as exc:
                    print(
                        f"警告：过期上传缓存清不掉（{exc}）；本次仍继续上传",
                        file=sys.stderr,
                    )
            if not args.refresh_uploads:
                for key in keys:
                    entry = cache.get(key)
                    if entry:
                        cached = entry.url
                        break
            if cached:
                print(f"沿用已上传：{p.name} -> {cached}", file=sys.stderr)
            else:
                uploaded, used = upload_with_fallback(
                    p, args.uploader, args.proxy, args.fallback_uploader
                )
                cache[upload_cache_key(used, digest)] = UploadCacheEntry(
                    uploaded, time.time()
                )
                try:
                    save_upload_cache(cache_path, cache)
                except OSError as exc:
                    print(
                        f"警告：上传缓存写不进去（{exc}）；这张图已上传，但下次可能重复上传",
                        file=sys.stderr,
                    )
        if cached:
            urls.append(cached)
            reused += 1
            continue
        urls.append(uploaded)
    print("上传结果：", file=sys.stderr)
    for p, u in zip(shots, urls):
        print(f"  {p.name} -> {u}", file=sys.stderr)

    old = {}
    if out.exists():
        try:
            old = json.loads(out.read_text(encoding="utf-8"))
        except json.JSONDecodeError as e:
            raise SystemExit(f"{out} 不是合法 JSON，拒绝覆盖：{e}")
    if not isinstance(old, dict):
        raise SystemExit(f"{out} 顶层不是对象，拒绝覆盖")
    for key in targets:
        if args.replace:
            value: dict[str, object] = {"images": urls, "replace": True}
            if args.keep_poster:
                value["keep_poster"] = True
            if args.auto:
                value["auto"] = True
            old[key] = value
        else:
            old[key] = urls
    write_json_atomic(out, old)
    print(
        json.dumps(
            {
                "ok": True,
                "content": content,
                "contents": targets,
                "images": urls,
                "replace": args.replace,
                "keep_poster": args.keep_poster,
                "auto": args.auto,
                "manifest": str(out),
                "upload_cache": str(cache_path),
                "reused": reused,
                "plan": plan,
                "format": args.format,
                "max_width": args.max_width,
                "sheet": sheet_path,
            },
            ensure_ascii=False,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
