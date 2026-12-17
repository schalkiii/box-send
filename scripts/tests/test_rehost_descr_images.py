#!/usr/bin/env python3
"""rehost-descr-images.py：图片提取、pixhost 判定、下载校验和转存写盘。"""

from __future__ import annotations

import importlib.util
import io
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

import requests

SCRIPT = Path(__file__).resolve().parents[1] / "rehost-descr-images.py"
sys.path.insert(0, str(SCRIPT.parent))
SPEC = importlib.util.spec_from_file_location("rehost_descr_images", SCRIPT)
assert SPEC and SPEC.loader
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


class FakeResponse:
    def __init__(
        self, content: bytes = b"", headers: dict[str, str] | None = None, status: int = 200
    ) -> None:
        self.content = content
        self.headers = headers or {}
        self.status = status

    def raise_for_status(self) -> None:
        if self.status >= 400:
            raise requests.HTTPError(f"HTTP {self.status}")


class ImagesAndHostTest(unittest.TestCase):
    def test_images_keep_document_order_dedupe_and_only_http(self) -> None:
        text = (
            "[IMG] https://img.example/a.jpg [/IMG]\n"
            '<img alt="x" src="https://img.example/b.png">\n'
            "[img=640x480]https://img.example/a.jpg[/img]\n"
            "[img]ftp://img.example/c.jpg[/img]\n"
            "[img]https://img.example/c.jpg[/img]\n"
            '<img src="//cdn.example/d.jpg">\n'
        )
        self.assertEqual(
            mod.images(text),
            [
                "https://img.example/a.jpg",
                "https://img.example/b.png",
                "https://img.example/c.jpg",
            ],
        )

    def test_is_pixhost_url_checks_real_hostname(self) -> None:
        for url in (
            "https://pixhost.to/show/1/a.jpg",
            "https://img3.pixhost.cc/images/1/a.jpg",
            "HTTPS://IMG2.PIXHOST.TO/images/1/a.jpg",
        ):
            with self.subTest(url=url):
                self.assertTrue(mod.is_pixhost_url(url))
        for url in (
            "https://evil.example/?next=pixhost.to/a.jpg",
            "https://notpixhost.to/images/1/a.jpg",
            "https://pixhost.to.evil.example/images/1/a.jpg",
            "https://[bad",
            "not a url",
        ):
            with self.subTest(url=url):
                self.assertFalse(mod.is_pixhost_url(url))


class FetchTest(unittest.TestCase):
    def test_fetch_checks_headers_timeout_and_image_body(self) -> None:
        valid = b"\x89PNG\r\n\x1a\n" + b"0" * 2048
        with patch.object(
            mod.requests,
            "get",
            return_value=FakeResponse(valid, {"Content-Type": "IMAGE/PNG"}),
        ) as get:
            data = mod.fetch("https://old.example/a.jpg", "https://pt.example/details.php?id=1")
        self.assertEqual(data, valid)
        get.assert_called_once_with(
            "https://old.example/a.jpg",
            headers={
                "User-Agent": mod.UA,
                "Referer": "https://pt.example/details.php?id=1",
            },
            timeout=60,
        )

    def test_fetch_without_referer_omits_header_and_accepts_octet_stream(self) -> None:
        valid = b"\xff\xd8\xff\xe0" + b"0" * 2048
        with patch.object(
            mod.requests,
            "get",
            return_value=FakeResponse(valid, {"Content-Type": "application/octet-stream"}),
        ) as get:
            self.assertEqual(mod.fetch("https://old.example/a.jpg", ""), valid)
        headers = get.call_args.kwargs["headers"]
        self.assertNotIn("Referer", headers)

    def test_fetch_rejects_http_error_bad_type_short_and_fake_images(self) -> None:
        valid = b"\x89PNG\r\n\x1a\n" + b"0" * 2048
        cases = [
            (FakeResponse(valid, {"Content-Type": "image/png"}, status=404), requests.HTTPError),
            (FakeResponse(valid, {"Content-Type": "text/html"}), RuntimeError),
            (FakeResponse(b"\x89PNG\r\n\x1a\n", {"Content-Type": "image/png"}), RuntimeError),
            (FakeResponse(b"<html>" + b"0" * 2048), RuntimeError),
        ]
        for response, error in cases:
            with (
                self.subTest(headers=response.headers, status=response.status),
                patch.object(mod.requests, "get", return_value=response),
                self.assertRaises(error),
            ):
                mod.fetch("https://old.example/a.jpg", "https://pt.example/")


class UploadAndMainTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        self.descr = self.root / "in.txt"
        self.out = self.root / "nested" / "out.txt"

    def run_main(self, argv: list[str]) -> tuple[int, str]:
        out = io.StringIO()
        with patch.object(sys, "argv", [str(SCRIPT), *argv]), redirect_stdout(out):
            code = mod.main()
        return code, out.getvalue()

    def test_upload_pixhost_forwards_user_agent(self) -> None:
        with patch.object(
            mod, "upload_pixhost_bytes", return_value="https://img3.pixhost.to/images/9/a.png"
        ) as upload:
            result = mod.upload_pixhost(b"data", "descr-1.jpg")
        self.assertEqual(result, "https://img3.pixhost.to/images/9/a.png")
        upload.assert_called_once_with(b"data", "descr-1.jpg", ua=mod.UA)

    def test_main_no_images_returns_2_without_output(self) -> None:
        self.descr.write_text("只有文字，没有图片\n", encoding="utf-8")
        code, out = self.run_main(
            ["--descr-file", str(self.descr), "--out-file", str(self.out)]
        )
        self.assertEqual(code, 2)
        self.assertIn("简介里没有图片", out)
        self.assertFalse(self.out.exists())
        self.assertFalse(self.out.parent.exists())

    def test_main_rehosts_in_order_creates_parent_and_preserves_crlf(self) -> None:
        self.descr.write_text(
            '[img]https://old.example/1.jpg[/img]\r\n<img src="https://old.example/2.jpg">\r\n',
            encoding="utf-8",
            newline="",
        )

        def fake_fetch(url: str, referer: str) -> bytes:
            self.assertEqual(referer, "https://pt.example/details.php?id=7")
            return b"\x89PNG\r\n\x1a\n" + url.encode()

        def fake_upload(data: bytes, name: str) -> str:
            suffix = name.removeprefix("descr-").removesuffix(".jpg")
            return f"https://img3.pixhost.to/images/9/{suffix}.png"

        with (
            patch.object(mod, "fetch", side_effect=fake_fetch) as fetch,
            patch.object(mod, "upload_pixhost", side_effect=fake_upload) as upload,
        ):
            code, out = self.run_main(
                [
                    "--descr-file",
                    str(self.descr),
                    "--out-file",
                    str(self.out),
                    "--referer",
                    "https://pt.example/details.php?id=7",
                ]
            )
        self.assertEqual(code, 0, out)
        self.assertEqual(
            [call.args[0] for call in fetch.call_args_list],
            ["https://old.example/1.jpg", "https://old.example/2.jpg"],
        )
        self.assertEqual([call.args[1] for call in upload.call_args_list], ["descr-1.jpg", "descr-2.jpg"])
        raw = self.out.read_bytes()
        self.assertIn(b"\r\n", raw)
        text = raw.decode("utf-8")
        self.assertIn("[img]https://img3.pixhost.to/images/9/1.png[/img]", text)
        self.assertIn('<img src="https://img3.pixhost.to/images/9/2.png">', text)
        self.assertNotIn("old.example", text)
        self.assertIn("替换 2 张；剩余非 pixhost 0 张", out)

    def test_main_skips_existing_pixhost_and_keeps_text(self) -> None:
        text = (
            "[img]https://img1.pixhost.to/images/1/a.jpg[/img]\n"
            "[img]https://img3.pixhost.cc/images/2/b.jpg[/img]\n"
        )
        self.descr.write_text(text, encoding="utf-8")
        with (
            patch.object(mod, "fetch", side_effect=AssertionError("不应下载")) as fetch,
            patch.object(mod, "upload_pixhost", side_effect=AssertionError("不应上传")) as upload,
        ):
            code, out = self.run_main(
                ["--descr-file", str(self.descr), "--out-file", str(self.out)]
            )
        self.assertEqual(code, 0, out)
        self.assertEqual(self.out.read_text(encoding="utf-8"), text)
        fetch.assert_not_called()
        upload.assert_not_called()
        self.assertIn("已是 pixhost，跳过", out)

    def test_main_rehosts_lookalike_pixhost_url(self) -> None:
        old = "https://evil.example/?next=pixhost.to/a.jpg"
        self.descr.write_text(f"[img]{old}[/img]\n", encoding="utf-8")
        with (
            patch.object(mod, "fetch", return_value=b"img"),
            patch.object(
                mod, "upload_pixhost", return_value="https://img2.pixhost.to/images/3/new.jpg"
            ),
        ):
            code, out = self.run_main(
                ["--descr-file", str(self.descr), "--out-file", str(self.out)]
            )
        self.assertEqual(code, 0, out)
        self.assertIn("https://img2.pixhost.to/images/3/new.jpg", self.out.read_text(encoding="utf-8"))

    def test_main_reports_residual_non_pixhost_with_code_1(self) -> None:
        old = "https://old.example/1.jpg"
        self.descr.write_text(f"[img]{old}[/img]\n", encoding="utf-8")
        with (
            patch.object(mod, "fetch", return_value=b"img"),
            patch.object(mod, "upload_pixhost", return_value="https://other.example/new.jpg"),
        ):
            code, out = self.run_main(
                ["--descr-file", str(self.descr), "--out-file", str(self.out)]
            )
        self.assertEqual(code, 1)
        self.assertIn("剩余非 pixhost 1 张", out)
        self.assertIn("残留 https://other.example/new.jpg", out)
        self.assertTrue(self.out.exists())

    def test_main_failure_midway_writes_no_output(self) -> None:
        self.descr.write_text(
            "[img]https://old.example/1.jpg[/img]\n[img]https://old.example/2.jpg[/img]\n",
            encoding="utf-8",
        )
        for fetch_error, upload_error in ((RuntimeError("下载失败"), None), (None, RuntimeError("上传失败"))):
            with self.subTest(fetch_error=fetch_error, upload_error=upload_error):
                fetch_patch = patch.object(
                    mod, "fetch", side_effect=fetch_error if fetch_error else (lambda *_: b"img")
                )
                upload_patch = patch.object(
                    mod,
                    "upload_pixhost",
                    side_effect=upload_error
                    if upload_error
                    else (lambda *_: "https://img3.pixhost.to/images/1/a.jpg"),
                )
                with (
                    fetch_patch,
                    upload_patch,
                    self.assertRaises((fetch_error or upload_error).__class__),
                ):
                    self.run_main(
                        ["--descr-file", str(self.descr), "--out-file", str(self.out)]
                    )
                self.assertFalse(self.out.exists())
                self.assertFalse(self.out.parent.exists())


if __name__ == "__main__":
    unittest.main()