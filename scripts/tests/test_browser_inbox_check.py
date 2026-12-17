#!/usr/bin/env python3
"""browser-inbox-check.py：浏览器守护调用、页面结果解析、异常兜底与 JSON 落盘。"""

from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import requests

SCRIPT = Path(__file__).resolve().parents[1] / "browser-inbox-check.py"
SPEC = importlib.util.spec_from_file_location("browser_inbox_check", SCRIPT)
assert SPEC and SPEC.loader
inbox_mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(inbox_mod)


class FakeResponse:
    def __init__(self, data: object = None, error: Exception | None = None) -> None:
        self.data = data
        self.error = error
        self.status_checked = False

    def raise_for_status(self) -> None:
        self.status_checked = True
        if self.error is not None:
            raise self.error

    def json(self) -> object:
        return self.data


class BrowserInboxCheckTest(unittest.TestCase):
    def test_call_posts_command_payload_and_propagates_http_error(self) -> None:
        response = FakeResponse({"ok": True})
        with mock.patch.object(inbox_mod.requests, "post", return_value=response) as post:
            self.assertEqual(inbox_mod.call("navigate", {"url": "https://pt.example/"}, 12), {"ok": True})
        post.assert_called_once_with(
            inbox_mod.DAEMON,
            json={
                "action": "navigate",
                "args": {"url": "https://pt.example/"},
                "session": inbox_mod.SESSION,
            },
            timeout=12,
        )
        self.assertTrue(response.status_checked)

        default_response = FakeResponse({"ok": True})
        error_response = FakeResponse(error=requests.HTTPError("500"))
        with mock.patch.object(
            inbox_mod.requests, "post", side_effect=[default_response, error_response]
        ) as post:
            inbox_mod.call("close_session")
            with self.assertRaises(requests.HTTPError):
                inbox_mod.call("evaluate", {"code": "1"}, 5)
        self.assertEqual(post.call_args_list[0].kwargs["json"]["args"], {})
        self.assertEqual(post.call_args_list[0].kwargs["timeout"], 90)
        self.assertTrue(default_response.status_checked)
        self.assertTrue(error_response.status_checked)

    def test_check_parses_result_and_handles_bad_json_and_request_error(self) -> None:
        events: list[tuple[str, dict | None, int]] = []

        def fake_call(action: str, args: dict | None = None, timeout: int = 90) -> dict:
            events.append((action, args, timeout))
            if action == "navigate":
                return {"ok": True}
            if action == "evaluate":
                return {
                    "value": json.dumps(
                        {
                            "url": "https://pt.example/messages.php",
                            "title": "收件箱",
                            "rows": ["第一条 消息"],
                        },
                        ensure_ascii=False,
                    )
                }
            raise AssertionError(action)

        stdout = io.StringIO()
        with (
            mock.patch.object(inbox_mod, "call", side_effect=fake_call),
            mock.patch.object(inbox_mod.time, "sleep", return_value=None) as sleep,
            contextlib.redirect_stdout(stdout),
        ):
            out = inbox_mod.check("tey", "https://pt.example/")

        self.assertEqual(out["site"], "tey")
        self.assertEqual(out["base"], "https://pt.example/")
        self.assertEqual(out["url"], "https://pt.example/messages.php")
        self.assertEqual(out["title"], "收件箱")
        self.assertEqual(out["rows"], ["第一条 消息"])
        self.assertNotIn("error", out)
        self.assertEqual(events[0][0], "navigate")
        self.assertEqual(events[0][1], {"url": "https://pt.example/", "newTab": True, "group_title": "PT 收件箱复核"})
        self.assertEqual(events[0][2], 120)
        self.assertEqual(events[1][1], {"url": "https://pt.example/messages.php", "newTab": False})
        self.assertEqual(events[2][0], "evaluate")
        self.assertEqual(events[2][2], 60)
        self.assertEqual(sleep.call_count, 2)
        self.assertEqual(json.loads(stdout.getvalue().strip()), out)

        bad_json_stdout = io.StringIO()
        with (
            mock.patch.object(
                inbox_mod,
                "call",
                side_effect=[
                    {"ok": True},
                    {"ok": True},
                    {"data": {"value": "not json"}},
                ],
            ),
            mock.patch.object(inbox_mod.time, "sleep", return_value=None),
            contextlib.redirect_stdout(bad_json_stdout),
        ):
            bad_json = inbox_mod.check("tey", "https://pt.example")
        self.assertEqual(set(bad_json), {"site", "base", "raw"})
        self.assertEqual(json.loads(bad_json_stdout.getvalue().strip()), bad_json)

        error_stdout = io.StringIO()
        with (
            mock.patch.object(inbox_mod, "call", side_effect=requests.ConnectionError("x" * 400)),
            mock.patch.object(inbox_mod.time, "sleep", return_value=None),
            contextlib.redirect_stdout(error_stdout),
        ):
            failed = inbox_mod.check("tey", "https://pt.example")
        self.assertEqual(failed["site"], "tey")
        self.assertEqual(len(failed["error"]), 300)
        self.assertTrue(failed["error"].startswith("x" * 20))
        self.assertNotIn("raw", failed)
        self.assertEqual(json.loads(error_stdout.getvalue().strip()), failed)

    def test_main_scans_sites_writes_json_and_tolerates_close_failure(self) -> None:
        calls: list[tuple[str, dict | None, int]] = []

        def fake_call(action: str, args: dict | None = None, timeout: int = 90) -> dict:
            calls.append((action, args, timeout))
            if action == "navigate":
                return {"ok": True}
            if action == "evaluate":
                return {
                    "data": {
                        "value": json.dumps(
                            {"url": "https://pt.example/messages.php", "title": "收件箱", "rows": ["消息"]},
                            ensure_ascii=False,
                        )
                    }
                }
            if action == "close_session":
                raise requests.ConnectionError("gone")
            raise AssertionError(action)

        with tempfile.TemporaryDirectory() as tmp:
            with (
                mock.patch.object(
                    inbox_mod,
                    "SITES",
                    [("one", "https://one.example"), ("two", "https://two.example")],
                ),
                mock.patch.object(inbox_mod, "call", side_effect=fake_call),
                mock.patch.object(inbox_mod.time, "sleep", return_value=None) as sleep,
                mock.patch.dict(os.environ, {"LOCALAPPDATA": tmp}),
                contextlib.redirect_stdout(io.StringIO()) as stdout,
            ):
                out_path = inbox_mod.main()

            files = list((Path(tmp) / "BoxSend" / "evidence").glob("browser-inbox-*.json"))
            self.assertEqual(files, [out_path])
            rows = json.loads(out_path.read_text(encoding="utf-8"))

        self.assertEqual([row["site"] for row in rows], ["one", "two"])
        self.assertEqual([row["base"] for row in rows], ["https://one.example", "https://two.example"])
        self.assertEqual([row["title"] for row in rows], ["收件箱", "收件箱"])
        printed = [json.loads(line) for line in stdout.getvalue().splitlines()]
        self.assertEqual(printed, rows)
        self.assertEqual(
            [action for action, _, _ in calls],
            ["navigate", "navigate", "evaluate", "navigate", "navigate", "evaluate", "close_session"],
        )
        self.assertEqual(calls[-1], ("close_session", {}, 30))
        self.assertEqual(sleep.call_count, 4)


if __name__ == "__main__":
    unittest.main()