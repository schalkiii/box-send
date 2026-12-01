#!/usr/bin/env python3
"""bdinfo.py 的行为测试：报告分块、最长播放列表、路径解析和命令构造。"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

import bdinfo


def sample_report() -> str:
    return """DISC INFO:
Disc Title: TEST DISC
Disc Size: 25,000,000,000 bytes

PLAYLIST: 00001.MPLS
Name: Short
Length: 0:10:00.000
Size: 100,000,000 bytes

PLAYLIST: 00800.MPLS
Name: Main Movie
Length: 1:30:00.000
Size: 20,000,000,000 bytes
"""


class ReportTest(unittest.TestCase):
    def test_parse_blocks(self) -> None:
        prefix, blocks = bdinfo.playlist_blocks(sample_report())
        self.assertIn("DISC INFO:", "\n".join(prefix))
        self.assertEqual([b["playlist"] for b in blocks], ["00001.MPLS", "00800.MPLS"])
        self.assertAlmostEqual(blocks[0]["length"], 600.0)
        self.assertEqual(blocks[1]["size"], 20_000_000_000)

    def test_longest_block_keeps_prefix(self) -> None:
        selected = bdinfo.select_longest_playlist_block(sample_report())
        self.assertIn("Disc Title: TEST DISC", selected)
        self.assertIn("PLAYLIST: 00800.MPLS", selected)
        self.assertNotIn("PLAYLIST: 00001.MPLS", selected)
        self.assertIn("Length: 1:30:00.000", selected)

    def test_equal_length_prefers_larger(self) -> None:
        report = """DISC INFO:
Disc Title: T

PLAYLIST: 00001.MPLS
Length: 1:00:00.000
Size: 10 bytes

PLAYLIST: 00002.MPLS
Length: 1:00:00.000
Size: 20 bytes
"""
        selected = bdinfo.select_longest_playlist_block(report)
        self.assertIn("PLAYLIST: 00002.MPLS", selected)
        self.assertNotIn("PLAYLIST: 00001.MPLS", selected)

    def test_no_playlist_returns_original(self) -> None:
        report = "DISC INFO:\nDisc Title: X\n"
        self.assertEqual(bdinfo.select_longest_playlist_block(report), report)

    def test_parse_length_and_size(self) -> None:
        self.assertEqual(bdinfo.parse_length("Length: 1:02:03.500"), 3723.5)
        self.assertEqual(bdinfo.parse_length("Length: bad"), 0.0)
        self.assertEqual(bdinfo.parse_size("Size: 1,234,567 bytes"), 1_234_567)
        self.assertEqual(bdinfo.parse_size("Size: bad"), 0)


class SourceTest(unittest.TestCase):
    def test_accepts_disc_root_and_bdmv_folder(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "disc"
            (root / "BDMV" / "PLAYLIST").mkdir(parents=True)
            self.assertEqual(bdinfo.resolve_source(str(root)), root)
            self.assertEqual(bdinfo.resolve_source(str(root / "BDMV")), root)

    def test_accepts_iso(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            iso = Path(tmp) / "movie.iso"
            iso.write_bytes(b"x")
            self.assertEqual(bdinfo.resolve_source(str(iso)), iso)

    def test_rejects_other_file_and_empty_dir(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            text = Path(tmp) / "a.txt"
            text.write_text("x", encoding="utf-8")
            with self.assertRaises(SystemExit):
                bdinfo.resolve_source(str(text))
            with self.assertRaises(SystemExit):
                bdinfo.resolve_source(str(Path(tmp) / "empty"))


class CommandTest(unittest.TestCase):
    def test_command_uses_whole_disc_by_default(self) -> None:
        source = Path("D:/disc")
        workdir = Path("C:/tmp")
        command = bdinfo.build_command(
            Path("C:/Tools/BDInfo.exe"), source, workdir, ""
        )
        self.assertEqual(command[1], "-w")
        self.assertEqual(command[-2:], [str(source), str(workdir)])

    def test_command_uses_playlist_when_given(self) -> None:
        command = bdinfo.build_command(
            Path("C:/Tools/BDInfo.exe"),
            Path("D:/disc"),
            Path("C:/tmp"),
            "00800.MPLS",
        )
        self.assertEqual(command[1:3], ["-m", "00800.MPLS"])

    def test_explicit_binary_must_exist(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "BDInfo.exe"
            exe.write_bytes(b"x")
            self.assertEqual(bdinfo.find_bdinfo(str(exe)), exe)
            with self.assertRaises(SystemExit):
                bdinfo.find_bdinfo(str(Path(tmp) / "missing.exe"))


class RunTest(unittest.TestCase):
    def test_run_finds_report_and_reads_it(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workdir = Path(tmp)

            def fake_run(*args, **kwargs):
                (workdir / "BDINFO.TEST.txt").write_text(
                    sample_report(), encoding="utf-8"
                )
                return type(
                    "Result", (), {"returncode": 0, "stdout": "", "stderr": ""}
                )()

            with patch("bdinfo.subprocess.run", side_effect=fake_run):
                report, path = bdinfo.run_bdinfo(
                    Path("BDInfo.exe"), Path("D:/disc"), workdir, timeout=1
                )
            self.assertIn("PLAYLIST: 00800.MPLS", report)
            self.assertEqual(path.name, "BDINFO.TEST.txt")


if __name__ == "__main__":
    unittest.main()
