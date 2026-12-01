"""Unit tests for the soak planner and checks: `python3 -m unittest soak_test` in e2e/soak/."""

from __future__ import annotations

import itertools
import json
import random
import re
import tempfile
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
import player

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


    def test_dvorak_and_colemak_match_the_windows_remap(self):
        # trace: windows/.../layout_remap.rs DVORAK: K→T, A→A, G→I; COLEMAK: F→T, D→S, L→I.
        self.assertEqual(keys.physical_keys("tai", "dvorak"), "kag")
        self.assertEqual(keys.physical_keys("tsit", "colemak"), "fdlf")
        self.assertEqual(keys.physical_keys("tai5", "qwerty"), "tai5")
        # trace: Dvorak S sits on US `;`, so Shift+S is Shift+`;` = `:`; Dvorak `:` is Shift+`s` → US Shift+`z`.
        self.assertEqual(keys.physical_keys("S:", "dvorak"), ":Z")

    def test_tps_keys_match_the_desktop_layout(self):
        # The table the desktop core types from: `('<key>', "<glyph>")` rows of tps_layout.rs KEYS.
        source = (REPO_ROOT / "desktop/crates/taigi-desktop-core/src/keys/tps_layout.rs").read_text(encoding="utf-8")
        table = source[source.index("const KEYS"): source.index("];", source.index("const KEYS"))]
        rows = {re.sub(r"\\u\{([0-9a-f]+)\}", lambda m: chr(int(m.group(1), 16)), glyph): key
                for key, glyph in re.findall(r"\('(.)', \"(.+?)\"\)", table)}
        ours = {glyph: key for glyph, key in keys.TPS_KEYS.items() if glyph != "\u0307"}
        self.assertEqual(ours, rows)


