#!/usr/bin/env python3
"""BoxSend 维护脚本共用的图片与截图工具。

图片部分按文件头认类型、传 pixhost 并返回可用直链；截图部分提供候选帧
打分、剧集正片选择、中文字幕判断和本地素材预览页。pixhost 的 show 页和
缩略图节点不一定是 img3，必须用接口返回的 th_url 反推。
"""

from __future__ import annotations

import hashlib
import io
import json
import os
import re
import tempfile
import time
from contextlib import contextmanager
from dataclasses import dataclass
from html import escape
from pathlib import Path
from urllib.parse import urlsplit, urlunsplit

import requests

UA = (
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 "
    "(KHTML, like Gecko) Chrome/124.0 Safari/537.36"
)

# 各图床的单图上限，单位字节。Pixhost 官方 API 文档写 10 MB；imgbox 实测
# 也是 10 MB；gifyu 首页写 100 MB。用十进制上界，避免 10 MiB 的歧义。
UPLOAD_LIMITS = {
    "pixhost": 10_000_000,
    "imgbox": 10_000_000,
    "gifyu": 100_000_000,
}
DEFAULT_FRAME_MAX_WIDTH = 3840
VIDEO_EXTS = {
    ".mkv",
    ".mp4",
    ".ts",
    ".m2ts",
    ".mts",
    ".mov",
    ".avi",
    ".wmv",
    ".webm",
    ".flv",
    ".rmvb",
}


def is_video_file_name(name: str) -> bool:
    """按扩展名判断 qB 文件清单里的条目是不是可抽帧的视频。"""
    return Path(name).suffix.lower() in VIDEO_EXTS


def upload_limit(uploader: str) -> int:
    """返回图床的单图上限；未知图床直接报错，避免绕过检查。"""
    try:
        return UPLOAD_LIMITS[uploader]
    except KeyError as exc:
        raise ValueError(f"未知图床：{uploader}") from exc


def ensure_upload_size(size: int, uploader: str, label: str = "") -> None:
    """上传前检查字节数；超限时给出可执行的缩图建议。"""
    limit = upload_limit(uploader)
    if size > limit:
        name = label or "图片"
        raise ValueError(
            f"{name} 为 {size:,} 字节，超过 {uploader} 单图上限 {limit:,} 字节；"
            "请改用 --format jpg、降低 --max-width，或换用 gifyu"
        )


def write_json_atomic(path: Path, data: dict) -> None:
    """把 JSON 写到同目录临时文件，fsync 后再原子替换目标文件。

    截图清单是发布流程的输入；直接 write_text 遇到断电、磁盘满或进程被杀时，
    可能留下半截 JSON，下一次审阅会把它当损坏文件拒绝读取。临时文件放在同目录，
    os.replace 才能保证同一文件系统内原子替换。
    """
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(
        prefix=f".{path.name}.", suffix=".tmp", dir=str(path.parent)
    )
    try:
        with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as fh:
            fh.write(json.dumps(data, ensure_ascii=False, indent=2))
            fh.write("\n")
            fh.flush()
            os.fsync(fh.fileno())
        os.replace(tmp_name, path)
        tmp_name = ""
    finally:
        if tmp_name:
            Path(tmp_name).unlink(missing_ok=True)


def file_sha256(path: Path) -> str:
    """按文件内容算指纹，用来复用已经上传成功的图片。"""
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def upload_cache_key(uploader: str, digest: str) -> str:
    """上传缓存键：图床加内容指纹，换图床不会误用另一个站的链接。"""
    return f"{uploader}:{digest}"


UPLOAD_CACHE_VERSION = 2
UPLOAD_CACHE_TTL_DAYS = 30


@dataclass(frozen=True)
class UploadCacheEntry:
    """一条上传结果；带时间是为了让缓存能按天清理，不会无限长。"""

    url: str
    uploaded_at: float


def _cache_entry_age_ok(entry: UploadCacheEntry, cutoff: float) -> bool:
    return entry.uploaded_at >= cutoff


