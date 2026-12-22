#!/usr/bin/env python3
"""reclassify-old-drafts.py：只改旧草稿失败项，备份可回放且不落临时文件。"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "reclassify-old-drafts.py"


class ReclassifyOldDraftsTest(unittest.TestCase):
    def test_reclassifies_only_old_draft_failures(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            coverage = root / "BoxSend" / "coverage.json"
            coverage.parent.mkdir(parents=True)
            original = {
                "contents": {
                    "m:test": {
                        "coverage": {
                            "old": {
                                "status": "failed",
                                "note": "早先批量演练的旧草稿",
                                "url": "https://example.test/details.php?id=1",
                            },
                            "real": {
                                "status": "failed",
                                "note": "站点明确报错",
                            },
                        }
                    }
                }
            }
            coverage.write_text(
                json.dumps(original, ensure_ascii=False), encoding="utf-8"
            )
            env = os.environ.copy()
            env["LOCALAPPDATA"] = str(root)
            proc = subprocess.run(
                [sys.executable, str(SCRIPT)],
                text=True,
                capture_output=True,
                env=env,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertIn("改 1 格", proc.stdout)

            text = coverage.read_text(encoding="utf-8")
            data = json.loads(text)
            self.assertEqual(
                text, json.dumps(data, ensure_ascii=False, separators=(",", ":"))
            )
            cells = data["contents"]["m:test"]["coverage"]
            self.assertEqual(cells["old"]["status"], "skipped")
            self.assertEqual(
                cells["old"]["note"],
                "早先批量演练留下的旧草稿，不是站点拒绝；要发需重新生成草稿",
            )
            self.assertEqual(cells["old"]["url"], "https://example.test/details.php?id=1")
            self.assertEqual(cells["real"], original["contents"]["m:test"]["coverage"]["real"])
            backups = list(coverage.parent.glob("coverage.json.bak-*"))
            self.assertEqual(len(backups), 1)
            self.assertEqual(json.loads(backups[0].read_text(encoding="utf-8")), original)
            self.assertEqual(list(coverage.parent.glob("coverage.json.tmp-*")), [])
            self.assertFalse((coverage.parent / "bsend-state.lock").exists())


if __name__ == "__main__":
    unittest.main()