class ChecksTest(unittest.TestCase):
    def test_roman_problem_compares_letters_whole_and_marks_in_order(self):
        # trace: Â(5) á(2) à(3) are marked; enn1 and the neutral ah carry no mark (keys.py types none).
        self.assertIsNone(checks.roman_problem("Âng-enn-á khàu--ah", "Ang5-enn1-a2 khau3--ah4", True))
        # Commit as Typed writes POJ with no separators; no syllable split is needed.
        self.assertIsNone(checks.roman_problem("tōalângtehsiomē", "toa7-lang5 teh4 sio1-me7", True))
        self.assertIn("tone 3", checks.roman_problem("á", "a3", True))
        # An untyped tone is the engine's choice: tsng typed bare may come out tsńg.
        self.assertIsNone(checks.roman_problem("i tsńg-kah suí-tang-tang", "i1 tsng1 kah4 sui2-tang1-tang1", True))
        self.assertIsNone(checks.roman_problem("á", "a3", False))
        self.assertIn("letters", checks.roman_problem("tsi", "tsit8", False))

    def test_letters_only_folds_poj_specials(self):
        self.assertEqual(checks.letters_only("o͘-á kōaⁿ"), "ooakoann")
        # trace: NFD puts the grave (230) before U+0358 (232): kò͘ must still read koo, tone 3.
        self.assertEqual(checks.letters_only("ko\u0300\u0358"), "koo")
        self.assertIsNone(checks.roman_problem("ko\u0300\u0358 a\u0301", "koo3 a2", True))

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

    def test_a_tone_digit_after_a_letter_is_a_leak_except_commit_as_typed(self):
        # trace: a pick that strands `nn7` writes the remainder raw; Commit as
        # Typed after an interrupt (`as_typed`) may write the keys with digits;
        # after an interrupt a Telex slot digit may land as text (warn).
        events = [
            {"t": "read", "text": "祝壽nn7beho̍htsitpōo ", "preedit": "", "check": {"kind": "clean"}},
            {"t": "read", "text": "tsia̍h8", "preedit": "", "check": {"kind": "roman", "expected": "tsiah8", "toned": True}},
            {"t": "read", "text": "tsiah8", "preedit": "", "check": {"kind": "clean", "as_typed": True}},
            {"t": "read", "text": "食5", "preedit": "", "check": {"kind": "clean", "interrupted": True}},
            {"t": "read", "text": "食飽", "preedit": "", "check": {"kind": "clean"}},
        ]
        findings, stats = checks.check_reads(events)
        self.assertEqual([(f.severity, f.kind) for f in findings],
                         [("fail", "tone-digit-leak"), ("fail", "tone-digit-leak"), ("warn", "tone-digit-leak")])
        self.assertEqual(stats["passed"], 3)

    def test_roman_and_literal_checks_read_the_typed_system(self):
        # trace: POJ "chi̍t" → TL tsit8; source "tsit8" → canonical ["tsit8"] both.
        events = [
            # trace: POJ chi̍t carries U+030D = tone 8, as typed; `chit` lost the tone.
            {"t": "read", "text": "chi̍t", "preedit": "", "check": {"kind": "roman", "expected": "chit8", "toned": True}},
            {"t": "read", "text": "chit", "preedit": "", "check": {"kind": "roman", "expected": "chit8", "toned": True}},
            # trace: POJ + Telex Commit as Typed may write the marked spelling: the letters match the source's.
            {"t": "read", "text": "tōalângtehsiomē", "preedit": "", "check": {"kind": "literal", "typed": "toawlangdtehsiomew",
                                                                         "expected": "toa7-lang5 teh4 sio1-me7"}},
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


class FakeBackend:
    """A field that composes typed letters and commits them, word by word, on Space."""

    remaps_keyboard_layout = True

    def __init__(self, folder: Path) -> None:
        self.settings_path = folder / "settings.json"
        self.write_settings = player.JsonSettings(self.settings_path).write_values
        self.text, self.preedit, self.typed = "", "", ""

    def state(self) -> dict:
        return {"text": self.text, "preedit": self.preedit, "focused": True}

    def tap(self, wait_s: float, character: str) -> None:
        self.typed += character
        self.preedit += character

    def press(self, name: str, shift: bool) -> None:
        if name == "space" and self.preedit:
            word, _, self.preedit = self.preedit.partition(" ")
            self.text += word

    def clear(self) -> None:
        self.text = ""

    def screenshot(self, path: Path) -> None:
        pass


class PlayerTest(unittest.TestCase):
    def test_dvorak_keys_are_remapped_and_a_read_drains_word_by_word(self):
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder)
            backend = FakeBackend(out)
            played = player.Player(backend, out)
            played.play({"t": "settings", "values": {"inputMode": "tl", "keyboardLayout": "dvorak"}}, {"segment": 0})
            played.play({"t": "text", "keys": "tai gi", "gaps_ms": [0] * 6}, {"segment": 0, "clause": 0, "step": 0})
            # trace: layout_remap.rs DVORAK — t a i sit on US k a g, g on u, i on g; the space stays.
            self.assertEqual(backend.typed, "kag ug")
            played.play({"t": "read", "press": {"name": "space"}, "check": {"kind": "clean"}, "drain": "space"},
                        {"segment": 0, "clause": 0, "step": 1})
            played.events.close()
            read = json.loads((out / "events.jsonl").read_text(encoding="utf-8").splitlines()[-1])
            self.assertEqual((read["text"], read["preedit"], read["drain_presses"]), ("kagug", "", 1))
            self.assertEqual(json.loads(backend.settings_path.read_text())["revision"], 1)

    def test_mode_shortcut_pairs_name_where_each_press_lands(self):
        # trace: desktop-tps-roadmap.md — ToggleTps from TL → TPS → TL; ToggleRomanization
        # from TPS → the romanization other than the last used (TL on a clean install) = POJ → TL.
        self.assertEqual([plan.next_mode("toggleTps", "tl"), plan.next_mode("toggleTps", "tps")], ["tps", "tl"])
        self.assertEqual([plan.next_mode("toggleRomanization", "tps"), plan.next_mode("toggleRomanization", "poj")], ["poj", "tl"])

    def test_chords_follow_the_layout_until_a_shortcut_enters_tps(self):
        with tempfile.TemporaryDirectory() as folder:
            backend = FakeBackend(Path(folder))
            pressed = []
            backend.chord = lambda mods, key: pressed.append(key)
            played = player.Player(backend, Path(folder))
            played.play({"t": "settings", "values": {"inputMode": "tl", "keyboardLayout": "dvorak"}}, {"segment": 0})
            # As plan.py writes a ToggleTps pair: in, then back out.
            played.play({"t": "chord", "mods": ["ctrl", "alt"], "key": "p", "mode_after": "tps"}, {"segment": 0})
            played.play({"t": "chord", "mods": ["ctrl", "alt"], "key": "p", "mode_after": "tl"}, {"segment": 0})
            # trace: Dvorak p sits on US r; the second press happens under TPS, which reads QWERTY.
            self.assertEqual(pressed, ["r", "p"])
            played.events.close()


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
        self.assertEqual(plan.chord_value("cas", "r", plan.FAMILIES["linux"]), "cas|0072")
        self.assertEqual(plan.chord_value("cas", "r", plan.FAMILIES["macos"]), "cos|0072")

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

    @unittest.skipUnless(HAS_NODE and HAS_CORPUS, "needs node and corpus/taigi-typing")
    def test_interrupted_reads_and_their_commit_as_typed_are_marked(self):
        built = plan.build("windows", 10, 5)
        # TPS Commit as Typed writes glyphs only, so it stays digit-checked.
        clauses = [clause for segment in built["segments"] for clause in segment["clauses"]
                   if segment["combo"].get("inputMode") != "tps"]
        marks = ("app-switch", "ime-switch", "caret-move", "live-settings", "shortcut-", "capslock")
        interrupted = [c for c in clauses if "abandon" not in c["edges"]
                       and any(e.startswith(marks) for e in c["edges"])]
        self.assertTrue(interrupted)
        for clause in interrupted:
            read = clause["steps"][-1]
            self.assertTrue(read["check"].get("interrupted"), clause["edges"])
            if read.get("press") == {"name": "enter", "shift": True} and read["check"]["kind"] == "clean":
                self.assertTrue(read["check"].get("as_typed"), clause["edges"])

    def test_agent_segments_get_the_shipped_shortcuts_they_leave_out(self):
        tab = {"t": "settings", "values": {"inputMode": "tl", "composingShortcut.nextCandidate": "c|006E"}}
        segment = {"name": "probe", "settings": [tab], "clauses": []}
        values = plan.with_shipped_shortcuts(segment, plan.FAMILIES["windows"])["settings"][0]["values"]
        self.assertEqual(values["composingShortcut.nextCandidate"], "c|006E")
        self.assertIsNone(values["composingShortcut.previousCandidate"])
        self.assertIsNone(values["globalShortcut.toggleTps"])
        self.assertEqual(values["inputMode"], "tl")
        # macOS global chords never take an outside write, so none is written;
        # a segment without a settings step gets one.
        empty = plan.with_shipped_shortcuts({"settings": [], "clauses": []}, plan.FAMILIES["macos"])
        self.assertEqual(empty["settings"], [{"t": "settings", "values": {
            "composingShortcut.nextCandidate": None, "composingShortcut.previousCandidate": None}}])
        self.assertEqual(segment["settings"][0], tab, "the agent's segment is not mutated")


class CorpusTest(unittest.TestCase):
    def test_ascii_poj_nasal_becomes_the_superscript_n(self):
        # trace: nmtl_dadwt.jsonl `seN` / `koh-iuN7` → `seⁿ` / `koh-iuⁿ7`; `hoNh` → `hoⁿh`;
        # word-initial `Ng` / `Nai` and all-caps `TIUN` untouched.
        self.assertEqual(corpus.ASCII_POJ_NASAL.sub("ⁿ", "u7 seN si2 koh-iuN7 hoNh"), "u7 seⁿ si2 koh-iuⁿ7 hoⁿh")
        self.assertEqual(corpus.ASCII_POJ_NASAL.sub("ⁿ", "Ng5 hoaN-hiN Nai TIUN"), "Ng5 hoaⁿ-hiⁿ Nai TIUN")


if __name__ == "__main__":
    unittest.main()
