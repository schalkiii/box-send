#!/usr/bin/env python3
"""download-site-torrent.py：参数校验、cookie 过滤、链接解析和写盘行为。"""

from __future__ import annotations

import importlib.util
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / "download-site-torrent.py"
SPEC = importlib.util.spec_from_file_location("download_site_torrent", SCRIPT)
assert SPEC and SPEC.loader
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


class FakeResponse:
    def __init__(self, text: str = "", content: bytes = b"", status: int = 200) -> None:
        self.text = text
        self.content = content
        self.status = status

    def raise_for_status(self) -> None:
        if self.status >= 400:
            raise RuntimeError(f"HTTP {self.status}")


class FakeSession:
    def __init__(self, pages: list[FakeResponse]) -> None:
        self.pages = pages
        self.headers: dict[str, str] = {}
        self.calls: list[tuple[str, dict[str, str]]] = []

    def get(self, url: str, cookies=None, timeout=None):
        self.calls.append((url, dict(cookies or {})))
        return self.pages.pop(0)


class DownloadSiteTorrentTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        cookies_dir = self.root / "BoxSend"
        cookies_dir.mkdir()
        (cookies_dir / "cookies.json").write_text(
            json.dumps(
                {
                    "site.example": [
                        {"name": "uid", "value": "1"},
                        {"name": "pass", "value": "secret"},
                        {"value": "missing-name"},
                        "bad-row",
                    ],
                    "other.example": [{"name": "uid", "value": "9"}],
                }
            ),
            encoding="utf-8",
        )

    def run_main(self, argv: list[str], session: FakeSession | None = None):
        argv = [str(SCRIPT), *argv]
        with (
            patch.dict(os.environ, {"LOCALAPPDATA": str(self.root)}),
            patch.object(sys, "argv", argv),
            patch.object(mod.requests, "Session", return_value=session),
        ):
            return mod.main()

    def test_usage_returns_2_without_creating_session(self) -> None:
        with patch.object(mod.requests, "Session") as session_cls:
            self.assertEqual(self.run_main(["only-host"]), 2)
            self.assertEqual(self.run_main([]), 2)
            session_cls.assert_not_called()

    def test_cookies_for_reads_exact_host_and_skips_bad_rows(self) -> None:
        with patch.dict(os.environ, {"LOCALAPPDATA": str(self.root)}):
            self.assertEqual(
                mod.cookies_for("site.example"), {"uid": "1", "pass": "secret"}
            )
            self.assertEqual(mod.cookies_for("unknown.example"), {})

    def test_missing_download_link_returns_1_and_does_not_write(self) -> None:
        out = self.root / "out.torrent"
        session = FakeSession([FakeResponse("<html>no link</html>")])
        code = self.run_main(["site.example", "https://site.example/details.php?id=1", str(out)], session)
        self.assertEqual(code, 1)
        self.assertFalse(out.exists())
        self.assertEqual(len(session.calls), 1)

    def test_non_torrent_response_returns_1_and_does_not_write(self) -> None:
        out = self.root / "out.torrent"
        session = FakeSession(
            [
                FakeResponse('<a href="download.php?id=1&amp;passkey=x">dl</a>'),
                FakeResponse(content=b"<html>blocked</html>"),
            ]
        )
        code = self.run_main(["site.example", "https://site.example/details.php?id=1", str(out)], session)
        self.assertEqual(code, 1)
        self.assertFalse(out.exists())
        self.assertEqual(
            session.calls[1][0],
            "https://site.example/download.php?id=1&passkey=x",
        )

    def test_success_writes_bytes_and_sends_host_cookies(self) -> None:
        out = self.root / "out.torrent"
        payload = b"d8:announce4:http4:infod4:name1:xee"
        session = FakeSession(
            [
                FakeResponse("(doc)<a href='download.php?id=2'>dl</a>"),
                FakeResponse(content=payload),
            ]
        )
        code = self.run_main(["site.example", "https://site.example/details.php?id=2", str(out)], session)
        self.assertEqual(code, 0)
        self.assertEqual(out.read_bytes(), payload)
        self.assertEqual(session.headers["User-Agent"], mod.UA)
        self.assertEqual(session.calls[0][1], {"uid": "1", "pass": "secret"})
        self.assertEqual(session.calls[1][1], {"uid": "1", "pass": "secret"})


if __name__ == "__main__":
    unittest.main()