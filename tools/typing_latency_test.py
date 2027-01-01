"""Unit tests for the typing latency budget."""

from __future__ import annotations

import unittest

import typing_latency
import typing_latency_report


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

    def test_resources_from_the_rounds(self) -> None:
        rounds = [{"setup_us": 5000.0, "groups_us": {"tl": [1000.0, 9000.0]}, "cpu_ms": 4.0, "memory_bytes": 3e7},
                  {"setup_us": 4000.0, "groups_us": {"tl": [3000.0, 2000.0]}, "cpu_ms": 6.0, "memory_bytes": 4e7}]
        # Startup 5 + 1 ms against 4 + 3; 4 ms over 2 keys, 10 keys a second = 20 ms of every 1,000.
        self.assertEqual(typing_latency.resources(rounds), {"startup_ms": 6.0, "cpu_percent": 2.0, "memory_mb": 40.0})


class DiscordTests(unittest.TestCase):
    def report(self, p95: float) -> dict:
        rows = typing_latency.summarize({"poj": [p95] * 100})
        return {"budget_ms": typing_latency.BUDGET_MS, "groups": rows, "failures": typing_latency.over_budget(rows),
                "startup_ms": 20.0, "cpu_percent": 1.5, "memory_mb": 40.0}

    def message(self, **reports: dict | None) -> tuple[str, str]:
        embed = typing_latency_report.discord(reports, "https://example.invalid", "0123456789abcdef")["embeds"][0]
        return embed["title"], "\n".join(field["value"] for field in embed["fields"])

    def test_every_platform_passing(self) -> None:
        title, text = self.message(Linux=self.report(4.0))
        self.assertEqual(title, "✅ Engine speed: 1 of 1 platforms passed")
        self.assertIn("✅ Linux", text)
        self.assertNotIn("❌", text)

    def test_the_target_is_named(self) -> None:
        _, text = self.message(Linux=self.report(4.0))
        self.assertIn("Engine: tested", text)
        self.assertIn("UI: not tested", text)

    def test_a_platform_over_the_budget_fails_the_night_and_says_where(self) -> None:
        title, text = self.message(Linux=self.report(4.0), Android=self.report(20.0))
        self.assertEqual(title, "❌ Engine speed: 1 of 2 platforms passed")
        self.assertIn("❌ **Android**: POJ, 95% of keys: 20.0 ms (limit 16)", text)

    def test_a_platform_without_a_report_is_not_a_pass(self) -> None:
        title, text = self.message(Linux=self.report(4.0), iOS=None)
        self.assertEqual(title, "❌ Engine speed: 1 of 2 platforms passed")
        self.assertIn("⚠️ **iOS**: the test did not finish", text)


if __name__ == "__main__":
    unittest.main()