def _parse_upload_cache(
    data: object, now: float, legacy_at: float
) -> dict[str, UploadCacheEntry]:
    if not isinstance(data, dict):
        raise TypeError("上传缓存顶层不是对象")
    cleaned: dict[str, UploadCacheEntry] = {}
    versioned = data.get("version") == UPLOAD_CACHE_VERSION
    raw_entries = data.get("entries") if versioned else data
    if not isinstance(raw_entries, dict):
        return {}
    for key, value in raw_entries.items():
        if not isinstance(key, str):
            continue
        if versioned:
            if not isinstance(value, dict):
                continue
            url = value.get("url")
            uploaded_at = value.get("uploaded_at")
            if not isinstance(url, str) or not url.startswith("http"):
                continue
            if (
                not isinstance(uploaded_at, (int, float))
                or isinstance(uploaded_at, bool)
                or uploaded_at <= 0
            ):
                uploaded_at = now
        else:
            # 旧格式是 key -> URL，没有每张图的时间；用缓存文件的修改时间近似，
            # 这样长期没动的旧缓存会过期，不会每次读都按“现在”续命。
            url = value
            uploaded_at = legacy_at
            if not isinstance(url, str) or not url.startswith("http"):
                continue
        cleaned[key] = UploadCacheEntry(url, float(uploaded_at))
    return cleaned


def load_upload_cache_entries(
    path: Path, *, now: float | None = None
) -> dict[str, UploadCacheEntry]:
    """读上传缓存；兼容旧版纯 URL 映射，损坏时抛 ValueError/TypeError。"""
    if not path.exists():
        return {}
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise ValueError(f"上传缓存不是合法 JSON：{exc}") from exc
    current = time.time() if now is None else now
    try:
        legacy_at = path.stat().st_mtime
    except OSError:
        legacy_at = current
    return _parse_upload_cache(data, current, legacy_at)


def load_upload_cache(path: Path) -> dict[str, str]:
    """返回 key -> URL 的只读视图，保留给旧调用方和测试。"""
    return {
        key: entry.url
        for key, entry in load_upload_cache_entries(path).items()
    }


def save_upload_cache(
    path: Path,
    cache: dict[str, str] | dict[str, UploadCacheEntry],
    *,
    now: float | None = None,
) -> None:
    """原子写上传缓存；每传完一张就落盘，失败重跑时不会重复上传前面的图。"""
    current = time.time() if now is None else now
    entries: dict[str, dict[str, object]] = {}
    for key, value in cache.items():
        if isinstance(value, UploadCacheEntry):
            entry = value
        else:
            entry = UploadCacheEntry(value, current)
        entries[key] = {
            "url": entry.url,
            "uploaded_at": round(entry.uploaded_at, 3),
        }
    write_json_atomic(
        path,
        {"version": UPLOAD_CACHE_VERSION, "entries": entries},
    )


def prune_upload_cache(
    cache: dict[str, UploadCacheEntry],
    max_age_days: int,
    *,
    now: float | None = None,
) -> tuple[dict[str, UploadCacheEntry], int]:
    """按上传时间清理过期项；max_age_days <= 0 表示不按时间清理。"""
    if max_age_days <= 0:
        return cache, 0
    cutoff = (time.time() if now is None else now) - max_age_days * 86400
    kept = {
        key: entry
        for key, entry in cache.items()
        if _cache_entry_age_ok(entry, cutoff)
    }
    return kept, len(cache) - len(kept)


