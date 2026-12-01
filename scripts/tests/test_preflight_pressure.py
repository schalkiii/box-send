#!/usr/bin/env python3
"""preflight-pressure.py 的建议逻辑测试。"""

from __future__ import annotations

import importlib.util
import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))

spec = importlib.util.spec_from_file_location(
    "preflight_pressure", SCRIPTS / "preflight-pressure.py"
)
assert spec is not None and spec.loader is not None
preflight = importlib.util.module_from_spec(spec)
spec.loader.exec_module(preflight)


class SuggestTest(unittest.TestCase):
    def test_normal_keeps_base(self) -> None:
        suggested, reasons = preflight.suggest_concurrency(6, 8.0, 500)
        self.assertEqual(suggested, 6)
        self.assertIn("正常", reasons[0])

    def test_low_memory_halves(self) -> None:
        suggested, reasons = preflight.suggest_concurrency(8, 1.0, 200)
        self.assertEqual(suggested, 4)
        self.assertTrue(any("内存" in reason for reason in reasons))

    def test_slow_qb_halves(self) -> None:
        suggested, reasons = preflight.suggest_concurrency(8, 8.0, 5000)
        self.assertEqual(suggested, 4)
        self.assertTrue(any("qB" in reason for reason in reasons))

    def test_both_problems_do_not_go_below_one(self) -> None:
        suggested, reasons = preflight.suggest_concurrency(1, 0.1, 9000)
        self.assertEqual(suggested, 1)
        self.assertEqual(len(reasons), 2)

    def test_caps_at_maximum(self) -> None:
        suggested, _ = preflight.suggest_concurrency(20, 8.0, 100, max_concurrency=12)
        self.assertEqual(suggested, 12)

    def test_unknown_values_keep_base(self) -> None:
        suggested, _ = preflight.suggest_concurrency(5, None, None)
        self.assertEqual(suggested, 5)


if __name__ == "__main__":
    unittest.main()
