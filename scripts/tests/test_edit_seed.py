#!/usr/bin/env python3
"""edit-seed.py 的北洋园收尾纯函数测试：副标题去重、MediaInfo 嵌到截图前。"""

from __future__ import annotations

import importlib.util
import json
import os
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
TJUPT_SHARED_FIXTURE = (
    REPO / "rust" / "crates" / "bsend" / "tests" / "fixtures" / "tjupt_finalize_cases.json"
)
SCRIPT = Path(__file__).resolve().parents[1] / "edit-seed.py"
# edit-seed.py 是 Windows 维护脚本，导入时就会读 LOCALAPPDATA；Linux CI 没有这个变量。
os.environ.setdefault("LOCALAPPDATA", str(Path.home()))
spec = importlib.util.spec_from_file_location("edit_seed", SCRIPT)
assert spec and spec.loader
edit_seed = importlib.util.module_from_spec(spec)
spec.loader.exec_module(edit_seed)


class SubtitleNamesTest(unittest.TestCase):
    def test_removes_main_names_and_keeps_aliases_and_tail(self):
        got = edit_seed.subtitle_without_main_names(
            "坠落 / 魔幻旅程 / The Fall | 4K | 类型: 剧情",
            ["坠落", "The Fall"],
        )
        self.assertEqual(got, "魔幻旅程 | 4K | 类型: 剧情")

    def test_removes_names_when_no_tail(self):
        got = edit_seed.subtitle_without_main_names(
            "坠落 / 魔幻旅程 / The Fall", ["坠落", "The Fall"]
        )
        self.assertEqual(got, "魔幻旅程")

    def test_keeps_tail_when_all_names_duplicate(self):
        got = edit_seed.subtitle_without_main_names(
            "坠落 / The Fall | 4K | 类型: 剧情", ["坠落", "The Fall"]
        )
        self.assertEqual(got, "4K | 类型: 剧情")

    def test_fullwidth_slash_is_separator(self):
        got = edit_seed.subtitle_without_main_names(
            "坠落／魔幻旅程／The Fall", ["坠落", "The Fall"]
        )
        self.assertEqual(got, "魔幻旅程")


class EnglishNameTest(unittest.TestCase):
    def test_prefers_english_name_from_translated_title_line(self):
        descr = "◎片　　名　坠入\n\n◎译　　名　The Fall / 坠落 / 魔幻旅程\n"
        self.assertEqual(edit_seed.english_name_from_descr(descr), "The Fall")

    def test_chinese_name_from_subtitle_head(self):
        self.assertEqual(
            edit_seed.chinese_name_from_subtitle("坠落 / 魔幻旅程 / The Fall | 4K"),
            "坠落",
        )

    def test_chinese_name_skips_series_prefix_and_release_bracket(self):
        self.assertEqual(
            edit_seed.chinese_name_from_subtitle(
                "国产剧--伪装者[无台标完整版 全41集1080P]"
            ),
            "伪装者",
        )

    def test_stops_before_year_and_tech(self):
        self.assertEqual(
            edit_seed.main_english_name("The.Fall.2006.2160p.WEB-DL.H265.AAC-HHWEB"),
            "The Fall",
        )

    def test_space_separated_title(self):
        self.assertEqual(
            edit_seed.main_english_name("The Fall 2006 1080p BluRay"), "The Fall"
        )

    def test_numeric_title_is_not_a_year(self):
        self.assertEqual(
            edit_seed.main_english_name("1917.2019.2160p.BluRay.x264-GRP"), "1917"
        )
        self.assertEqual(
            edit_seed.main_english_name("2012.1080p.BluRay.x264-GRP"), "2012"
        )

    def test_skips_chinese_prefix(self):
        self.assertEqual(
            edit_seed.main_english_name(
                "坠入.The.Fall.2006.2160p.WEB-DL.H265.AAC-HHWEB"
            ),
            "The Fall",
        )


class TitleParseTest(unittest.TestCase):
    def test_strips_country_and_chinese_name_prefix(self):
        page = '<td class="colhead">[美国][坠落][The Fall 2006 2160p WEB-DL H265 AAC-HHWEB]</td>'
        self.assertEqual(
            edit_seed.torrent_name_from_edit_page(page),
            "The Fall 2006 2160p WEB-DL H265 AAC-HHWEB",
        )