@contextmanager
def upload_cache_lock(
    path: Path,
    *,
    wait_secs: float = 900.0,
    stale_secs: float = 3600.0,
):
    """串行化“查缓存 → 上传 → 写缓存”，避免另一个进程在同一窗口重复上传。

    上传期间可能联网几十秒到几分钟，所以等待上限放宽到 15 分钟；锁文件超过
    1 小时没更新才当崩溃残留接管。进程崩溃在上传成功和写缓存之间时仍可能留下
    一张图床孤儿图，这是外部图床没有事务接口的硬边界，不能假装完全消除。
    """
    lock_path = path.with_name(f"{path.name}.lock")
    lock_path.parent.mkdir(parents=True, exist_ok=True)
    token_value = f"{os.getpid()}-{time.time_ns()}"
    token = f"pid={os.getpid()}\ntoken={token_value}\n"
    expected = f"token={token_value}"
    deadline = time.time() + wait_secs
    while True:
        try:
            fd = os.open(lock_path, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
            try:
                written = os.write(fd, token.encode("ascii"))
                if written != len(token):
                    raise OSError("上传缓存锁 token 写入不完整")
            except BaseException:
                lock_path.unlink(missing_ok=True)
                raise
            finally:
                os.close(fd)
            break
        except FileExistsError:
            try:
                age = time.time() - lock_path.stat().st_mtime
            except FileNotFoundError:
                continue
            if age > stale_secs:
                stale = lock_path.with_name(
                    f"{lock_path.name}.stale-{os.getpid()}-{time.time_ns()}"
                )
                try:
                    os.replace(lock_path, stale)
                except FileNotFoundError:
                    continue
                except OSError as exc:
                    if time.time() >= deadline:
                        raise TimeoutError(
                            f"上传缓存锁清不掉：{lock_path}；{exc}"
                        ) from exc
                    time.sleep(0.2)
                    continue
                else:
                    stale.unlink(missing_ok=True)
                continue
            if time.time() >= deadline:
                raise TimeoutError(
                    f"上传缓存锁被占用超过 {wait_secs:.0f} 秒：{lock_path}；"
                    "确认没有另一个 seed-images 进程后再重试"
                )
            time.sleep(0.2)
    try:
        yield
    finally:
        try:
            content = lock_path.read_text(encoding="ascii")
        except FileNotFoundError:
            content = ""
        if any(line.strip() == expected for line in content.splitlines()):
            lock_path.unlink(missing_ok=True)


def frame_scale_filter(max_width: int = DEFAULT_FRAME_MAX_WIDTH) -> str:
    """生成截图缩放滤镜。

    max_width 为 0 时保留原分辨率；大于 0 时只缩小、不放大，并保证高度为偶数
    （JPG 的 yuvj420p 要求偶数尺寸）。默认 3840，4K 片源保持 4K，1080p 不放大。
    """
    if max_width < 0:
        raise ValueError("max_width 不能是负数")
    if max_width == 0:
        return "scale=trunc(iw/2)*2:trunc(ih/2)*2:flags=lanczos"
    return f"scale='min(iw,{max_width})':-2:flags=lanczos"


def doubaninfo_poster_from_text(text: str) -> str:
    """从豆影 JSON 或免 Key BBCode 里取海报；success=false 或没有图时返回空。"""
    stripped = text.strip()
    if stripped.startswith("{"):
        try:
            data = json.loads(stripped)
        except ValueError:
            data = None
        if not isinstance(data, dict) or data.get("success") is False:
            return ""
        for key in ("poster", "cover"):
            value = data.get(key)
            if isinstance(value, str) and value.strip():
                return value.strip()
        return ""
    match = re.search(r"\[img\](https?://[^\s\]]+)\[/img\]", stripped, re.IGNORECASE)
    return match.group(1).strip() if match else ""


def doubaninfo_poster_from_json(text: str) -> str:
    """兼容旧调用：只按 JSON 解析。"""
    return doubaninfo_poster_from_text(text)


RETRYABLE_STATUS = {429, 500, 502, 503, 504}


def request_with_retry(
    method: str,
    url: str,
    *,
    attempts: int = 3,
    backoff: float = 1.0,
    timeout: int = 30,
    **kwargs: object,
) -> requests.Response:
    """对临时网络错误和 429/5xx 做有限重试；403/404 等明确拒绝立即返回。

    豆影免 Key 接口是站方网页前端接口，偶发 502/Cloudflare 限流很常见。
    只在明确可恢复的状态上重试，避免把登录墙或参数错误当成网络抖动。
    """
    last: Exception | None = None
    for attempt in range(max(1, attempts)):
        try:
            response = requests.request(method, url, timeout=timeout, **kwargs)
        except (requests.ConnectionError, requests.Timeout) as exc:
            last = exc
        else:
            if response.status_code not in RETRYABLE_STATUS:
                return response
            last = RuntimeError(f"HTTP {response.status_code}")
        if attempt + 1 < attempts:
            time.sleep(backoff * (2**attempt))
    raise RuntimeError(f"请求 {url} 连续失败：{last}")


_IMAGE_TYPES = (
    (b"\x89PNG\r\n\x1a\n", "image/png", ".png"),
    (b"\xff\xd8\xff", "image/jpeg", ".jpg"),
    (b"GIF87a", "image/gif", ".gif"),
    (b"GIF89a", "image/gif", ".gif"),
    (b"BM", "image/bmp", ".bmp"),
    (b"II*\x00", "image/tiff", ".tif"),
    (b"MM\x00*", "image/tiff", ".tif"),
)

_PIXHOST_SHOW = re.compile(r"^https?://pixhost\.(to|cc)/show/(.+)$", re.IGNORECASE)
_PIXHOST_THUMB_HOST = re.compile(
    r"^t(\d+)\.pixhost\.(to|cc)$", re.IGNORECASE
)


def detect_image_type(data: bytes) -> tuple[str, str] | None:
    """按文件头返回 (Content-Type, 扩展名)；认不出返回 None。"""
    for magic, mime, ext in _IMAGE_TYPES:
        if data.startswith(magic):
            return mime, ext
    if len(data) >= 12 and data[:4] == b"RIFF" and data[8:12] == b"WEBP":
        return "image/webp", ".webp"
    if len(data) >= 12 and data[4:8] == b"ftyp":
        brand = data[8:12]
        if brand in (b"avif", b"avis"):
            return "image/avif", ".avif"
        if brand in (b"heic", b"heix", b"mif1", b"msf1"):
            return "image/heic", ".heic"
    return None


def image_name_with_real_ext(name: str, data: bytes) -> tuple[str, str, str]:
    """返回 (上传文件名, Content-Type, 扩展名)，文件名后缀按真实字节纠正。"""
    detected = detect_image_type(data)
    if detected is None:
        raise ValueError(f"认不出图片格式或文件头不合法：{name}")
    mime, ext = detected
    stem = Path(name).stem or "image"
    return f"{stem}{ext}", mime, ext


def pixhost_direct_url(show_url: str, th_url: str = "", ext: str = "") -> str:
    """把 pixhost 接口回包转成原图直链。

    th_url 形如 https://t2.pixhost.to/thumbs/7443/815....jpg，
    原图应回到 https://img2.pixhost.to/images/7443/815....jpg。
    只有 show_url 时才退回 img3，保持旧行为并避免把节点写死在新上传里。
    ext 给出真实扩展名时会纠正 URL 后缀，防止接口给 .jpg 但内容是 PNG。
    """
    if th_url:
        parsed = urlsplit(th_url)
        host_match = _PIXHOST_THUMB_HOST.match(parsed.hostname or "")
        if host_match:
            node, tld = host_match.groups()
            path = parsed.path
            if path.startswith("/thumbs/"):
                path = "/images/" + path[len("/thumbs/") :]
            elif not path.startswith("/images/"):
                path = "/images" + path
            if ext:
                path = str(Path(path).with_suffix(ext)).replace("\\", "/")
            return urlunsplit(
                ("https", f"img{node}.pixhost.{tld}", path, parsed.query, "")
            )
        if parsed.hostname and parsed.hostname.startswith("img"):
            path = parsed.path
            if ext:
                path = str(Path(path).with_suffix(ext)).replace("\\", "/")
            return urlunsplit(("https", parsed.hostname, path, parsed.query, ""))

    match = _PIXHOST_SHOW.match(show_url.strip())
    if not match:
        raise ValueError(f"pixhost 没有可识别的 show_url/th_url：{show_url!r}")
    tld, tail = match.groups()
    if ext:
        tail = str(Path(tail).with_suffix(ext)).replace("\\", "/")
    return f"https://img3.pixhost.{tld}/images/{tail}"


def upload_pixhost_bytes(
    data: bytes,
    name: str,
    *,
    ua: str = UA,
    timeout: int = 120,
    attempts: int = 6,
    sleep_secs: float = 4.0,
) -> str:
    """上传一张图片到 pixhost，返回原图直链；类型和文件名按真实字节纠正。"""
    ensure_upload_size(len(data), "pixhost", name)
    safe_name, mime, ext = image_name_with_real_ext(name, data)
    last: Exception | None = None
    for attempt in range(attempts):
        try:
            response = requests.post(
                "https://api.pixhost.to/images",
                data={"content_type": "0", "max_th_size": "420"},
                files={"img": (safe_name, io.BytesIO(data), mime)},
                headers={"User-Agent": ua, "Accept": "application/json"},
                timeout=timeout,
            )
            response.raise_for_status()
            payload = response.json() or {}
            show = str(payload.get("show_url") or "")
            thumb = str(payload.get("th_url") or "")
            if not show and not thumb:
                raise RuntimeError(f"pixhost 返回没有 show_url/th_url：{payload}")
            return pixhost_direct_url(show, thumb, ext)
        except Exception as exc:  # noqa: BLE001 - 网络接口偶发超时，重试可恢复
            last = exc
            if attempt + 1 < attempts:
                time.sleep(sleep_secs)
    raise last or RuntimeError("pixhost 上传失败")


def upload_pixhost_file(path: Path, *, ua: str = UA) -> str:
    ensure_upload_size(path.stat().st_size, "pixhost", path.name)
    data = path.read_bytes()
    return upload_pixhost_bytes(data, path.name, ua=ua)


GIFYU_BASE = "https://gifyu.com"


def _gifyu_session(proxy: str = "") -> requests.Session:
    session = requests.Session()
    session.headers.update({"User-Agent": UA})
    if proxy:
        session.proxies.update({"http": proxy, "https": proxy})
    return session


def upload_gifyu_bytes(
    data: bytes,
    name: str,
    *,
    ua: str = UA,
    timeout: int = 120,
    proxy: str = "",
) -> str:
    """按 gifyu 网页上传协议传图，返回原图直链。

    gifyu 是 Chevereto 3：先 GET 首页拿 auth_token，再 POST 到 json_api。
    这是网页协议，不是公开 API；页面结构变了会明确报错。POST 不自动重试，
    避免网络中断时重复建图。
    """
    ensure_upload_size(len(data), "gifyu", name)
    safe_name, mime, _ = image_name_with_real_ext(name, data)
    session = _gifyu_session(proxy)
    session.headers["User-Agent"] = ua
    try:
        page = session.get(GIFYU_BASE + "/", timeout=30)
        page.raise_for_status()
    except requests.RequestException as exc:
        raise RuntimeError(
            "打不开 gifyu 首页；直连被挡时用 --proxy 或 BOX_SEND_IMAGE_PROXY 配代理"
        ) from exc
    token_match = re.search(
        r'PF\.obj\.config\.auth_token\s*=\s*"([^"]+)"', page.text
    )
    api_match = re.search(r'PF\.obj\.config\.json_api\s*=\s*"([^"]+)"', page.text)
    if not token_match or not api_match:
        raise RuntimeError("gifyu 首页没有 auth_token/json_api（页面结构变了？）")
    try:
        response = session.post(
            api_match.group(1),
            data={
                "action": "upload",
                "type": "file",
                "privacy": "public",
                "nsfw": "0",
                "timestamp": str(int(time.time() * 1000)),
                "auth_token": token_match.group(1),
            },
            files={"source": (safe_name, io.BytesIO(data), mime)},
            headers={
                "Referer": GIFYU_BASE + "/",
                "Origin": GIFYU_BASE,
                "X-Requested-With": "XMLHttpRequest",
            },
            timeout=timeout,
        )
        response.raise_for_status()
    except requests.RequestException as exc:
        raise RuntimeError(f"gifyu 上传请求失败（未自动重试）：{exc}") from exc
    try:
        payload = response.json() or {}
    except ValueError as exc:
        raise RuntimeError(f"gifyu 返回不是 JSON：{response.text[:200]}") from exc
    image = payload.get("image") or {}
    direct = str(image.get("url") or "")
    if not direct:
        nested = image.get("image") or {}
        direct = str(nested.get("url") or image.get("display_url") or "")
    if not direct:
        message = (payload.get("error") or {}).get("message") or payload
        raise RuntimeError(f"gifyu 回包没有图片直链：{message}")
    return direct


def upload_gifyu_file(path: Path, *, ua: str = UA, proxy: str = "") -> str:
    ensure_upload_size(path.stat().st_size, "gifyu", path.name)
    return upload_gifyu_bytes(
        path.read_bytes(), path.name, ua=ua, proxy=proxy
    )


# ---------------------------------------------------------------------------
# 截图选帧与视频选择：纯计算，方便本地测试，不依赖 ffmpeg。
# ---------------------------------------------------------------------------

EPISODE = re.compile(
    r"(?:^|[^A-Za-z0-9])S(\d{1,2})[ ._-]*E(\d{1,3})(?:[^0-9]|$)", re.IGNORECASE
)
EPISODE_X = re.compile(
    r"(?:^|[^A-Za-z0-9])(\d{1,2})x(\d{1,3})(?:[^0-9]|$)", re.IGNORECASE
)
EXTRAS = re.compile(
    r"(?i)(sample|trailer|featurette|extras?|behind[ ._-]?the[ ._-]?scenes|menu|interview)"
)


def episode_of(name: str) -> tuple[int, int] | None:
    text = Path(name).stem
    match = EPISODE.search(text) or EPISODE_X.search(text)
    if not match:
        return None
    return int(match.group(1)), int(match.group(2))


def select_main_videos(paths: list[Path], limit: int) -> list[Path]:
    """按剧集号选正片；没有剧集号时按体积从大到小。

    剧集包优先第一季第一集，再按季/集顺序往后取；花絮、样板、菜单
    在正片足够时排除，避免拿最大文件抽到预告片。
    """
    unique: list[Path] = []
    seen: set[str] = set()
    for path in paths:
        key = str(path).casefold()
        if key not in seen:
            seen.add(key)
            unique.append(path)

    episodes = [(path, episode_of(path.name)) for path in unique]
    main_episodes = [
        (path, ep)
        for path, ep in episodes
        if ep is not None and not EXTRAS.search(path.stem)
    ]
    if main_episodes:
        main_episodes.sort(
            key=lambda item: (item[1][0], item[1][1], item[0].name.casefold())
        )
        chosen = [path for path, _ in main_episodes]
        if len(chosen) < limit:
            extras = [
                path
                for path, ep in episodes
                if ep is None or EXTRAS.search(path.stem)
            ]
            chosen.extend(sorted(extras, key=lambda p: p.stat().st_size, reverse=True))
    elif any(ep is not None for _, ep in episodes):
        # 只有带集号的预告/花絮时，退回收体积最大的，至少能出图。
        chosen = sorted(unique, key=lambda p: p.stat().st_size, reverse=True)
    else:
        chosen = sorted(unique, key=lambda p: p.stat().st_size, reverse=True)

    if len(chosen) > limit:
        chosen = chosen[:limit]
    return chosen


def candidate_fractions(count: int, candidates: int) -> list[float]:
    """在 8%–92% 之间均匀铺候选点，避开片头和片尾字幕。"""
    total = max(count, min(candidates, 24))
    return [0.08 + 0.84 * (index + 0.5) / total for index in range(total)]


def frame_stats(pixels: bytes, width: int, height: int) -> dict[str, float]:
    """从 RGB24 原始帧算亮度、对比度、锐度和色彩丰富度。"""
    if width <= 1 or height <= 1:
        raise ValueError("帧尺寸太小")
    expected = width * height * 3
    if len(pixels) < expected:
        raise ValueError(f"帧数据不足：{len(pixels)} < {expected}")

    total = width * height
    luma = [0.0] * total
    sum_luma = 0.0
    sum_color = 0.0
    for index in range(total):
        base = index * 3
        red, green, blue = pixels[base], pixels[base + 1], pixels[base + 2]
        value = 0.2126 * red + 0.7152 * green + 0.0722 * blue
        luma[index] = value
        sum_luma += value
        sum_color += abs(red - green) + abs((red + green) / 2 - blue)

    mean = sum_luma / total
    variance = sum((value - mean) ** 2 for value in luma) / total
    gradient = 0.0
    gradient_count = 0
    for y in range(height):
        row = y * width
        for x in range(width):
            value = luma[row + x]
            if x:
                gradient += abs(value - luma[row + x - 1])
                gradient_count += 1
            if y:
                gradient += abs(value - luma[row - width + x])
                gradient_count += 1

    return {
        "mean": mean,
        "contrast": variance**0.5,
        "sharpness": gradient / max(1, gradient_count),
        "colorfulness": sum_color / total,
    }


def score_frame(stats: dict[str, float]) -> float:
    """亮度接近中灰、对比和锐度足够、颜色不灰的帧得分更高。"""
    mean = stats.get("mean", 0.0)
    contrast = stats.get("contrast", 0.0)
    sharpness = stats.get("sharpness", 0.0)
    color = stats.get("colorfulness", 0.0)

    brightness = max(0.0, 1.0 - abs(mean - 118.0) / 118.0)
    score = (
        0.30 * brightness
        + 0.30 * min(contrast / 58.0, 1.0)
        + 0.25 * min(sharpness / 18.0, 1.0)
        + 0.15 * min(color / 70.0, 1.0)
    )
    if mean < 18.0 or mean > 238.0 or contrast < 6.0:
        score *= 0.08
    return score


@dataclass(frozen=True)
class FrameCandidate:
    at: float
    score: float


def pick_spread_candidates(
    candidates: list[FrameCandidate], count: int, min_gap: float
) -> list[FrameCandidate]:
    """先按得分贪心选，再保证时间间隔；不够时放宽间隔补齐。"""
    if count <= 0 or not candidates:
        return []
    ordered = sorted(candidates, key=lambda item: (-item.score, item.at))
    picked: list[FrameCandidate] = []
    for gap in (min_gap, min_gap / 2, 0.0):
        for item in ordered:
            if len(picked) >= count:
                break
            if item in picked:
                continue
            if gap <= 0 or all(abs(item.at - other.at) >= gap for other in picked):
                picked.append(item)
        if len(picked) >= count:
            break
    return sorted(picked, key=lambda item: item.at)[:count]


TEXT_SUBTITLE_CODECS = {
    "subrip",
    "srt",
    "ass",
    "ssa",
    "mov_text",
    "webvtt",
    "text",
    "microdvd",
}
CHINESE_LANGS = {
    "chi",
    "zho",
    "zh",
    "chs",
    "cht",
    "chinese",
    "zh-cn",
    "zh-tw",
    "zh-hk",
    "zh-hans",
    "zh-hant",
}


def is_text_subtitle(stream: dict) -> bool:
    codec = str(stream.get("codec_name") or "").lower()
    if codec in TEXT_SUBTITLE_CODECS:
        return True
    return "text" in codec and "pgs" not in codec and "dvd" not in codec


def is_chinese_subtitle(stream: dict) -> bool:
    tags = stream.get("tags") or {}
    language = str(tags.get("language") or stream.get("language") or "").lower()
    language = language.replace("_", "-")
    title = str(tags.get("title") or "")
    if language in CHINESE_LANGS:
        return True
    title_lower = title.lower()
    return any(
        word in title_lower
        for word in ("中", "简", "繁", "chinese", "mandarin")
    )


def choose_chinese_subtitle(streams: list[dict]) -> tuple[int, dict] | None:
    """返回 (字幕序号, 流信息)；序号是字幕流内部的 0 基序号。"""
    subtitles = [
        stream for stream in streams if stream.get("codec_type") == "subtitle"
    ]
    for ordinal, stream in enumerate(subtitles):
        if is_text_subtitle(stream) and is_chinese_subtitle(stream):
            return ordinal, stream
    return None


def is_hdr_stream(stream: dict) -> bool:
    transfer = str(stream.get("color_transfer") or "").lower()
    if transfer in {"smpte2084", "arib-std-b67"}:
        return True
    codec_tag = str(stream.get("codec_tag_string") or "").lower()
    if codec_tag in {"dvh1", "dvhe", "dva1", "dvav"}:
        return True
    side_data = stream.get("side_data_list") or []
    for item in side_data:
        kind = str(item.get("side_data_type") or "").lower()
        if "dovi" in kind or "dolby vision" in kind:
            return True
    return False


def escape_subtitle_path(path: Path) -> str:
    text = str(path).replace("\\", "/")
    return text.replace(":", "\\:").replace("'", "\\'")


def subtitle_filter(video: Path, ordinal: int, style: bool = True) -> str:
    """生成 ffmpeg subtitles 滤镜；ordinal 是字幕流内部的 0 基序号。"""
    base = f"subtitles=filename='{escape_subtitle_path(video)}':si={ordinal}"
    if style:
        return base + ":force_style='FontName=Microsoft YaHei,FontSize=22,Outline=1,Shadow=0'"
    return base


def render_sheet(content: str, images: list[Path], plan: list[dict]) -> str:
    """生成本地素材预览页；图片用 file:// 直链，浏览器直接打开即可。"""
    cards = []
    for path in images:
        uri = path.resolve().as_uri()
        cards.append(
            f'<figure><img src="{escape(uri)}" alt="{escape(path.name)}">'
            f"<figcaption>{escape(path.name)}</figcaption></figure>"
        )
    rows = []
    for item in plan:
        rows.append(
            "<tr>"
            f"<td>{escape(str(item.get('video', '')))}</td>"
            f"<td>{item.get('at', '')}</td>"
            f"<td>{item.get('score', '')}</td>"
            f"<td>{escape(str(item.get('chain', '')))}</td>"
            f"<td>{'是' if item.get('subtitles') else '否'}</td>"
            f"<td>{'是' if item.get('hdr') else '否'}</td>"
            "</tr>"
        )
    return f"""<!doctype html>
<html lang="zh-CN">
<meta charset="utf-8">
<title>BoxSend 素材预览 {escape(content)}</title>
<style>
body {{ font-family: system-ui, sans-serif; margin: 24px; background: #f6f6f6; color: #222; }}
.grid {{ display: flex; flex-wrap: wrap; gap: 16px; }}
figure {{ margin: 0; background: #fff; padding: 8px; border-radius: 8px; }}
img {{ max-width: 420px; height: auto; display: block; }}
figcaption {{ font-size: 12px; color: #666; margin-top: 6px; }}
table {{ border-collapse: collapse; margin-top: 20px; background: #fff; }}
td, th {{ border: 1px solid #ddd; padding: 6px 10px; font-size: 13px; }}
</style>
<h1>素材预览：{escape(content)}</h1>
<div class="grid">{''.join(cards)}</div>
<table><thead><tr><th>视频</th><th>秒</th><th>得分</th><th>处理链</th><th>字幕</th><th>HDR</th></tr></thead>
<tbody>{''.join(rows)}</tbody></table>
</html>
"""