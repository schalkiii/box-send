#!/usr/bin/env python3
"""swap-descr-images.py：BBCode/HTML 图片识别、顺序替换和张数校验。"""

from __future__ import annotations

import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "swap-descr-images.py"
SPEC = importlib.util.spec_from_file_location("swap_descr_images", SCRIPT)
assert SPEC and SPEC.loader
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


class SwapDescrImagesTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        self.descr = self.root / "descr.txt"
        self.out = self.root / "out.txt"

    def run_script(self, text: str, urls: str):
        self.descr.write_text(text, encoding="utf-8")
        return subprocess.run(
            [
                sys.executable,
                str(SCRIPT),
                "--descr-file",
                str(self.descr),
                "--urls",
                urls,
                "--out",
                str(self.out),
            ],
            text=True,
            capture_output=True,
            check=False,
        )

    def test_bbcode_replaces_in_order_and_keeps_layout(self) -> None:
        src = "海报前[img]https://old/p.jpg[/img]\n\n说明\n[IMG]https://old/1.jpg[/IMG]\n尾巴"
        proc = self.run_script(src, "https://new/p.jpg, https://new/1.jpg")
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertEqual(
            self.out.read_text(encoding="utf-8"),
            "海报前[img]https://new/p.jpg[/img]\n\n说明\n[IMG]https://new/1.jpg[/IMG]\n尾巴",
        )
        self.assertIn("替换 2 处；非 imgbox 残留 2 处", proc.stdout)

    def test_html_preferred_and_only_link_changes(self) -> None:
        src = '<p><img src="https://old/p.jpg" alt="a"></p>[img]https://old/ignored.jpg[/img]'
        proc = self.run_script(src, "https://new/p.jpg")
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertEqual(
            self.out.read_text(encoding="utf-8"),
            '<p><img src="https://new/p.jpg" alt="a"></p>[img]https://old/ignored.jpg[/img]',
        )
        self.assertIn("简介格式 HTML，图 1 张", proc.stdout)

    def test_count_mismatch_returns_2_and_does_not_write(self) -> None:
        proc = self.run_script("[img]https://old/a.jpg[/img]", "https://new/a.jpg,https://new/b.jpg")
        self.assertEqual(proc.returncode, 2)
        self.assertIn("张数对不上", proc.stdout)
        self.assertFalse(self.out.exists())

    def test_empty_imgbox_urls_are_ignored(self) -> None:
        proc = self.run_script("[img]https://old/a.jpg[/img]", ",https://new/a.jpg,")
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertIn("[img]https://new/a.jpg[/img]", self.out.read_text(encoding="utf-8"))

    def test_targets_without_images_defaults_to_empty_bbcode(self) -> None:
        kind, hits = mod.targets("no images here")
        self.assertEqual(kind, "BBCode")
        self.assertEqual(hits, [])


if __name__ == "__main__":
    unittest.main()