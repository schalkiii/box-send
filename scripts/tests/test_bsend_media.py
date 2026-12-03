#!/usr/bin/env python3
"""bsend_media 的行为测试：图片类型、Pixhost 直链、选帧、选视频、字幕判断。"""

from __future__ import annotations

import json
import os
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

import bsend_media


class ImageTypeTest(unittest.TestCase):
    def test_detect_common_formats(self) -> None:
        cases = {
            b"\x89PNG\r\n\x1a\nrest": (("image/png", ".png")),
            b"\xff\xd8\xff\xe0rest": (("image/jpeg", ".jpg")),
            b"GIF89a-rest": (("image/gif", ".gif")),
            b"BMrest": (("image/bmp", ".bmp")),
            b"II*\x00rest": (("image/tiff", ".tif")),
            b"RIFF\x00\x00\x00\x00WEBPrest": (("image/webp", ".webp")),
            b"\x00\x00\x00\x18ftypavifrest": (("image/avif", ".avif")),
            b"\x00\x00\x00\x18ftypheicrest": (("image/heic", ".heic")),
        }
        for data, expected in cases.items():
            with self.subTest(data=data[:12]):
                self.assertEqual(bsend_media.detect_image_type(data), expected)

    def test_unknown_is_none(self) -> None:
        self.assertIsNone(bsend_media.detect_image_type(b"<html>not an image</html>"))
        self.assertIsNone(bsend_media.detect_image_type(b""))

    def test_name_is_corrected_to_real_suffix(self) -> None:
        name, mime, ext = bsend_media.image_name_with_real_ext(
            "shot.jpg", b"\x89PNG\r\n\x1a\nrest"
        )
        self.assertEqual((name, mime, ext), ("shot.png", "image/png", ".png"))

    def test_fake_image_is_rejected(self) -> None:
        with self.assertRaises(ValueError):
            bsend_media.image_name_with_real_ext("shot.png", b"not really an image")


class PixhostUrlTest(unittest.TestCase):
    def test_uses_node_from_thumb_url(self) -> None:
        url = bsend_media.pixhost_direct_url(
            "https://pixhost.to/show/7443/815956238_m.jpg",
            "https://t2.pixhost.to/thumbs/7443/815956238_m.jpg",
        )
        self.assertEqual(
            url, "https://img2.pixhost.to/images/7443/815956238_m.jpg"
        )

    def test_keeps_cc_domain_and_query(self) -> None:
        url = bsend_media.pixhost_direct_url(
            "", "https://t3.pixhost.cc/thumbs/1/a.png?x=1"
        )
        self.assertEqual(url, "https://img3.pixhost.cc/images/1/a.png?x=1")

    def test_falls_back_to_img3_without_thumb(self) -> None:
        url = bsend_media.pixhost_direct_url(
            "https://pixhost.cc/show/1/a.jpg", ""
        )
        self.assertEqual(url, "https://img3.pixhost.cc/images/1/a.jpg")

    def test_rejects_unknown_url(self) -> None:
        with self.assertRaises(ValueError):
            bsend_media.pixhost_direct_url("https://example.com/a.jpg", "")


class FakeResponse:
    def __init__(self, payload: dict) -> None:
        self.payload = payload

    def raise_for_status(self) -> None:
        return None

    def json(self) -> dict:
        return self.payload


class DoubanInfoPosterTest(unittest.TestCase):
    def test_reads_poster_or_cover(self) -> None:
        self.assertEqual(
            bsend_media.doubaninfo_poster_from_text(
                '{"success":true,"poster":"https://img.example/p.jpg"}'
            ),
            "https://img.example/p.jpg",
        )
        self.assertEqual(
            bsend_media.doubaninfo_poster_from_text(
                '{"success":true,"cover":"https://img.example/c.jpg"}'
            ),
            "https://img.example/c.jpg",
        )

    def test_reads_first_bbcode_image(self) -> None:
        text = "[img]https://doubaninfo.com/dbposter/x.jpg[/img]\n\n[img]https://example.com/s.png[/img]"
        self.assertEqual(
            bsend_media.doubaninfo_poster_from_text(text),
            "https://doubaninfo.com/dbposter/x.jpg",
        )

    def test_rejects_failed_or_empty_payload(self) -> None:
        for text in (
            '{"success":false,"poster":"https://img.example/p.jpg"}',
            '{"success":true,"poster":""}',
            '{"success":true}',
            "not json",
        ):
            with self.subTest(text=text):
                self.assertEqual(bsend_media.doubaninfo_poster_from_text(text), "")


