"""Unit tests for the typing latency budget."""

from __future__ import annotations

import unittest

import typing_latency


class BudgetTests(unittest.TestCase):
    def failures(self, keys: list[float]) -> list[str]:
        return typing_latency.over_budget(typing_latency.summarize({"tl": keys}))

    def test_keys_within_the_budget_pass(self) -> None:
        self.assertEqual(self.failures([16.0] * 100), [])

    def test_a_slow_tail_fails_on_p95(self) -> None:
        self.assertEqual(self.failures([1.0] * 90 + [20.0] * 10), ["tl p95: 20.0 ms, budget 16 ms"])

    def test_one_very_slow_key_fails(self) -> None:
        self.assertEqual(self.failures([1.0] * 99 + [60.0]), ["tl max: 60.0 ms, budget 30 ms"])

    def test_each_key_keeps_its_fastest_round(self) -> None:
        rounds = [{"groups_us": {"tl": [1000.0, 9000.0]}}, {"groups_us": {"tl": [5000.0, 2000.0]}}]
        self.assertEqual(typing_latency.fastest(rounds), {"tl": [1.0, 2.0]})


if __name__ == "__main__":
    unittest.main()
