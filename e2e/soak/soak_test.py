"""Unit tests for the soak planner and checks: `python3 -m unittest soak_test` in e2e/soak/."""

from __future__ import annotations

import itertools
import random
import re
import shutil
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import checks
import corpus
import fetch
import keys
import plan

REPO_ROOT = Path(__file__).resolve().parents[2]

HAS_NODE = shutil.which("node") is not None
HAS_CORPUS = (corpus.TYPING_DIR / "exampleSentences.js").exists()


class KeysTest(unittest.TestCase):
    def test_standard_types_digits_except_tones_one_and_four(self):
        # trace: convert.mjs gives "tsit8 sin1-khu1 kah4"; 1 / 4 stay unmarked.
        self.assertEqual(keys.roman_chunks("tsit8 sin1-khu1 kah4", "standard", True), ["tsit8", "sin", "khu", "kah"])

    def test_telex_letters_follow_the_kahiok_table(self):
        # trace: tone_input_scheme.rs `x v y d z w q` for 1/4 2/8 3 5 6 7 9.
        self.assertEqual(keys.roman_chunks("tai5 gi2 tsit8 khi3 a7 e6 o9", "telex", True),
                         ["taid", "giv", "tsitv", "khiy", "aw", "ez", "oq"])

    def test_neutral_tone_is_two_hyphens_and_no_tone(self):
        # trace: e2e/scenarios/s69-khi-ah.json types `khi--ah`.
        self.assertEqual(keys.roman_chunks("khi3--ah4", "standard", True), ["khi3", "--ah"])

    def test_toneless_drops_every_tone(self):
        self.assertEqual(keys.roman_chunks("Ang5-enn1-a2", "standard", False), ["ang", "enn", "a"])

    def test_tps_keys_close_unmarked_syllables_with_space(self):
        # trace: tps_layout.rs ㄉ=2 ㄞ=9 ˊ=6 (tone 5); ㄍ=e ㄧ=u ㄣ=p, tone 1 unmarked → Space.
        self.assertEqual(keys.tps_chunks("ㄉㄞˊ ㄍㄧㄣ"), ["296", "eup "])

    def test_tps_tone_eight_dot_maps_to_its_key(self):
        # trace: converter writes ㆵ + U+0307 for tsit8; the layout's `7` types U+02D9, the
        # display (and Commit as Typed) shows U+0307 over the coda (tps.rs TPS_NEUTRAL_MARK).
        self.assertEqual(keys.tps_chunks("ㄐㄧㆵ̇"), ["rug7"])
        self.assertEqual(keys.tps_glyphs("ㄐㄧㆵ̇ ㄒㄧㄣ"), "ㄐㄧㆵ̇ㄒㄧㄣ")

    def test_tps_neutral_tone_is_untypeable(self):
        with self.assertRaises(keys.Untypeable):
            keys.tps_chunks("ㄑㄧㄥ ˙ㄌㄚㆷ")


    def test_tps_keys_match_the_desktop_layout(self):
        # The table the desktop core types from: `('<key>', "<glyph>")` rows of tps_layout.rs KEYS.
        source = (REPO_ROOT / "desktop/crates/taigi-desktop-core/src/keys/tps_layout.rs").read_text(encoding="utf-8")
        table = source[source.index("const KEYS"): source.index("];", source.index("const KEYS"))]
        rows = {re.sub(r"\\u\{([0-9a-f]+)\}", lambda m: chr(int(m.group(1), 16)), glyph): key
                for key, glyph in re.findall(r"\('(.)', \"(.+?)\"\)", table)}
        ours = {glyph: key for glyph, key in keys.TPS_KEYS.items() if glyph != "\u0307"}
        self.assertEqual(ours, rows)


