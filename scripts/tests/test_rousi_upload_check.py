from __future__ import annotations

import hashlib
import importlib.util
import json
import struct
import tempfile
import unittest
import zlib
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

MODULE_PATH = Path(__file__).resolve().parents[1] / "rousi-upload-check.py"
SPEC = importlib.util.spec_from_file_location("rousi_upload_check", MODULE_PATH)
assert SPEC and SPEC.loader
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


def bencode(value):
    if isinstance(value, int):
        return b"i" + str(value).encode() + b"e"
    if isinstance(value, bytes):
        return str(len(value)).encode() + b":" + value
    if isinstance(value, str):
        return bencode(value.encode())
    if isinstance(value, list):
        return b"l" + b"".join(bencode(item) for item in value) + b"e"
    if isinstance(value, dict):
        return b"d" + b"".join(bencode(k) + bencode(v) for k, v in sorted(value.items())) + b"e"
    raise TypeError(type(value))


def make_torrent(overrides=None):
    info = {
        b"name": b"demo.mkv",
        b"length": 1024,
        b"piece length": 262144,
        b"pieces": b"x" * 20,
        b"private": 1,
    }
    if overrides:
        info.update(overrides)
    return bencode({b"announce": b"https://tracker.example/announce", b"info": info})


def png_bytes() -> bytes:
    def chunk(tag, body):
        return struct.pack(">I", len(body)) + tag + body + struct.pack(">I", zlib.crc32(tag + body) & 0xFFFFFFFF)

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(b"\x00\x00\x00\x00"))
        + chunk(b"IEND", b"")
    )


