#!/usr/bin/env python3
"""scan-site-messages.py：站点筛选、Cookie 匹配、消息提取、登录/异常判定与 JSON 输出。"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

SCRIPT = Path(__file__).resolve().parents[1] / "scan-site-messages.py"


class ScanSiteMessagesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.requests_seen: list[tuple[str, str]] = []
        test_case = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, format: str, *args: object) -> None:
                pass

            def do_GET(self) -> None:
                path = urlsplit(self.path).path
                test_case.requests_seen.append((path, self.headers.get("Cookie", "")))
                if path == "/qingwa/messages.php":
                    rows = [
                        (
                            '<tr><td>发件人 张三</td><td><a href="viewmessage.php?id=1">'
                            "  第一条 消息 </a></td></tr>"
                        )
                    ]
                    rows += [
                        f'<a href="viewmessage.php?id={i}">消息 {i}</a>' for i in range(2, 22)
                    ]
                    body = f"<html><head><title>消息中心</title></head><body>{''.join(rows)}</body></html>"
                    self._send(200, body)
                elif path == "/tjupt/messages.php":
                    self.send_response(302)
                    self.send_header("Location", "/tjupt/login.php")
                    self.end_headers()
                elif path == "/tjupt/login.php":
                    self._send(200, "<html><head><title>Sign in</title></head><body></body></html>")
                elif path == "/muxuege/messages.php":
                    self._send(
                        200,
                        "<html><head><title>登录 - 消息</title></head>"
                        '<body><a href="viewmessage.php?id=7">登录后查看</a></body></html>',
                    )
                elif path == "/ptba/messages.php":
                    self._send(500, "<html><head><title>Error</title></head><body></body></html>")
                elif path == "/xingyunge/messages.php":
                    self.close_connection = True
                    self.connection.close()
                else:
                    self._send(404, "<html><head><title>Not Found</title></head></html>")

            def _send(self, status: int, body: str) -> None:
                data = body.encode("utf-8")
                self.send_response(status)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.port = self.server.server_address[1]
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def tearDown(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)

    def test_scan_reports_messages_logins_http_errors_and_network_errors(self) -> None:
        host = f"127.0.0.1:{self.port}"
        base = f"http://{host}"
        sites = [
            {"id": "qingwa", "url": f"{base}/qingwa/"},
            {"id": "tjupt", "url": f"{base}/tjupt"},
            {"id": "muxuege", "url": f"{base}/muxuege/"},
            {"id": "ptba", "url": f"{base}/ptba/"},
            {"id": "xingyunge", "url": f"{base}/xingyunge/"},
            {"id": "not-in-scan-list", "url": f"{base}/not-in-scan-list/"},
        ]
        cookies = {
            host: [{"name": "exact", "value": "one"}],
            f"0.0.1:{self.port}": [{"name": "parent", "value": "two"}],
            "other.example": [{"name": "leak", "value": "no"}],
        }

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            box_dir = root / "BoxSend"
            box_dir.mkdir()
            (box_dir / "boxsend.json").write_text(
                json.dumps({"sourceSites": sites}, ensure_ascii=False), encoding="utf-8"
            )
            (box_dir / "cookies.json").write_text(
                json.dumps(cookies, ensure_ascii=False), encoding="utf-8"
            )
            env = os.environ.copy()
            env["LOCALAPPDATA"] = str(root)
            env["PYTHONIOENCODING"] = "utf-8"
            env["PYTHONUTF8"] = "1"
            proc = subprocess.run(
                [sys.executable, str(SCRIPT)],
                text=True,
                encoding="utf-8",
                errors="replace",
                capture_output=True,
                env=env,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)

            files = list((box_dir / "evidence").glob("site-message-scan3-*.json"))
            self.assertEqual(len(files), 1)
            rows = json.loads(files[0].read_text(encoding="utf-8"))

        by_site = {row["site"]: row for row in rows}
        self.assertEqual(
            [row["site"] for row in rows],
            ["qingwa", "tjupt", "muxuege", "ptba", "xingyunge"],
        )
        self.assertNotIn("not-in-scan-list", by_site)

        qingwa = by_site["qingwa"]
        self.assertEqual(qingwa["host"], host)
        self.assertEqual(qingwa["status"], 200)
        self.assertEqual(qingwa["title"], "消息中心")
        self.assertFalse(qingwa["login"])
        self.assertEqual(len(qingwa["links"]), 20)
        self.assertEqual(qingwa["links"][0]["t"], "第一条 消息")
        self.assertEqual(qingwa["links"][0]["h"], "viewmessage.php?id=1")
        self.assertIn("发件人 张三", qingwa["links"][0]["row"])
        self.assertEqual(qingwa["links"][-1]["h"], "viewmessage.php?id=20")
        self.assertNotIn("viewmessage.php?id=21", json.dumps(qingwa["links"]))

        qingwa_cookie = next(cookie for path, cookie in self.requests_seen if path == "/qingwa/messages.php")
        self.assertIn("exact=one", qingwa_cookie)
        self.assertIn("parent=two", qingwa_cookie)
        self.assertNotIn("leak=no", qingwa_cookie)

        tjupt = by_site["tjupt"]
        self.assertEqual(tjupt["status"], 200)
        self.assertIn("/tjupt/login.php", tjupt["final"])
        self.assertTrue(tjupt["login"])

        muxuege = by_site["muxuege"]
        self.assertEqual(muxuege["status"], 200)
        self.assertTrue(muxuege["login"])
        self.assertEqual(muxuege["links"][0]["row"], "登录后查看")

        ptba = by_site["ptba"]
        self.assertEqual(ptba["status"], 500)
        self.assertFalse(ptba["login"])
        self.assertEqual(ptba["links"], [])

        xingyunge = by_site["xingyunge"]
        self.assertIsNone(xingyunge["status"])
        self.assertTrue(xingyunge["error"])
        self.assertEqual(xingyunge["links"], [])

        scanned_paths = [path for path, _ in self.requests_seen]
        self.assertNotIn("/not-in-scan-list/messages.php", scanned_paths)


if __name__ == "__main__":
    unittest.main()