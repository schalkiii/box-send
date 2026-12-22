#!/usr/bin/env python3
"""bsend-followup.ps1 的清理逻辑回归测试。

- 清理块必须在启动回访之前执行，才能覆盖被外部终止的上一轮遗留。
- 有 PowerShell 解释器时直接用脚本里的清理片段演练：只删 1 天前的
  followup-*.tmp 与 30 天前的 followup-*.log，当天的文件必须保留。
"""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
SCRIPT = SCRIPTS / "bsend-followup.ps1"
TMP_MARKER = "Get-ChildItem -LiteralPath $logDir -Filter 'followup-*.tmp'"
LOG_MARKER = "Get-ChildItem -LiteralPath $logDir -Filter 'followup-*.log'"


def _powershell() -> str | None:
    for name in ("pwsh", "powershell"):
        exe = shutil.which(name)
        if exe:
            return exe
    return None


def _cleanup_block(text: str) -> str:
    start = text.find(TMP_MARKER)
    if start < 0:
        raise AssertionError("找不到 followup-*.tmp 清理块")
    log_start = text.find(LOG_MARKER, start)
    if log_start < 0:
        raise AssertionError("找不到 followup-*.log 清理块")
    end = text.find("\n\n", log_start)
    if end < 0:
        raise AssertionError("清理块后应空一行再继续")
    return text[start:end]


class FollowupScriptCleanupTest(unittest.TestCase):
    def test_cleanup_runs_before_followup_starts(self) -> None:
        text = SCRIPT.read_text(encoding="utf-8")
        block = _cleanup_block(text)
        self.assertIn("AddDays(-1)", block)
        self.assertIn("AddDays(-30)", block)
        self.assertLess(
            text.index(TMP_MARKER),
            text.index("开始回访"),
            "清理块必须在启动回访之前，否则被外部终止时来不及清理",
        )

    def test_cleanup_pipeline_removes_only_stale_files(self) -> None:
        ps = _powershell()
        if not ps:
            self.skipTest("本机没有 pwsh/powershell 解释器")
        text = SCRIPT.read_text(encoding="utf-8")
        block = _cleanup_block(text)

        with tempfile.TemporaryDirectory(prefix="bsend-followup-cleanup-") as tmp:
            root = Path(tmp)
            now = time.time()
            specs = {
                "followup-20261221-230805-1.out.tmp": 2 * 86400,
                "followup-20261221-230805-1.err.tmp": 2 * 86400,
                "followup-20261223-020000-2.out.tmp": 0,
                "followup-20261001.log": 40 * 86400,
                "followup-20261222.log": 2 * 86400,
                "followup-20261223.log": 0,
            }
            for name, age in specs.items():
                path = root / name
                path.write_text("x", encoding="utf-8")
                os.utime(path, (now - age, now - age))

            snippet = root / "cleanup.ps1"
            snippet.write_text(
                "$logDir = $env:BSEND_TEST_LOGDIR\n" + block + "\n",
                encoding="utf-8-sig",
            )
            env = dict(os.environ, BSEND_TEST_LOGDIR=str(root))
            result = subprocess.run(
                [ps, "-NoProfile", "-NonInteractive", "-File", str(snippet)],
                capture_output=True,
                text=True,
                timeout=60,
                env=env,
                check=False,
            )
            self.assertEqual(
                result.returncode,
                0,
                f"清理片段执行失败：{result.stderr}",
            )
            remaining = sorted(p.name for p in root.iterdir() if p.is_file())
            self.assertEqual(
                remaining,
                [
                    "cleanup.ps1",
                    "followup-20261222.log",
                    "followup-20261223-020000-2.out.tmp",
                    "followup-20261223.log",
                ],
            )


if __name__ == "__main__":
    unittest.main()
