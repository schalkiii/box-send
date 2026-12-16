#!/usr/bin/env python3
"""replay-reseed.py：文件校验、子进程失败/超时、断言和输出过滤。"""

from __future__ import annotations

import importlib.util
import io
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

SCRIPT = Path(__file__).resolve().parents[1] / "replay-reseed.py"
SPEC = importlib.util.spec_from_file_location("replay_reseed", SCRIPT)
assert SPEC and SPEC.loader
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


class ReplayReseedTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        root = Path(self._tmp.name)
        self.exe = root / "bsend.exe"
        self.config = root / "boxsend.json"
        self.exe.write_bytes(b"fake")
        self.config.write_text("{}", encoding="utf-8")

    def run_main(self, *extra: str):
        argv = [
            str(SCRIPT),
            "--draft",
            "7",
            "--exe",
            str(self.exe),
            "--config",
            str(self.config),
            *extra,
        ]
        out, err = io.StringIO(), io.StringIO()
        with patch.object(sys, "argv", argv), redirect_stdout(out), redirect_stderr(err):
            code = mod.main()
        return code, out.getvalue(), err.getvalue()

    def completed(self, stdout: str = "", stderr: str = "", code: int = 0):
        return subprocess.CompletedProcess(["bsend"], code, stdout, stderr)

    def test_missing_exe_or_config_returns_2(self) -> None:
        self.exe.unlink()
        code, _, err = self.run_main()
        self.assertEqual(code, 2)
        self.assertIn("找不到 bsend", err)
        self.exe.write_bytes(b"fake")
        self.config.unlink()
        code, _, err = self.run_main()
        self.assertEqual(code, 2)
        self.assertIn("找不到配置", err)

    def test_timeout_and_nonzero_exit(self) -> None:
        with patch.object(mod.subprocess, "run", side_effect=subprocess.TimeoutExpired("x", 1)):
            code, out, err = self.run_main("--timeout", "1")
        self.assertEqual(code, 2)
        self.assertIn("超时（1s）", err)
        self.assertIn("reseed --draft 7", out)

        with patch.object(mod.subprocess, "run", return_value=self.completed("错误", code=3)):
            code, _, err = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("退出码 3", err)

    def test_expect_and_reject_failures(self) -> None:
        result = self.completed(stdout="目标站 ok\n坏标记\n其他")
        with patch.object(mod.subprocess, "run", return_value=result):
            code, _, err = self.run_main("--expect", "必须有", "--reject", "坏标记")
        self.assertEqual(code, 1)
        self.assertIn("缺少预期内容", err)
        self.assertIn("必须有", err)
        self.assertIn("出现回归标记", err)
        self.assertIn("坏标记", err)

    def test_success_filters_default_and_show_lines(self) -> None:
        result = self.completed(
            stdout="目标站 A\n普通行\n阻断无\n错误无\n", stderr="失败无\n普通错误行"
        )
        with patch.object(mod.subprocess, "run", return_value=result):
            code, out, err = self.run_main("--expect", "目标站 A", "--reject", "回归")
        self.assertEqual(code, 0, err)
        self.assertIn("目标站 A", out)
        self.assertIn("阻断无", out)
        self.assertIn("普通错误行", out)
        self.assertNotIn("普通行", out)
        self.assertIn("通过（draft 7，1 条预期）", out)

        with patch.object(mod.subprocess, "run", return_value=result):
            code, out, _ = self.run_main("--full")
        self.assertEqual(code, 0)
        self.assertIn("普通行", out)

    def test_show_overrides_default_filter(self) -> None:
        result = self.completed(stdout="目标站 A\n特殊行\n")
        with patch.object(mod.subprocess, "run", return_value=result):
            code, out, _ = self.run_main("--show", "特殊")
        self.assertEqual(code, 0)
        self.assertIn("特殊行", out)
        self.assertNotIn("目标站 A\n普通", out)


if __name__ == "__main__":
    unittest.main()