class UploadSizeTest(unittest.TestCase):
    def test_limits_are_decimal_bytes(self) -> None:
        self.assertEqual(bsend_media.upload_limit("pixhost"), 10_000_000)
        self.assertEqual(bsend_media.upload_limit("imgbox"), 10_000_000)
        self.assertEqual(bsend_media.upload_limit("gifyu"), 100_000_000)
        with self.assertRaises(ValueError):
            bsend_media.upload_limit("unknown")

    def test_oversize_is_rejected_before_network(self) -> None:
        with patch("bsend_media.requests.post") as post, self.assertRaises(ValueError):
            bsend_media.upload_pixhost_bytes(
                b"x" * (bsend_media.upload_limit("pixhost") + 1), "big.jpg"
            )
        post.assert_not_called()

    def test_frame_scale_keeps_4k_and_can_keep_original(self) -> None:
        self.assertEqual(
            bsend_media.frame_scale_filter(3840),
            "scale='min(iw,3840)':-2:flags=lanczos",
        )
        self.assertIn("trunc(iw/2)", bsend_media.frame_scale_filter(0))
        self.assertEqual(
            bsend_media.frame_scale_filter(1920),
            "scale='min(iw,1920)':-2:flags=lanczos",
        )
        with self.assertRaises(ValueError):
            bsend_media.frame_scale_filter(-1)


class GifyuUploadTest(unittest.TestCase):
    class Page:
        text = '<script>PF.obj.config.auth_token = "token-123";</script>\n' \
               '<script>PF.obj.config.json_api = "https://gifyu.com/json";</script>'

        def raise_for_status(self) -> None:
            return None

    class Reply:
        text = ""

        def raise_for_status(self) -> None:
            return None

        def json(self) -> dict:
            return {"image": {"url": "https://s15.gifyu.com/images/abc.png"}}

    class Session:
        def __init__(self) -> None:
            self.headers = {}
            self.proxies = {}
            self.posted = None

        def get(self, url: str, timeout: int = 30) -> GifyuUploadTest.Page:
            return GifyuUploadTest.Page()

        def post(self, url: str, **kwargs) -> GifyuUploadTest.Reply:
            self.posted = (url, kwargs)
            return GifyuUploadTest.Reply()

    def test_uses_page_token_and_returns_direct_url(self) -> None:
        session = self.Session()
        with patch("bsend_media._gifyu_session", return_value=session):
            url = bsend_media.upload_gifyu_bytes(
                b"\x89PNG\r\n\x1a\nrest", "shot.jpg"
            )
        self.assertEqual(url, "https://s15.gifyu.com/images/abc.png")
        api, kwargs = session.posted
        self.assertEqual(api, "https://gifyu.com/json")
        self.assertEqual(kwargs["data"]["auth_token"], "token-123")
        self.assertEqual(kwargs["data"]["action"], "upload")
        self.assertEqual(kwargs["data"]["nsfw"], "0")
        name, _, mime = kwargs["files"]["source"]
        self.assertEqual((name, mime), ("shot.png", "image/png"))

    def test_missing_token_fails_before_post(self) -> None:
        class EmptyPage:
            text = "<html>blocked</html>"

            def raise_for_status(self) -> None:
                return None

        session = self.Session()
        session.get = lambda url, timeout=30: EmptyPage()
        with patch("bsend_media._gifyu_session", return_value=session), \
                self.assertRaises(RuntimeError):
            bsend_media.upload_gifyu_bytes(
                b"\x89PNG\r\n\x1a\nrest", "shot.png"
            )
        self.assertIsNone(session.posted)


class PixhostUploadTest(unittest.TestCase):
    def test_upload_uses_real_mime_and_node(self) -> None:
        response = FakeResponse(
            {
                "show_url": "https://pixhost.to/show/9/abc.jpg",
                "th_url": "https://t5.pixhost.to/thumbs/9/abc.jpg",
            }
        )
        with patch("bsend_media.requests.post", return_value=response) as post:
            url = bsend_media.upload_pixhost_bytes(
                b"\x89PNG\r\n\x1a\nrest", "shot.jpg"
            )
        self.assertEqual(url, "https://img5.pixhost.to/images/9/abc.png")
        _, kwargs = post.call_args
        name, _, mime = kwargs["files"]["img"]
        self.assertEqual(name, "shot.png")
        self.assertEqual(mime, "image/png")

    def test_retries_after_network_error(self) -> None:
        response = FakeResponse(
            {
                "show_url": "https://pixhost.to/show/9/abc.jpg",
                "th_url": "https://t1.pixhost.to/thumbs/9/abc.jpg",
            }
        )
        with (
            patch(
                "bsend_media.requests.post",
                side_effect=[RuntimeError("timeout"), response],
            ) as post,
            patch("bsend_media.time.sleep"),
        ):
            url = bsend_media.upload_pixhost_bytes(
                b"\xff\xd8\xffrest", "shot.png", attempts=2, sleep_secs=0
            )
        self.assertEqual(post.call_count, 2)
        self.assertEqual(url, "https://img1.pixhost.to/images/9/abc.jpg")


