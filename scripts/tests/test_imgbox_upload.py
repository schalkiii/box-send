#!/usr/bin/env python3
"""imgbox-upload.py：会话/图库/上传请求、文件句柄关闭、错误处理和输出格式。"""

from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import requests

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
SCRIPT = SCRIPTS / "imgbox-upload.py"
SPEC = importlib.util.spec_from_file_location("imgbox_upload", SCRIPT)
assert SPEC and SPEC.loader
imgbox = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(imgbox)


class FakeResponse:
    def __init__(self, text: str = "", data: object = None, error: Exception | None = None) -> None:
        self.text = text
        self.data = data
        self.error = error
        self.status_checked = False

    def raise_for_status(self) -> None:
        self.status_checked = True
        if self.error is not None:
            raise self.error

    def json(self) -> object:
        return self.data


class FakeSession:
    def __init__(
        self,
        get_response: FakeResponse | None = None,
        post_responses: list[FakeResponse] | None = None,
    ) -> None:
        self.headers: dict[str, str] = {}
        self.get_response = get_response
        self.post_responses = list(post_responses or [])
        self.get_calls: list[tuple[str, int]] = []
        self.post_calls: list[dict] = []

    def get(self, url: str, timeout: int) -> FakeResponse:
        self.get_calls.append((url, timeout))
        assert self.get_response is not None
        return self.get_response

    def post(self, url: str, **kwargs: object) -> FakeResponse:
        self.post_calls.append({"url": url, **kwargs})
        if not self.post_responses:
            raise AssertionError("unexpected post")
        return self.post_responses.pop(0)


