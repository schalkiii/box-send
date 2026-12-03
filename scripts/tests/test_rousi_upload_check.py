from __future__ import annotations

import hashlib
import importlib.util
import struct
import tempfile
import unittest
import zlib
from pathlib import Path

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


if __name__ == "__main__":
    unittest.main()