class EpisodeTest(unittest.TestCase):
    def test_episode_patterns(self) -> None:
        self.assertEqual(bsend_media.episode_of("Show.S01E02.mkv"), (1, 2))
        self.assertEqual(bsend_media.episode_of("Show 2x03.mkv"), (2, 3))
        self.assertIsNone(bsend_media.episode_of("Movie.2024.mkv"))

    def test_first_episode_wins_and_extras_are_skipped(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            names = [
                ("Show.S02E01.mkv", 50),
                ("Show.S01E02.mkv", 20),
                ("Show.S01E01.mkv", 10),
                ("Show.sample.mkv", 99),
                ("Show.S01E01.sample.mkv", 200),
                ("Show.S01E03.mkv", 30),
            ]
            paths = []
            for name, size in names:
                path = root / name
                path.write_bytes(b"x" * size)
                paths.append(path)
            picked = bsend_media.select_main_videos(paths, 3)
            self.assertEqual(
                [p.name for p in picked],
                ["Show.S01E01.mkv", "Show.S01E02.mkv", "Show.S01E03.mkv"],
            )

    def test_without_episode_picks_largest(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            small = root / "a.mkv"
            large = root / "b.mkv"
            small.write_bytes(b"1")
            large.write_bytes(b"2" * 10)
            self.assertEqual(
                bsend_media.select_main_videos([small, large], 1), [large]
            )


class FrameTest(unittest.TestCase):
    def test_frame_stats_black_vs_checker(self) -> None:
        black = bsend_media.frame_stats(bytes(4 * 3), 2, 2)
        self.assertLess(black["mean"], 1)
        self.assertLess(black["contrast"], 1)

        checker = bytes(
            [
                0, 0, 0,
                255, 255, 255,
                255, 255, 255,
                0, 0, 0,
            ]
        )
        stats = bsend_media.frame_stats(checker, 2, 2)
        self.assertGreater(stats["contrast"], 100)
        self.assertGreater(stats["sharpness"], 100)

    def test_score_prefers_mid_tone_detail(self) -> None:
        black = bsend_media.frame_stats(bytes(4 * 3), 2, 2)
        checker = bsend_media.frame_stats(
            bytes([0, 0, 0, 255, 255, 255, 255, 255, 255, 0, 0, 0]), 2, 2
        )
        self.assertGreater(
            bsend_media.score_frame(checker), bsend_media.score_frame(black)
        )

    def test_candidate_fractions_avoid_head_and_tail(self) -> None:
        fractions = bsend_media.candidate_fractions(3, 9)
        self.assertEqual(len(fractions), 9)
        self.assertGreater(fractions[0], 0.05)
        self.assertLess(fractions[-1], 0.95)

    def test_pick_spread_keeps_gap(self) -> None:
        candidates = [
            bsend_media.FrameCandidate(0, 1.0),
            bsend_media.FrameCandidate(5, 0.9),
            bsend_media.FrameCandidate(20, 0.8),
            bsend_media.FrameCandidate(40, 0.7),
        ]
        picked = bsend_media.pick_spread_candidates(candidates, 2, 10)
        self.assertEqual(len(picked), 2)
        self.assertGreaterEqual(abs(picked[0].at - picked[1].at), 10)
        self.assertEqual([p.at for p in picked], sorted(p.at for p in picked))


class SubtitleTest(unittest.TestCase):
    def test_picks_chinese_text_subtitle(self) -> None:
        streams = [
            {"codec_type": "subtitle", "codec_name": "subrip", "tags": {"language": "eng"}},
            {"codec_type": "subtitle", "codec_name": "ass", "tags": {"language": "chi"}},
        ]
        chosen = bsend_media.choose_chinese_subtitle(streams)
        self.assertIsNotNone(chosen)
        self.assertEqual(chosen[0], 1)

    def test_skips_pgs_and_uses_title_fallback(self) -> None:
        streams = [
            {"codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle", "tags": {"language": "chi"}},
            {"codec_type": "subtitle", "codec_name": "subrip", "tags": {"title": "简体中文"}},
        ]
        chosen = bsend_media.choose_chinese_subtitle(streams)
        self.assertIsNotNone(chosen)
        self.assertEqual(chosen[0], 1)

    def test_no_chinese_returns_none(self) -> None:
        streams = [
            {"codec_type": "subtitle", "codec_name": "subrip", "tags": {"language": "eng"}}
        ]
        self.assertIsNone(bsend_media.choose_chinese_subtitle(streams))

    def test_subtitle_filter_escapes_windows_path(self) -> None:
        text = bsend_media.subtitle_filter(Path("C:/Movies/a b.mkv"), 1)
        self.assertIn("C\\:/Movies/a b.mkv", text)
        self.assertIn("si=1", text)


class HdrTest(unittest.TestCase):
    def test_transfer_and_dovi(self) -> None:
        self.assertTrue(
            bsend_media.is_hdr_stream({"color_transfer": "smpte2084"})
        )
        self.assertTrue(
            bsend_media.is_hdr_stream({"color_transfer": "arib-std-b67"})
        )
        self.assertTrue(
            bsend_media.is_hdr_stream(
                {"side_data_list": [{"side_data_type": "DOVI configuration record"}]}
            )
        )
        self.assertTrue(bsend_media.is_hdr_stream({"codec_tag_string": "dvh1"}))
        self.assertFalse(bsend_media.is_hdr_stream({"color_transfer": "bt709"}))


class SheetTest(unittest.TestCase):
    def test_sheet_contains_images_and_plan(self) -> None:
        html = bsend_media.render_sheet(
            "m:<test>",
            [Path("C:/tmp/a.png")],
            [{"video": "C:/tmp/v.mkv", "at": 12.5, "score": 0.5, "chain": "plain"}],
        )
        self.assertIn("素材预览", html)
        self.assertIn("a.png", html)
        self.assertIn("plain", html)
        self.assertIn("m:&lt;test&gt;", html)


class VideoNameTest(unittest.TestCase):
    def test_accepts_bluray_stream_files(self) -> None:
        self.assertTrue(bsend_media.is_video_file_name("BDMV/STREAM/00007.m2ts"))
        self.assertTrue(bsend_media.is_video_file_name("movie.MKV"))
        self.assertFalse(bsend_media.is_video_file_name("BDMV/PLAYLIST/00000.mpls"))
        self.assertFalse(bsend_media.is_video_file_name("poster.jpg"))


class UploadCacheTest(unittest.TestCase):
    def test_key_separates_uploaders_and_roundtrips(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            first = root / "a.jpg"
            second = root / "b.jpg"
            first.write_bytes(b"same")
            second.write_bytes(b"other")
            self.assertEqual(
                bsend_media.upload_cache_key("pixhost", bsend_media.file_sha256(first)),
                bsend_media.upload_cache_key("pixhost", bsend_media.file_sha256(first)),
            )
            self.assertNotEqual(
                bsend_media.file_sha256(first), bsend_media.file_sha256(second)
            )
            cache_path = root / "screenshot-uploads.json"
            cache = {"pixhost:abc": "https://img3.pixhost.to/images/1/a.jpg"}
            bsend_media.save_upload_cache(cache_path, cache)
            self.assertEqual(bsend_media.load_upload_cache(cache_path), cache)
            self.assertEqual(bsend_media.load_upload_cache(root / "missing.json"), {})

    def test_cache_tracks_upload_time_and_prunes_expired(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            cache_path = root / "screenshot-uploads.json"
            now = 1_800_000_000.0
            old = bsend_media.UploadCacheEntry(
                "https://img3.pixhost.to/images/1/old.jpg",
                now - 31 * 86400,
            )
            new = bsend_media.UploadCacheEntry(
                "https://img3.pixhost.to/images/1/new.jpg",
                now - 2 * 86400,
            )
            bsend_media.save_upload_cache(cache_path, {"old": old, "new": new}, now=now)
            raw = json.loads(cache_path.read_text(encoding="utf-8"))
            self.assertEqual(raw["version"], bsend_media.UPLOAD_CACHE_VERSION)
            self.assertEqual(
                bsend_media.load_upload_cache_entries(cache_path, now=now),
                {"old": old, "new": new},
            )
            kept, removed = bsend_media.prune_upload_cache(
                {"old": old, "new": new}, 30, now=now
            )
            self.assertEqual(kept, {"new": new})
            self.assertEqual(removed, 1)

    def test_legacy_cache_uses_file_mtime_instead_of_renewing(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            legacy = root / "legacy.json"
            legacy.write_text(
                json.dumps({"pixhost:abc": "https://img3.pixhost.to/a.jpg"}),
                encoding="utf-8",
            )
            now = 1_800_000_000.0
            old = now - 31 * 86400
            os.utime(legacy, (old, old))
            entries = bsend_media.load_upload_cache_entries(legacy, now=now)
            self.assertEqual(entries["pixhost:abc"].uploaded_at, old)
            kept, removed = bsend_media.prune_upload_cache(entries, 30, now=now)
            self.assertEqual(kept, {})
            self.assertEqual(removed, 1)

    def test_cache_lock_serializes_two_writers(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cache_path = Path(tmp) / "screenshot-uploads.json"
            started = threading.Event()
            release = threading.Event()
            order: list[str] = []

            def holder() -> None:
                with bsend_media.upload_cache_lock(
                    cache_path, wait_secs=2, stale_secs=60
                ):
                    order.append("holder-in")
                    started.set()
                    release.wait(2)
                    order.append("holder-out")

            thread = threading.Thread(target=holder)
            thread.start()
            self.assertTrue(started.wait(2))
            timer = threading.Timer(0.2, release.set)
            timer.start()
            with bsend_media.upload_cache_lock(
                cache_path, wait_secs=2, stale_secs=60
            ):
                order.append("main-in")
            thread.join(2)
            timer.cancel()
            self.assertEqual(order, ["holder-in", "holder-out", "main-in"])

    def test_corrupt_or_foreign_entries_are_not_trusted(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            bad = root / "bad.json"
            bad.write_text("{not json", encoding="utf-8")
            with self.assertRaises(ValueError):
                bsend_media.load_upload_cache(bad)
            mixed = root / "mixed.json"
            mixed.write_text(
                json.dumps({"ok": "https://img3.pixhost.to/a.jpg", "bad": "file:///x"}),
                encoding="utf-8",
            )
            self.assertEqual(
                bsend_media.load_upload_cache(mixed),
                {"ok": "https://img3.pixhost.to/a.jpg"},
            )


class RetryTest(unittest.TestCase):
    @patch("bsend_media.time.sleep")
    @patch("bsend_media.requests.request")
    def test_retries_server_errors_then_returns_success(self, request, sleep) -> None:
        request.side_effect = [
            SimpleNamespace(status_code=503),
            SimpleNamespace(status_code=500),
            SimpleNamespace(status_code=200),
        ]
        response = bsend_media.request_with_retry("POST", "https://example.test", attempts=3)
        self.assertEqual(response.status_code, 200)
        self.assertEqual(request.call_count, 3)
        self.assertEqual(sleep.call_count, 2)

    @patch("bsend_media.time.sleep")
    @patch("bsend_media.requests.request")
    def test_does_not_retry_forbidden_or_not_found(self, request, sleep) -> None:
        for status in (403, 404):
            with self.subTest(status=status):
                request.reset_mock()
                request.return_value = SimpleNamespace(status_code=status)
                response = bsend_media.request_with_retry(
                    "GET", "https://example.test", attempts=3
                )
                self.assertEqual(response.status_code, status)
                self.assertEqual(request.call_count, 1)
        sleep.assert_not_called()


class AtomicJsonTest(unittest.TestCase):
    def test_replaces_existing_file_and_cleans_temp(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "screenshot-overrides.json"
            path.write_text('{"old": 1}', encoding="utf-8")
            bsend_media.write_json_atomic(path, {"new": 2})
            self.assertEqual(json.loads(path.read_text(encoding="utf-8")), {"new": 2})
            self.assertEqual(list(path.parent.glob(".screenshot-overrides.json.*.tmp")), [])

    def test_keeps_old_file_when_replace_fails(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "screenshot-overrides.json"
            path.write_text('{"old": 1}', encoding="utf-8")
            with (
                patch("bsend_media.os.replace", side_effect=OSError("disk full")),
                self.assertRaises(OSError),
            ):
                bsend_media.write_json_atomic(path, {"new": 2})
            self.assertEqual(json.loads(path.read_text(encoding="utf-8")), {"old": 1})
            self.assertEqual(list(path.parent.glob(".screenshot-overrides.json.*.tmp")), [])


if __name__ == "__main__":
    unittest.main()