class CategoryFieldsTest(unittest.TestCase):
    def test_reads_dynamic_inputs_from_tr_fragment(self):
        html = (
            "<tr><td><input type='text' name='cname' value='坠落' /></td>"
            "<td><input type='text' name='ename' value='The Fall 2006 2160p' /></td></tr>"
            "<tr><td><input type='text' id='district' name='district' value='美国'></td></tr>"
        )

        class Resp:
            status_code = 200
            text = html

        class Session:
            def get(self, *args, **kwargs):
                return Resp()

        got = edit_seed.fetch_category_fields(
            Session(), "https://x", "1", "https://x/edit.php?id=1"
        )
        self.assertEqual(
            got,
            {"cname": "坠落", "ename": "The Fall 2006 2160p", "district": "美国"},
        )

    def test_reads_specificcat_for_tv_series(self):
        html = (
            "<tr><td><input type='text' name='cname' value='伪装者' /></td>"
            "<td><input type='text' name='ename' value='The Disguiser' /></td></tr>"
            "<tr><td><input type='text' id='specificcat' name='specificcat' value='大陆'></td></tr>"
        )

        class Resp:
            status_code = 200
            text = html

        class Session:
            def get(self, *args, **kwargs):
                return Resp()

        got = edit_seed.fetch_category_fields(
            Session(), "https://x", "656010", "https://x/edit.php?id=656010"
        )
        self.assertEqual(
            got,
            {
                "cname": "伪装者",
                "ename": "The Disguiser",
                "specificcat": "大陆",
            },
        )


class EncodedParamsStripTest(unittest.TestCase):
    def test_removes_tech_block_and_keeps_screenshot_heading_and_images(self):
        descr = (
            "搬运说明\n\n"
            "※※※※※※※　编码参数　※※※※※※※\n\n"
            "Quote:\n\n"
            "ViDEO BiTRATE...: x264 @ 6000 Kbps\n"
            "RESOLUTiON......: 1920 X 1080\n\n"
            "※※※※※※※　视频截图　※※※※※※※\n\n"
            "[img]https://img.example/1.jpg[/img]\n"
        )
        got = edit_seed.strip_encoded_params_section(descr)
        self.assertNotIn("编码参数", got)
        self.assertNotIn("ViDEO BiTRATE", got)
        self.assertIn("视频截图", got)
        self.assertIn("[img]https://img.example/1.jpg[/img]", got)

    def test_without_block_is_unchanged(self):
        descr = "只有剧情\n[img]https://img.example/1.jpg[/img]\n"
        self.assertEqual(edit_seed.strip_encoded_params_section(descr), descr)


class MediaInfoEmbedTest(unittest.TestCase):
    def test_matches_rust_shared_fixture(self):
        cases = json.loads(TJUPT_SHARED_FIXTURE.read_text(encoding="utf-8"))
        self.assertTrue(cases)
        for case in cases:
            with self.subTest(subtitle=case["subtitle"]):
                self.assertEqual(
                    edit_seed.subtitle_without_main_names(case["subtitle"], case["main_names"]),
                    case["want_subtitle"],
                )
                self.assertEqual(
                    edit_seed.embed_mediainfo(case["descr"], case["mediainfo"]),
                    case["want_descr"],
                )

    def test_replaces_old_blocks_and_puts_new_block_before_first_image(self):
        descr = (
            "[quote][b]MediaInfo[/b]\n[code]old[/code][/quote]\n"
            "[mediainfo]old tag[/mediainfo]\n"
            "剧情介绍\n[img]https://img3.pixhost.to/poster.jpg[/img]\n"
        )
        got = edit_seed.embed_mediainfo(descr, "General\nWidth : 3840 pixels")
        self.assertLess(got.find("[mediainfo]"), got.find("[img]"))
        self.assertNotIn("old tag", got)
        self.assertNotIn("old[/code]", got)
        self.assertIn("Width : 3840 pixels", got)
        self.assertEqual(got.count("[mediainfo]"), 1)

    def test_handles_html_image(self):
        got = edit_seed.embed_mediainfo(
            '剧情\n<img src="https://img3.pixhost.to/shot.jpg">',
            "General\nFormat : Matroska",
        )
        self.assertLess(got.find("[mediainfo]"), got.lower().find("<img"))

    def test_appends_when_there_is_no_image(self):
        got = edit_seed.embed_mediainfo("只有剧情", "General\nFormat : Matroska")
        self.assertTrue(got.rstrip().endswith("[/mediainfo]"))


if __name__ == "__main__":
    unittest.main()
