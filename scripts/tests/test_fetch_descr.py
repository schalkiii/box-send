#!/usr/bin/env python3
"""fetch-descr.py：参数校验、站点查找、cookie 过滤、表单解析和输出文件。"""

from __future__ import annotations

import importlib.util
import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / "fetch-descr.py"
SPEC = importlib.util.spec_from_file_location("fetch_descr", SCRIPT)
assert SPEC and SPEC.loader
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


class FakeResponse:
    def __init__(self, text: str) -> None:
        self.text = text
        self.status_code = 200


class FakeCookies:
    def __init__(self) -> None:
        self.set_calls: list[tuple[str, str, str]] = []

    def set(self, name: str, value: str, domain: str) -> None:
        self.set_calls.append((name, value, domain))


class FakeSession:
    def __init__(self, text: str) -> None:
        self.headers: dict[str, str] = {}
        self.cookies = FakeCookies()
        self.text = text
        self.get_calls: list[tuple[str, dict, int]] = []

    def get(self, url: str, headers=None, timeout=None):
        self.get_calls.append((url, dict(headers or {}), timeout))
        return FakeResponse(self.text)


class FetchDescrTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        base = self.root / "BoxSend"
        base.mkdir()
        (base / "boxsend.json").write_text(
            json.dumps(
                {
                    "sourceSites": [
                        {"id": "pt.example", "url": "https://pt.example/"},
                        {"id": "other", "url": "https://other.example/base/"},
                    ]
                }
            ),
            encoding="utf-8",
        )
        (base / "cookies.json").write_text(
            json.dumps(
                {
                    "pt.example": [
                        {"name": "uid", "value": "1"},
                        {"name": "empty", "value": ""},
                        {"value": "nameless"},
                        "bad-row",
                    ],
                    "other.example": [{"name": "uid", "value": "9"}],
                }
            ),
            encoding="utf-8",
        )
        self.out = self.root / "out"

    def run_main(self, argv: list[str], page: str = "", session: FakeSession | None = None):
        session = session or FakeSession(page)
        out, err = io.StringIO(), io.StringIO()
        with (
            patch.object(mod, "BASE", self.root / "BoxSend"),
            patch.object(mod, "OUT", self.out),
            patch.object(sys, "argv", [str(SCRIPT), *argv]),
            patch.object(mod.requests, "Session", return_value=session),
            redirect_stdout(out),
            redirect_stderr(err),
        ):
            code = mod.main()
        return code, out.getvalue(), err.getvalue(), session

    def test_wrong_arg_count_returns_2_without_session(self) -> None:
        with patch.object(mod.requests, "Session") as cls:
            code, _, err, _ = self.run_main(["only-site"])
            self.assertEqual(code, 2)
            self.assertIn("用法", err)
            cls.assert_not_called()

    def test_unknown_site_returns_1(self) -> None:
        code, _, err, _ = self.run_main(["missing", "1"])
        self.assertEqual(code, 1)
        self.assertIn("配置里找不到站点 missing", err)

    def test_no_takeedit_form_returns_1_and_writes_nothing(self) -> None:
        code, out, _, _ = self.run_main(["pt.example", "42"], "<html>no form</html>")
        self.assertEqual(code, 1)
        self.assertIn("没有 takeedit 表单", out)
        self.assertEqual(list(self.out.glob("*")) if self.out.exists() else [], [])

    def test_success_writes_files_filters_cookies_and_prints_stats(self) -> None:
        page = """
        <form action="takeedit.php?id=42">
          <input type="hidden" name="id" value="42">
          <textarea name="descr">[img]https://img/1.jpg[/img]\\n<img src="https://img/2.jpg">
剧情</textarea>
        </form>
        """
        code, out, _, session = self.run_main(["pt.example", "42"], page)
        self.assertEqual(code, 0, out)
        self.assertIn("简介字段 descr，长度", out)
        self.assertIn("含 BBCode [img]: True 含 <img: True", out)
        self.assertIn("开头:", out)
        descr = (self.out / "pt.example-42-descr.txt").read_text(encoding="utf-8")
        self.assertIn("[img]https://img/1.jpg[/img]", descr)
        fields = (self.out / "pt.example-42-fields.txt").read_text(encoding="utf-8")
        self.assertIn("id\t2", fields)
        self.assertIn("descr\t", fields)
        self.assertEqual(
            session.get_calls,
            [
                (
                    "https://pt.example/edit.php?id=42",
                    {"Referer": "https://pt.example/details.php?id=42"},
                    30,
                )
            ],
        )
        self.assertEqual(session.cookies.set_calls, [("uid", "1", "pt.example")])

    def test_missing_descr_field_returns_1_but_keeps_fields_txt(self) -> None:
        page = '<form action="takeedit.php?id=1"><input name="name" value="abc"></form>'
        code, out, _, _ = self.run_main(["other", "9"], page)
        self.assertEqual(code, 1)
        self.assertIn("没有简介字段", out)
        self.assertTrue((self.out / "other-9-fields.txt").exists())
        self.assertFalse((self.out / "other-9-descr.txt").exists())


if __name__ == "__main__":
    unittest.main()