#!/usr/bin/env python3
"""仓库卫生测试：带 shebang 的文件必须在 Git 索引里可执行。

Windows 上 `os.access` 不可靠，Ruff 的 EXE001 也只在 Linux CI 生效；
直接查 `git ls-files -s` 的模式，能在本地和 CI 同时挡住“新脚本忘了补
可执行位”的回归。
"""

import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def git(*args: str) -> str:
    return subprocess.check_output(
        ["git", "-C", str(ROOT), *args],
        text=True,
        stderr=subprocess.DEVNULL,
    )


class ShebangModeTest(unittest.TestCase):
    def test_shebang_files_are_executable_in_git(self):
        try:
            listing = git("ls-files", "-s")
            shebangs = git("grep", "-l", "-I", "^#!", "--", ".")
        except (OSError, subprocess.CalledProcessError) as exc:
            self.skipTest(f"git 不可用，跳过索引模式检查：{exc}")

        modes = {}
        for line in listing.splitlines():
            try:
                meta, path = line.split("\t", 1)
                modes[path] = meta.split()[0]
            except (ValueError, IndexError):
                continue

        bad = [
            f"{path}（{modes.get(path, '未跟踪')}）"
            for path in shebangs.splitlines()
            if path and modes.get(path) != "100755"
        ]
        self.assertEqual(
            bad,
            [],
            "带 shebang 的文件必须设可执行位：git update-index --chmod=+x <文件>",
        )


if __name__ == "__main__":
    unittest.main()