class ChecksTest(unittest.TestCase):
    def test_roman_problem_compares_letters_whole_and_only_typed_tones(self):
        # trace: tones 1 / 4 and neutral are never typed (keys.py), so only a2 / khau3 are compared.
        self.assertIsNone(checks.roman_problem("Ang5-enn1-a2 khau3--ah1", "ang5-enn a2 khau3--ah4", True))
        # The engine's split (tian) may differ from the source's (ti-an): letters still match.
        self.assertIsNone(checks.roman_problem("tian5", "ti7-an5", True))
        self.assertIn("tone 2", checks.roman_problem("a3", "a2", True))
        self.assertIsNone(checks.roman_problem("a3", "a2", False))
        self.assertIn("letters", checks.roman_problem("tsi", "tsit8", False))

    def test_letters_only_folds_poj_specials(self):
        self.assertEqual(checks.letters_only("o͘-á kōaⁿ"), "ooakoann")

    def test_doubled_commit(self):
        self.assertTrue(checks.is_doubled("台語台語"))
        self.assertFalse(checks.is_doubled("台語"))
        reduplicated = [{"t": "read", "text": "看覓看覓", "preedit": "", "check": {"kind": "hanji", "may_double": True}}]
        self.assertEqual(checks.check_reads(reduplicated)[0], [])

    def test_cancel_and_stuck_preedit(self):
        events = [
            {"t": "read", "text": "", "preedit": "", "check": {"kind": "empty"}},
            {"t": "read", "text": "tai", "preedit": "", "check": {"kind": "empty"}},
            {"t": "read", "text": "", "preedit": "tai", "check": {"kind": "clean"}},
            {"t": "read", "text": "台語", "preedit": "", "latency_ms": 900, "check": {"kind": "hanji"}},
        ]
        findings, stats = checks.check_reads(events)
        self.assertEqual([(f.severity, f.kind) for f in findings],
                         [("fail", "cancel-wrote-text"), ("fail", "stuck-preedit"), ("warn", "slow-commit")])
        self.assertEqual(stats["passed"], 2)

    @unittest.skipUnless(HAS_NODE, "needs node for convert.mjs")
    def test_roman_check_compares_through_the_converter(self):
        # trace: POJ "chi̍t" → TL tsit8; source "tsit8" → canonical ["tsit8"] both.
        events = [
            {"t": "read", "text": "chi̍t", "preedit": "", "check": {"kind": "roman", "system": "poj", "expected_tl": "tsit8", "toned": True}},
            {"t": "read", "text": "chit", "preedit": "", "check": {"kind": "roman", "system": "poj", "expected_tl": "tsit8", "toned": True}},
            # trace: POJ + Telex Commit as Typed of `chitv` may write the marked "chi̍t": letters match via TL.
            {"t": "read", "text": "chi̍t", "preedit": "", "check": {"kind": "literal", "system": "poj", "typed": "chitv",
                                                               "expected_tl": "tsit8"}},
        ]
        findings, _ = checks.check_reads(events)
        self.assertEqual([f.kind for f in findings], ["roman-mismatch"])

    def test_process_restart_is_a_failure(self):
        samples = [{"time": float(t), "phase": "typing", "process": "fcitx5", "pid": pid, "cpu_pct": 1.0, "rss_kb": 1000}
                   for t, pid in ((0, "10"), (2, "10"), (4, "11"))]
        findings, summary = checks.check_samples(samples)
        self.assertEqual([f.kind for f in findings], ["process-restarted"])
        self.assertEqual(summary["fcitx5"]["pids"], ["10", "11"])
        both_alive = [{**row, "pid": pid} for row in samples for pid in ("10", "12")]
        self.assertEqual(checks.check_samples(both_alive)[0], [])


class FetchTest(unittest.TestCase):
    def test_release_asset_names_match_the_release_scripts(self):
        # trace: tools/release/lib/desktop-release.sh names every staged installer.
        source = (REPO_ROOT / "tools/release/lib/desktop-release.sh").read_text(encoding="utf-8")
        for pattern in fetch.RELEASE_ASSETS.values():
            self.assertIn(pattern.replace("{v}", "$SHORT_VERSION").replace("_$SHORT_VERSION_", "_${SHORT_VERSION}_"), source)


class PlanTest(unittest.TestCase):
    def test_pairwise_covers_every_pair(self):
        axes = dict(plan.AXES)
        rows = plan.pairwise(axes, random.Random(3))
        for a, b in itertools.combinations(axes, 2):
            seen = {(row[a], row[b]) for row in rows}
            self.assertEqual(seen, set(itertools.product(axes[a], axes[b])), f"{a} × {b}")

    def test_chord_value_uses_each_platforms_modifier_letters(self):
        # trace: chord.rs modifier_letters — Windows / Linux w c a s, macOS d c o s; `r` = U+0072.
        self.assertEqual(plan.chord_value("cas", "r", "linux"), "cas|0072")
        self.assertEqual(plan.chord_value("cas", "r", "macos"), "cos|0072")

    @unittest.skipUnless(HAS_NODE and HAS_CORPUS, "needs node and corpus/taigi-typing")
    def test_same_seed_same_plan_and_linux_never_sets_keyboard_layout(self):
        first, second = plan.build("linux-gnome-ibus", 2, 11), plan.build("linux-gnome-ibus", 2, 11)
        self.assertEqual(first, second)
        for segment in first["segments"]:
            self.assertNotIn("keyboardLayout", segment["settings"][0]["values"])
            for clause in segment["clauses"]:
                self.assertEqual(clause["steps"][-1]["t"], "read")

    @unittest.skipUnless(HAS_NODE and HAS_CORPUS, "needs node and corpus/taigi-typing")
    def test_agent_segments_land_in_the_first_half_and_targets_differ(self):
        extra = {"name": "probe", "settings": [], "clauses": [{"steps": [{"t": "read", "check": {"kind": "clean"}}]}]}
        built = plan.build("linux-gnome-ibus", 2, 11, [extra])
        names = [s["combo"].get("extra") for s in built["segments"]]
        self.assertLessEqual(names.index("probe"), len(names) // 2)
        self.assertEqual([s["id"] for s in built["segments"]], list(range(len(names))))
        other = plan.build("linux-kde-fcitx5", 2, 11)
        self.assertNotEqual(built["profile"], other["profile"])


if __name__ == "__main__":
    unittest.main()
