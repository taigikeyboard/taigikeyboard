"""Unit tests for the typing latency budget and its reports."""

from __future__ import annotations

import unittest

import typing_latency
import typing_latency_report

# Round limits of the tests' own: the real ones are measurements.
RESOURCES = {"startup_ms": 200, "cpu_percent": 10, "memory_mb": 50}
ENGINE = typing_latency.Platform(typing_latency.desktop, {"p95": 16, "max": 30}, RESOURCES)
WEB = typing_latency.Platform(typing_latency.web, {"p95": 16, "max": 30}, {**RESOURCES, "memory_mb": 300})
UI = typing_latency.Platform(typing_latency.web_ui, {"p95": 30, "max": 100}, None)


def report(platform: typing_latency.Platform, keys_ms: list[float], group: str = "poj", **resources: float) -> dict:
    one_round = {"groups_us": {group: [key * 1000 for key in keys_ms]}, "startup_us": resources.get("startup_ms", 3) * 1000,
                 "cpu_ms": 0.1 * len(keys_ms), "memory_bytes": resources.get("memory_mb", 40) * 1e6}
    return typing_latency.build_report(platform, "Test", [one_round])


class BudgetTests(unittest.TestCase):
    def failures(self, keys: list[float], **resources: float) -> list[str]:
        return typing_latency_report.over(report(ENGINE, keys, **resources))

    def test_keys_under_the_budget_pass(self) -> None:
        self.assertEqual(self.failures([15.9] * 100), [])

    def test_a_result_on_the_limit_fails(self) -> None:
        self.assertEqual(self.failures([16.0] * 100), ["POJ, 95% of keys: 16.0 ms (limit 16)"])

    def test_one_very_slow_key_fails(self) -> None:
        self.assertEqual(self.failures([1.0] * 99 + [60.0]), ["POJ, slowest key: 60.0 ms (limit 30)"])

    def test_the_ui_has_its_own_budget(self) -> None:
        self.assertEqual(typing_latency_report.over(report(UI, [29.0] * 99 + [99.0])), [])

    def test_startup_and_memory_over_their_limits_fail(self) -> None:
        self.assertEqual(self.failures([1.0] * 100, startup_ms=250, memory_mb=51),
                         ["startup: 250 ms (limit 200)", "memory: 51 MB (limit 50)"])

    def test_rime_itself_has_no_limit(self) -> None:
        rime = report(typing_latency.PLATFORMS["rime"], [999.0] * 100, startup_ms=999)
        self.assertEqual(typing_latency_report.over(rime), [])
        self.assertIn("| POJ | 100 | 999.00 |", typing_latency_report.markdown(rime))

    def test_each_key_keeps_its_fastest_round(self) -> None:
        rounds = [{"groups_us": {"tl": [1000.0, 9000.0]}}, {"groups_us": {"tl": [5000.0, 2000.0]}}]
        self.assertEqual(typing_latency.fastest(rounds), {"tl": [1.0, 2.0]})

    def test_resources_from_the_rounds(self) -> None:
        rounds = [{"startup_us": 6000.0, "groups_us": {"tl": [1000.0, 9000.0]}, "cpu_ms": 4.0, "memory_bytes": 3e7},
                  {"startup_us": 7000.0, "groups_us": {"tl": [3000.0, 2000.0]}, "cpu_ms": 6.0, "memory_bytes": 4e7}]
        # 4 ms over 2 keys, 10 keys a second = 20 ms of every 1,000.
        self.assertEqual(typing_latency.resources(rounds), {"startup_ms": 6.0, "cpu_percent": 2.0, "memory_mb": 40.0})


class DiscordTests(unittest.TestCase):
    def message(self, engine: dict, ui: dict | None = None) -> tuple[str, dict[str, str]]:
        embed = typing_latency_report.discord(engine, ui or {}, "https://example.invalid", "0123456789abcdef")["embeds"][0]
        return embed["title"], {field["name"]: field["value"] for field in embed["fields"]}

    def test_every_platform_passing(self) -> None:
        title, fields = self.message({"Linux": report(ENGINE, [4.0] * 100)}, {"Web": report(UI, [17.5] * 100)})
        self.assertEqual(title, "✅ Typing speed: all passed")
        self.assertEqual(fields["🖼️ Key to screen (ms per key)"], "```\n         95% < 30  max < 100\n✅ Web       17.5       17.5\n```")

    def test_the_number_over_its_limit_is_marked(self) -> None:
        title, fields = self.message({"macOS": report(ENGINE, [4.0] * 100)}, {"macOS": report(UI, [20.0] * 99 + [142.0])})
        self.assertEqual(title, "❌ Typing speed: macOS slower than RIME")
        self.assertIn("✅ macOS", fields["⚙️ Engine (ms per key)"])
        self.assertIn("❌ macOS       20.0     >142.0", fields["🖼️ Key to screen (ms per key)"])

    def test_a_platform_without_a_report_is_not_a_pass(self) -> None:
        title, fields = self.message({"Linux": report(ENGINE, [4.0] * 100), "iOS": None})
        self.assertEqual(title, "❌ Typing speed: no result from iOS")
        self.assertIn("⚠️ iOS no result", " ".join(fields["⚙️ Engine (ms per key)"].split()))

    def test_the_web_memory_limit_stands_apart(self) -> None:
        web = report(WEB, [4.0] * 100, memory_mb=249)
        _, fields = self.message({"Linux": report(ENGINE, [4.0] * 100), "Web": web})
        self.assertEqual([line.strip() for line in fields["💾 Memory (MB)"].splitlines() if "<" in line], ["MB < 50", "MB < 300"])

    def test_no_line_wraps_on_a_phone(self) -> None:
        _, fields = self.message({"Windows": report(ENGINE, [999.0] * 100)}, {"Windows": report(UI, [999.0] * 100)})
        self.assertLessEqual(max(len(line) for text in fields.values() for line in text.splitlines()), 40)


if __name__ == "__main__":
    unittest.main()
