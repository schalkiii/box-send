#!/usr/bin/env python3
"""维护脚本在没有 Windows 环境变量时也能被 unittest 导入（Linux CI 回归）。"""

from __future__ import annotations

import os
import subprocess
import sys
import unittest
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parents[1]
SCRIPTS = ("clean-live-descr.py", "fetch-descr.py", "fix-bbcode-descr.py")


class ImportWithoutWindowsEnvTest(unittest.TestCase):
    def test_imports_without_localappdata_or_temp(self) -> None:
        env = {
            key: value
            for key, value in os.environ.items()
            if key.upper() not in {"LOCALAPPDATA", "TEMP", "TMP"}
        }
        probe = (
            "import importlib.util, pathlib, sys\n"
            "root = pathlib.Path(sys.argv[1])\n"
            "for name in sys.argv[2:]:\n"
            "    mod_name = 'probe_' + name.replace('-', '_').replace('.', '_')\n"
            "    spec = importlib.util.spec_from_file_location(mod_name, root / name)\n"
            "    assert spec and spec.loader\n"
            "    mod = importlib.util.module_from_spec(spec)\n"
            "    spec.loader.exec_module(mod)\n"
        )
        proc = subprocess.run(
            [sys.executable, "-c", probe, str(SCRIPTS_DIR), *SCRIPTS],
            check=False,
            env=env,
            capture_output=True,
            text=True,
            encoding="utf-8",
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)


if __name__ == "__main__":
    unittest.main()