class TorrentInspectTests(unittest.TestCase):
    def test_private_v1_is_accepted(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "demo.torrent"
            path.write_bytes(make_torrent())
            result = MODULE.inspect_torrent(path)
        self.assertTrue(result["private"])
        self.assertTrue(result["pure_v1"])
        self.assertEqual(result["num_pieces"], 1)
        self.assertEqual(result["warnings"], [])

    def test_non_private_v2_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "demo.torrent"
            path.write_bytes(make_torrent({b"private": 0, b"meta version": 2}))
            result = MODULE.inspect_torrent(path)
        self.assertFalse(result["private"])
        self.assertFalse(result["pure_v1"])
        self.assertTrue(any("private" in item for item in result["warnings"]))
        self.assertTrue(any("纯 v1" in item for item in result["warnings"]))

    def test_info_hash_uses_raw_info_span(self):
        data = make_torrent()
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "demo.torrent"
            path.write_bytes(data)
            result = MODULE.inspect_torrent(path)
        top = MODULE.bdecode(data).value
        info_node = top[b"info"]
        expected = hashlib.sha1(data[info_node.start : info_node.end]).hexdigest()
        self.assertEqual(result["info_hash_v1"], expected)


class ScreenshotInspectTests(unittest.TestCase):
    def test_png_is_accepted(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "shot.png"
            path.write_bytes(png_bytes())
            result, warnings = MODULE.inspect_screenshots([path])
        self.assertEqual(warnings, [])
        self.assertEqual(result[0]["mime"], "image/png")

    def test_no_screenshot_warns(self):
        result, warnings = MODULE.inspect_screenshots([])
        self.assertEqual(result, [])
        self.assertTrue(warnings)

    def test_unsupported_suffix_warns(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "shot.txt"
            path.write_text("not an image", encoding="utf-8")
            _, warnings = MODULE.inspect_screenshots([path])
        self.assertTrue(any("格式不支持" in item for item in warnings))


class TextFieldTests(unittest.TestCase):
    def test_empty_value_warns(self):
        self.assertTrue(MODULE.check_text_field("subtitle", "  ", 4 * 1024 * 1024))

    def test_too_large_warns(self):
        warnings = MODULE.check_text_field("description", "x" * (4 * 1024 * 1024 + 1), 4 * 1024 * 1024)
        self.assertTrue(any("超过肉丝上限" in item for item in warnings))

    def test_normal_value_passes(self):
        self.assertEqual(MODULE.check_text_field("title", "演示", 4 * 1024 * 1024), [])


class FakeResponse:
    def __init__(self, payload):
        self.payload = payload

    def raise_for_status(self):
        return None

    def json(self):
        return self.payload


class FakeSession:
    """只实现 requests.Session 在本脚本里会用到的方法，并记录请求地址。"""

    def __init__(self, responses):
        self.headers = {}
        self.cookies = {}
        self.responses = responses
        self.gets = []

    def get(self, url, timeout=None):
        self.gets.append(url)
        payload = self.responses[url]
        if isinstance(payload, Exception):
            raise payload
        return FakeResponse(payload)


def plan_args(**overrides):
    values = {
        "category": "movies",
        "torrent": "",
        "screenshot": [],
        "title": "演练标题",
        "subtitle": "演练副标题",
        "description_file": "",
        "media_info_file": "",
        "facet": [],
    }
    values.update(overrides)
    return SimpleNamespace(**values)


class BuildPlanTests(unittest.TestCase):
    def run_plan(self, responses, args=None):
        base = MODULE.BASE_URL
        full = {
            f"{base}/api/v1/session": {
                "csrf_token": "top-secret-csrf",
                "user": {"username": "drill", "email_verified": True},
            },
            f"{base}/api/v1/me/capabilities": {
                "items": [{"action": "torrent.submit"}]
            },
            f"{base}/api/v1/categories": {
                "items": [{"id": "movies", "name": "电影"}]
            },
            f"{base}/api/v1/categories/movies/facets": {"items": []},
        }
        full.update(responses)
        session = FakeSession(full)
        with mock.patch.object(MODULE.requests, "Session", return_value=session), mock.patch.object(
            MODULE, "load_cookies", return_value={"session": "secret-cookie"}
        ):
            result = MODULE.build_plan(args or plan_args())
        return result, session

    def test_preview_never_prints_csrf_or_posts(self):
        (plan, warnings), session = self.run_plan(
            {
                f"{MODULE.BASE_URL}/api/v1/categories/movies/facets": {
                    "items": [{"id": "genre", "required": True}]
                }
            },
            plan_args(facet=["genre=action"]),
        )
        self.assertFalse(plan["post"])
        self.assertTrue(plan["session"]["csrf_present"])
        self.assertEqual(plan["session"]["user"], "drill")
        self.assertEqual(plan["fields"]["facet_selections"], '{"genre": ["action"]}')
        self.assertNotIn("top-secret-csrf", json.dumps(plan, ensure_ascii=False))
        self.assertTrue(all(url.startswith(MODULE.BASE_URL + "/api/v1/") for url in session.gets))
        self.assertNotIn(
            f"{MODULE.BASE_URL}/api/v1/categories/movies/facets",
            session.gets[:3],
        )
        self.assertIn("还没有选择 .torrent", " ".join(warnings))
        self.assertIn("至少需要 1 张截图", " ".join(warnings))

    def test_missing_capability_email_verification_and_required_facet_warn(self):
        base = MODULE.BASE_URL
        (plan, warnings), _ = self.run_plan(
            {
                f"{base}/api/v1/session": {
                    "csrf_token": "top-secret-csrf",
                    "user": {"username": "drill", "email_verified": False},
                },
                f"{base}/api/v1/me/capabilities": {"items": []},
                f"{base}/api/v1/categories": [{"id": "movies", "name": "电影"}],
                f"{base}/api/v1/categories/movies/facets": [
                    {"id": "source", "required": True}
                ],
            }
        )
        text = " ".join(warnings)
        self.assertIn("没有 torrent.submit 权限", text)
        self.assertIn("邮箱未验证", text)
        self.assertIn("必填分类字段还没选：source", text)
        self.assertFalse(plan["capabilities"]["torrent.submit"])
        self.assertEqual(plan["required_facets"], ["source"])

    def test_missing_csrf_and_unknown_category_fail_before_using_bad_data(self):
        with self.assertRaisesRegex(RuntimeError, "csrf_token"):
            self.run_plan(
                {
                    f"{MODULE.BASE_URL}/api/v1/session": {
                        "user": {"username": "drill"}
                    }
                }
            )
        with self.assertRaisesRegex(RuntimeError, "不在肉丝分类里"):
            self.run_plan(
                {},
                plan_args(category="unknown"),
            )


if __name__ == "__main__":
    unittest.main()
