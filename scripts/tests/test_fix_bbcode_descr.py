#!/usr/bin/env python3
"""fix-bbcode-descr.py：URL 清理、样式颜色、HTML 转 BBCode 和表单解析。"""

from __future__ import annotations

import importlib.util
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "fix-bbcode-descr.py"
SPEC = importlib.util.spec_from_file_location("fix_bbcode_descr", SCRIPT)
assert SPEC and SPEC.loader
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


class FixBbcodeDescrTest(unittest.TestCase):
    def test_clean_url_strips_encoded_quotes_and_brackets(self) -> None:
        self.assertEqual(mod.clean_url(' "https://img/a.jpg%22" '), "https://img/a.jpg")
        self.assertEqual(mod.clean_url("%2522https://img/a.jpg%2522"), "https://img/a.jpg")
        self.assertEqual(mod.clean_url("https://img/a].jpg"), "https://img/a%5D.jpg")

    def test_css_color_reads_color_before_semicolon_or_bang(self) -> None:
        self.assertEqual(mod.css_color("font-weight:bold; COLOR: #ff0000 !important"), "#ff0000")
        self.assertEqual(mod.css_color("color:red;"), "red")
        self.assertEqual(mod.css_color('color: "blue"'), "blue")
        self.assertIsNone(mod.css_color("font-size:12px"))
        self.assertIsNone(mod.css_color("color: ;"))

    def test_html_to_bbcode_converts_common_tags_and_skips_legend(self) -> None:
        raw = (
            "<fieldset><legend>Legend</legend>"
            "<p><b>粗</b><i>斜</i><u>下</u> <a href='https://x/a[b]'>链</a></p>"
            "<div><font color='red' size='3'>红字</font></div>"
            "<p><img src='https://img/a.jpg%22'></p>"
            "<ul><li>第一</li><li>第二</li></ul>"
            "</fieldset>"
        )
        out = mod.html_to_bbcode(raw)
        self.assertNotIn("Legend", out)
        self.assertIn("[quote]", out)
        self.assertIn("[b]粗[/b][i]斜[/i][u]下[/u]", out)
        self.assertIn("[url=https://x/a[b%5D]链[/url]", out)
        self.assertIn("[color=red][size=3]红字[/size][/color]", out)
        self.assertIn("[img]https://img/a.jpg[/img]", out)
        self.assertIn("• 第一", out)
        self.assertIn("• 第二", out)
        self.assertTrue(out.rstrip().endswith("[/quote]"))

    def test_looks_like_html_detects_tags_and_rejects_bbcode(self) -> None:
        self.assertTrue(mod.looks_like_html("<div>x</div>"))
        self.assertTrue(mod.looks_like_html("<IMG src=x>"))
        self.assertFalse(mod.looks_like_html("[img]https://x/a.jpg[/img]普通文字"))

    def test_find_descr_prefers_field_order(self) -> None:
        self.assertEqual(
            mod.find_descr({"description": "d", "release_desc": "r"}), "release_desc"
        )
        self.assertEqual(mod.find_descr({"content": "c"}), "content")
        self.assertIsNone(mod.find_descr({"title": "t"}))

    def test_form_parser_collects_takeedit_fields_checked_tags_and_select(self) -> None:
        html = """
        <form action="takeedit.php?id=1">
          <input type="hidden" name="id" value="1">
          <input type="submit" name="submit" value="保存">
          <input type="checkbox" name="tags[4][]" value="tagA" checked>
          <input type="checkbox" name="tags[4][]" value="tagB">
          <input type="radio" name="keep" value="yes" checked>
          <select name="type"><option value="1">一</option><option value="2" selected>二</option></select>
          <textarea name="descr">简介 &amp; 内容</textarea>
        </form>
        """
        form = mod.FormParser()
        form.feed(html)
        self.assertTrue(form.found)
        self.assertEqual(form.data["id"], "1")
        self.assertEqual(form.data["keep"], "yes")
        self.assertEqual(form.data["type"], "2")
        self.assertEqual(form.data["descr"], "简介 & 内容")
        self.assertEqual(form.tags, ["tagA"])
        self.assertNotIn("submit", form.data)


if __name__ == "__main__":
    unittest.main()