class ImgboxUploadTest(unittest.TestCase):
    def test_create_session_sets_ua_and_reads_csrf_token(self) -> None:
        page = FakeResponse(
            text='<input name="authenticity_token" type="hidden" value="csrf-123">'
        )
        session = FakeSession(page)
        with mock.patch.object(imgbox.requests, "Session", return_value=session):
            out, csrf = imgbox.create_session()
        self.assertIs(out, session)
        self.assertEqual(csrf, "csrf-123")
        self.assertEqual(session.headers["User-Agent"], imgbox.UA)
        self.assertEqual(session.get_calls, [(imgbox.BASE, 30)])
        self.assertTrue(page.status_checked)

        missing = FakeSession(FakeResponse(text="<html>changed</html>"))
        with (
            mock.patch.object(imgbox.requests, "Session", return_value=missing),
            self.assertRaisesRegex(RuntimeError, "authenticity_token"),
        ):
            imgbox.create_session()

        broken = FakeSession(FakeResponse(error=requests.HTTPError("503")))
        with (
            mock.patch.object(imgbox.requests, "Session", return_value=broken),
            self.assertRaises(requests.HTTPError),
        ):
            imgbox.create_session()
        self.assertTrue(broken.get_response.status_checked)

    def test_create_gallery_posts_token_request_and_validates_response(self) -> None:
        payload = {"token_id": "tid", "token_secret": "tsec", "gallery_id": "gid"}
        response = FakeResponse(data=payload)
        session = FakeSession(post_responses=[response])
        data = imgbox.create_gallery(session, "csrf-1")
        self.assertEqual(data, payload)
        self.assertEqual(
            session.post_calls,
            [
                {
                    "url": imgbox.BASE + "/ajax/token/generate",
                    "headers": {
                        "X-CSRF-Token": "csrf-1",
                        "X-Requested-With": "XMLHttpRequest",
                        "Content-Type": "application/x-www-form-urlencoded; charset=UTF-8",
                        "Origin": imgbox.BASE,
                        "Referer": imgbox.BASE + "/",
                    },
                    "data": {
                        "gallery": "true",
                        "gallery_title": "pt-desc",
                        "comments_enabled": "0",
                    },
                    "timeout": 30,
                }
            ],
        )
        self.assertTrue(response.status_checked)

        empty = FakeResponse(data={"token_id": "", "token_secret": "tsec"})
        with self.assertRaisesRegex(RuntimeError, "token/generate"):
            imgbox.create_gallery(FakeSession(post_responses=[empty]), "csrf-1")

        failed = FakeResponse(data={}, error=requests.HTTPError("500"))
        with self.assertRaises(requests.HTTPError):
            imgbox.create_gallery(FakeSession(post_responses=[failed]), "csrf-1")
        self.assertTrue(failed.status_checked)

    def test_upload_checks_size_uploads_files_and_closes_handles(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            first = root / "a.jpg"
            second = root / "b.png"
            first.write_bytes(b"first-image")
            second.write_bytes(b"second-image")

            session = mock.Mock()
            captured: list[tuple[str, str, bytes, str]] = []
            opened_handles: list[object] = []

            def fake_post(url: str, **kwargs: object) -> FakeResponse:
                self.assertEqual(url, imgbox.BASE + "/upload/process")
                self.assertEqual(kwargs["timeout"], 120)
                self.assertEqual(kwargs["headers"]["X-CSRF-Token"], "csrf-2")
                self.assertEqual(kwargs["data"]["token_id"], "tid")
                self.assertEqual(kwargs["data"]["token_secret"], "tsec")
                self.assertEqual(kwargs["data"]["gallery_id"], "gid")
                self.assertEqual(kwargs["data"]["gallery_secret"], "gsec")
                for field, (name, handle, mime) in kwargs["files"]:
                    opened_handles.append(handle)
                    captured.append((field, name, handle.read(), mime))
                return FakeResponse(
                    data={
                        "files": [
                            {
                                "name": "a.jpg",
                                "original_url": "https://imgbox.com/a.jpg",
                                "url": "https://imgbox.com/g/a",
                            },
                            {
                                "name": "b.png",
                                "original_url": "https://imgbox.com/b.png",
                                "url": "https://imgbox.com/g/b",
                            },
                        ]
                    }
                )

            session.post.side_effect = fake_post
            gallery = {
                "token_id": "tid",
                "token_secret": "tsec",
                "gallery_id": "gid",
                "gallery_secret": "gsec",
            }
            with mock.patch.object(imgbox, "ensure_upload_size") as ensure_size:
                data = imgbox.upload(session, "csrf-2", gallery, [first, second])

            self.assertEqual(
                ensure_size.call_args_list,
                [
                    mock.call(first.stat().st_size, "imgbox", "a.jpg"),
                    mock.call(second.stat().st_size, "imgbox", "b.png"),
                ],
            )
            self.assertEqual(
                captured,
                [
                    ("files[]", "a.jpg", b"first-image", "application/octet-stream"),
                    ("files[]", "b.png", b"second-image", "application/octet-stream"),
                ],
            )
            self.assertEqual(len(data["files"]), 2)
            self.assertEqual(len(session.post.call_args.kwargs["files"]), 2)
            self.assertEqual(len(opened_handles), 2)
            self.assertTrue(all(handle.closed for handle in opened_handles))

            oversized_path = root / "huge.jpg"
            oversized_path.write_bytes(b"x")
            session.post.reset_mock()
            with (
                mock.patch.object(imgbox, "ensure_upload_size", side_effect=ValueError("太大")),
                self.assertRaisesRegex(ValueError, "太大"),
            ):
                imgbox.upload(session, "csrf-2", gallery, [oversized_path])
            session.post.assert_not_called()

            no_files_session = mock.Mock()
            no_files_session.post.return_value = FakeResponse(data={"files": []})
            with self.assertRaisesRegex(RuntimeError, "上传失败"):
                imgbox.upload(no_files_session, "csrf-2", gallery, [first])

            bad_session = mock.Mock()
            bad_session.post.return_value = FakeResponse(
                data={}, error=requests.HTTPError("502")
            )
            with self.assertRaises(requests.HTTPError):
                imgbox.upload(bad_session, "csrf-2", gallery, [first])
            self.assertTrue(bad_session.post.return_value.status_checked)

    def test_main_missing_file_returns_2_without_network(self) -> None:
        stderr = io.StringIO()
        with (
            mock.patch.object(imgbox.sys, "argv", ["imgbox-upload.py", "missing.jpg"]),
            mock.patch.object(imgbox, "create_session") as create,
            contextlib.redirect_stderr(stderr),
        ):
            code = imgbox.main()
        self.assertEqual(code, 2)
        self.assertIn("文件不存在", stderr.getvalue())
        create.assert_not_called()

    def test_main_outputs_json_and_file_lines_and_handles_upload_error(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            first = root / "a.jpg"
            second = root / "b.png"
            first.write_bytes(b"a")
            second.write_bytes(b"b")
            upload_data = {
                "files": [
                    {"name": "a.jpg", "original_url": "https://imgbox.com/a", "url": "p1"},
                    {"name": "b.png", "original_url": "https://imgbox.com/b", "url": "p2"},
                ]
            }
            gallery = {"gallery_id": "gid", "gallery_secret": "gsec"}
            with (
                mock.patch.object(imgbox, "create_session", return_value=("s", "csrf")),
                mock.patch.object(imgbox, "create_gallery", return_value=gallery),
                mock.patch.object(imgbox, "upload", return_value=upload_data) as upload,
                contextlib.redirect_stdout(io.StringIO()) as stdout,
                mock.patch.object(
                    imgbox.sys, "argv", ["imgbox-upload.py", str(first), str(second)]
                ),
            ):
                code = imgbox.main()
            self.assertEqual(code, 0)
            upload.assert_called_once_with("s", "csrf", gallery, [first, second])
            lines = stdout.getvalue().splitlines()
            self.assertEqual(len(lines), 3)
            out = json.loads(lines[0])
            self.assertEqual(
                out,
                {
                    "ok": True,
                    "gallery_edit": "https://imgbox.com/gallery/edit/gid/gsec",
                    "files": [
                        {
                            "name": "a.jpg",
                            "url": "https://imgbox.com/a",
                            "page": "p1",
                        },
                        {
                            "name": "b.png",
                            "url": "https://imgbox.com/b",
                            "page": "p2",
                        },
                    ],
                },
            )
            self.assertEqual(lines[1], "a.jpg\thttps://imgbox.com/a")
            self.assertEqual(lines[2], "b.png\thttps://imgbox.com/b")

            with (
                mock.patch.object(imgbox, "create_session", return_value=("s", "csrf")),
                mock.patch.object(imgbox, "create_gallery", return_value=gallery),
                mock.patch.object(imgbox, "upload", return_value=upload_data),
                contextlib.redirect_stdout(io.StringIO()) as json_stdout,
                mock.patch.object(
                    imgbox.sys, "argv", ["imgbox-upload.py", "--json", str(first)]
                ),
            ):
                code = imgbox.main()
            self.assertEqual(code, 0)
            self.assertEqual(len(json_stdout.getvalue().splitlines()), 1)

            stderr = io.StringIO()
            with (
                mock.patch.object(imgbox, "create_session", side_effect=RuntimeError("boom")),
                contextlib.redirect_stderr(stderr),
                mock.patch.object(imgbox.sys, "argv", ["imgbox-upload.py", str(first)]),
            ):
                code = imgbox.main()
            self.assertEqual(code, 1)
            self.assertIn("上传失败：boom", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()