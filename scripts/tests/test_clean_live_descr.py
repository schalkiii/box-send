#!/usr/bin/env python3
"""clean-live-descr.py：简介清理纯函数、cookie 过滤和站点 URL 解析。"""

from __future__ import annotations

import importlib.util
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / "clean-live-descr.py"
SPEC = importlib.util.spec_from_file_location("clean_live_descr", SCRIPT)
assert SPEC and SPEC.loader
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


class CleanLiveDescrTest(unittest.TestCase):
    def test_strip_source_quotes_removes_only_source_site_quotes(self) -> None:
        text = (
            "[quote]转自 1PTBA 的说明[/quote]\n"
            "[quote]本站自己的感谢说明[/quote]\n"
            "[QUOTE]图片来自 imgbox.com[/QUOTE]\n"
            "正文"
        )
        out, count = mod.strip_source_quotes(text)
        self.assertEqual(count, 2)
        self.assertEqual(out, "\n\n[quote]本站自己的感谢说明[/quote]\n\n\n正文")

    def test_unwrap_image_urls_only_when_link_matches_image(self) -> None:
        text = (
            "[url=https://img/a.jpg][img]https://img/a.jpg[/img][/url]\n"
            "[url=https://page/x][img]https://img/b.jpg[/img][/url]\n"
            "[url=https://img/c.jpg]文字[/url]"
        )
        out, count = mod.unwrap_image_urls(text)
        self.assertEqual(count, 1)
        self.assertEqual(
            out,
            "[img]https://img/a.jpg[/img]\n"
            "[url=https://page/x][img]https://img/b.jpg[/img][/url]\n"
            "[url=https://img/c.jpg]文字[/url]",
        )

    def test_strip_tech_block_keeps_screenshots_and_plain_text(self) -> None:
        text = (
            "开头\n"
            "※※※参数信息※※※\n编码参数\n"
            "※※※截图信息※※※\n[img]https://img/screen.jpg[/img]\n"
            "[mediainfo]General[/mediainfo]\n"
            "[hide]MediaInfo\nVideo[/hide]\n"
            "结尾"
        )
        out, count = mod.strip_tech_block(text)
        self.assertEqual(count, 3)
        self.assertIn("※※※截图信息※※※", out)
        self.assertIn("[img]https://img/screen.jpg[/img]", out)
        self.assertNotIn("编码参数", out)
        self.assertNotIn("[mediainfo]", out)
        self.assertNotIn("Video", out)
        self.assertIn("结尾", out)

    def test_cookies_for_matches_subdomain_and_skips_empty(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "cookies.json").write_text(
                json.dumps(
                    {
                        "example.org": [
                            {"name": "uid", "value": "1"},
                            {"name": "empty", "value": ""},
                            {"value": "nameless"},
                        ],
                        ".other.org": [{"name": "uid", "value": "2"}],
                    }
                ),
                encoding="utf-8",
            )
            with patch.object(mod, "BASE", root):
                self.assertEqual(mod.cookies_for("pt.example.org"), {"uid": "1"})
                self.assertEqual(mod.cookies_for("other.org"), {"uid": "2"})
                self.assertEqual(mod.cookies_for("unknown.org"), {})

    def test_site_url_reads_trimmed_url_and_raises_for_unknown(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "boxsend.json").write_text(
                json.dumps(
                    {
                        "sourceSites": [
                            {"id": "cspt", "url": "https://cspt.example/"},
                            {"id": "other", "url": "https://other.example/base/"},
                        ]
                    }
                ),
                encoding="utf-8",
            )
            with patch.object(mod, "BASE", root):
                self.assertEqual(mod.site_url("cspt"), "https://cspt.example")
                self.assertEqual(mod.site_url("other"), "https://other.example/base")
                with self.assertRaises(SystemExit):
                    mod.site_url("missing")


if __name__ == "__main__":
    unittest.main()