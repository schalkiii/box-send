#!/usr/bin/env python3
"""site-post-stats.py：日志去重、成功结果判定、时间解析和输出排序。"""

from __future__ import annotations

import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "site-post-stats.py"
SPEC = importlib.util.spec_from_file_location("site_post_stats", SCRIPT)
assert SPEC and SPEC.loader
stats_mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(stats_mod)


class SitePostStatsTest(unittest.TestCase):
    def test_is_new_post_filters_result_and_existed_url(self) -> None:
        for result in ("posted", "posted_verifying", "pending_review", "posted_unresolved"):
            self.assertTrue(stats_mod.is_new_post({"result": result, "url": "https://x/1"}))
        self.assertTrue(stats_mod.is_new_post({"result": "posted", "url": "https://x/1?existed=0"}))
        self.assertFalse(stats_mod.is_new_post({"result": "failed", "url": "https://x/1"}))
        self.assertFalse(
            stats_mod.is_new_post({"result": "posted", "url": "https://x/1?existed=1"})
        )

    def test_unix_seconds_handles_utc_offset_naive_and_bad_input(self) -> None:
        expected = 1767196800  # 2026-01-01 00:00:00 +08:00
        self.assertEqual(stats_mod.unix_seconds("2026-01-01T00:00:00+08:00"), expected)
        self.assertEqual(stats_mod.unix_seconds("2025-12-31T16:00:00Z"), expected)
        self.assertEqual(stats_mod.unix_seconds("2026-01-01T00:00:00"), expected)
        self.assertEqual(stats_mod.unix_seconds(123), 123)
        self.assertEqual(stats_mod.unix_seconds("not-a-date"), 0)
        self.assertEqual(stats_mod.unix_seconds(None), 0)
        self.assertEqual(stats_mod.unix_seconds(True), 0)

    def test_json_output_dedupes_across_logs_and_uses_latest_time(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            audit_rows = [
                {"site": "QINGWA", "key": "m:1", "result": "posted", "at": 100, "url": "u1"},
                {"site": "qingwa", "key": "m:1", "result": "posted", "at": 200, "url": "u2"},
                {"site": "qingwa", "key": "m:2", "result": "posted", "url": "u3?existed=1"},
                {"site": "qingwa", "key": "m:3", "result": "posted", "at": "bad", "url": "u4"},
                {"site": "", "key": "m:4", "result": "posted", "at": 999, "url": "u5"},
            ]
            audit_text = "\n".join(json.dumps(r) for r in audit_rows) + "\nnot json\n"
            (root / "auto-audit.jsonl").write_text(audit_text, encoding="utf-8")
            reseed_rows = [
                {
                    "target_site": "qingwa",
                    "key": "m:1",
                    "result": "posted",
                    "at": 300,
                    "url": "u6",
                },
                {"target_site": "ptba", "key": "m:9", "result": "pending_review", "at": 50, "url": "u7"},
                {"target_site": "ptba", "key": "m:8", "result": "posted", "at": 60, "url": "u8"},
            ]
            (root / "reseed-log.jsonl").write_text(
                "\n".join(json.dumps(r) for r in reseed_rows), encoding="utf-8"
            )

            proc = subprocess.run(
                [sys.executable, str(SCRIPT), "--data-dir", str(root), "--json"],
                text=True,
                capture_output=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            rows = json.loads(proc.stdout)
            by_site = {r["site"]: r for r in rows}
            self.assertEqual(by_site["qingwa"]["posted"], 2)
            self.assertEqual(by_site["qingwa"]["last_at"], 300)
            self.assertEqual(by_site["qingwa"]["last_url"], "u6")
            self.assertEqual(by_site["ptba"]["posted"], 2)
            self.assertEqual(by_site["ptba"]["last_at"], 60)
            self.assertEqual([r["site"] for r in rows[:2]], ["qingwa", "ptba"])
            self.assertEqual(by_site["ptba"]["last_at_text"], "1970-01-01 08:01")


if __name__ == "__main__":
    unittest.main()