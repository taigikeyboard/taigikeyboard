"""Unit tests for the typing latency budget and its reports."""

from __future__ import annotations

import unittest

import typing_latency
import typing_latency_report

# Round limits of the tests' own: the real ones are measurements.
RESOURCES = {"startup_ms": 200, "cpu_percent": 10, "memory_mb": 50}
ENGINE = typing_latency.Platform(typing_latency.desktop, {"p95": 16, "max": 30}, RESOURCES)
WEB = typing_latency.PLATFORMS["web"]
UI = typing_latency.Platform(typing_latency.macos_ui, {"p95": 30, "max": 100}, None)


def report(platform: typing_latency.Platform, keys_ms: list[float], group: str = "poj", **resources: float) -> dict:
    one_round = {"groups_us": {group: [key * 1000 for key in keys_ms]}, "startup_us": resources.get("startup_ms", 3) * 1000,
                 "cpu_ms": 0.1 * len(keys_ms), "memory_bytes": resources.get("memory_mb", 40) * 1e6}
    return typing_latency.build_report(platform, "Test", [one_round])


class BudgetTests(unittest.TestCase):
    def over(self, keys: list[float], **resources: float) -> bool:
        return typing_latency_report.over(report(ENGINE, keys, **resources))

    def test_keys_under_the_budget_pass(self) -> None:
        self.assertFalse(self.over([15.9] * 100))

    def test_the_error_of_the_measurement_is_normal(self) -> None:
        # 20% over 16 ms is 19.2.
        self.assertFalse(self.over([19.1] * 100))
        self.assertTrue(self.over([19.3] * 100))

    def test_one_very_slow_key_fails(self) -> None:
        self.assertTrue(self.over([1.0] * 99 + [60.0]))

    def test_the_ui_has_its_own_budget(self) -> None:
        self.assertFalse(typing_latency_report.over(report(UI, [29.0] * 99 + [99.0])))

    def test_startup_and_memory_over_their_limits_fail(self) -> None:
        self.assertTrue(self.over([1.0] * 100, startup_ms=250))
        # Memory has no error to allow for.
        self.assertTrue(self.over([1.0] * 100, memory_mb=51))

    def test_rime_the_web_and_the_ios_keyboard_have_no_limit(self) -> None:
        for platform in ("rime", "rime-ui", "web", "web-ui", "ios-ui"):
            measured = report(typing_latency.PLATFORMS[platform], [999.0] * 100, startup_ms=999)
            self.assertFalse(typing_latency_report.over(measured))
            self.assertIn("|  | POJ | 100 | 999.00 | 999.00 |", typing_latency_report.markdown(measured))
            if platform in ("rime", "web"):
                self.assertIn("- startup: 999 ms (", typing_latency_report.markdown(measured))

    def test_the_summary_marks_the_number_over_its_limit(self) -> None:
        text = typing_latency_report.markdown(report(ENGINE, [1.0] * 99 + [60.0], startup_ms=250))
        self.assertTrue(text.startswith("### Performance report: Test, engine\n"))
        self.assertIn("| 🟡 | POJ | 100 | 1.00 | 1.00 | 1.00 | >60.00 |", text)
        self.assertIn("- 🟡 startup: >250 ms, limit 200", text)
        self.assertIn("- 🟢 memory: 40 MB, limit 50", text)

    def test_each_key_keeps_its_fastest_round(self) -> None:
        rounds = [{"groups_us": {"tl": [1000.0, 9000.0]}}, {"groups_us": {"tl": [5000.0, 2000.0]}}]
        self.assertEqual(typing_latency.fastest(rounds), {"tl": [1.0, 2.0]})

    def test_resources_from_the_rounds(self) -> None:
        rounds = [{"startup_us": 6000.0, "groups_us": {"tl": [1000.0, 9000.0]}, "cpu_ms": 4.0, "memory_bytes": 3e7},
                  {"startup_us": 7000.0, "groups_us": {"tl": [3000.0, 2000.0]}, "cpu_ms": 6.0, "memory_bytes": 4e7}]
        # 4 ms over 2 keys, 10 keys a second = 20 ms of every 1,000.
        self.assertEqual(typing_latency.resources(rounds), {"startup_ms": 6.0, "cpu_percent": 2.0, "memory_mb": 40.0})


class DiscordTests(unittest.TestCase):
    def message(self, engine: dict, ui: dict | None = None) -> dict[str, str]:
        embed = typing_latency_report.discord(engine, ui or {}, "https://example.invalid")["embeds"][0]
        # A report, not an alarm: neither depends on the result.
        self.assertEqual((embed["title"], embed["color"]), ("Performance report", typing_latency_report.GRAY))
        return {field["name"]: field["value"] for field in embed["fields"]}

    def test_a_platform_under_its_limits(self) -> None:
        fields = self.message({"Linux": report(ENGINE, [4.0] * 100)}, {"macOS": report(UI, [17.5] * 100)})
        self.assertEqual(fields["🖼️ Key-to-screen latency (ms per key)"], "```\n           95% < 30  max < 100\n🟢 macOS       17.5       17.5\n```")

    def test_the_number_over_its_limit_is_marked(self) -> None:
        fields = self.message({"macOS": report(ENGINE, [4.0] * 100)}, {"macOS": report(UI, [20.0] * 99 + [142.0])})
        self.assertIn("🟢 macOS", fields["⚙️ Engine latency (ms per key)"])
        self.assertIn("🟡 macOS       20.0     >142.0", fields["🖼️ Key-to-screen latency (ms per key)"])

    def test_a_platform_without_a_report_is_named(self) -> None:
        fields = self.message({"Linux": report(ENGINE, [4.0] * 100), "iOS": None})
        self.assertIn("⚪ iOS no result", " ".join(fields["⚙️ Engine latency (ms per key)"].split()))

    def test_the_web_stands_apart_without_limits(self) -> None:
        fields = self.message({"Linux": report(ENGINE, [4.0] * 100), "Web": report(WEB, [99.0] * 100, memory_mb=137)})
        self.assertEqual(fields["💾 Memory (MB)"], "```\n            MB < 50\n🟢 Linux         40\n\n                 MB\n   Web          137\n```")

    def test_no_line_wraps_on_a_phone(self) -> None:
        fields = self.message({"Windows": report(ENGINE, [999.0] * 100)}, {"Windows": report(UI, [999.0] * 100)})
        self.assertLessEqual(max(len(line) for text in fields.values() for line in text.splitlines()), 40)


if __name__ == "__main__":
    unittest.main()
