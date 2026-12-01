"""Builds a soak plan: a seeded, platform-neutral list of segments, each a
settings change followed by randomly drawn clauses typed the way a person
types them — typos fixed with Backspace, candidates browsed and picked,
compositions interrupted, settings flipped mid-word.

  python3 e2e/soak/plan.py --platform linux-gnome-ibus --minutes 30 --seed 7 --out plan.json

The driver plays the steps in order until its clock runs out, so a plan
holds more than the run will use. The pairwise settings combinations are
shuffled, with random ones slipped between them, and the behaviour rates are
drawn per run (PROFILE_RANGES): the same seed replays a run, a new seed
changes its order and habits.

Step vocabulary (every driver implements all of it; `docs` = SKILL.md):
  {"t": "settings", "values": {key: value | null}}   the input method's settings (null = remove = default)
  {"t": "text", "keys": "...", "gaps_ms": [...]}  US-position characters (uppercase = Shift), each
                                       after its wait
  {"t": "key", "name": "enter|space|backspace|escape|tab|up|down|left|right|home|end|capslock", "shift": bool}
  {"t": "chord", "mods": ["ctrl", "alt", "shift", "cmd"], "key": "r", "mode_after": "tps", "positional": true}
                                       `mode_after` (optional): the input mode a mode shortcut leaves;
                                       `positional: false`: a key-code chord no keyboard layout moves
  {"t": "pause", "ms": 4000}
  {"t": "away", "kind": "app|ime"}     focus another window / input method, then come back
  {"t": "window", "at": "center|bottom|right"}
  {"t": "read", "press": {"name", "shift"}, "check": {...}, "drain": "space|enter", "then": "enter"}
                                       screenshot (the composition and its window), press `press`
                                       (timed: key → first change), press `drain` while a
                                       composition is left (continuous input commits one word per
                                       confirm), press `then` once, then read the field (text +
                                       preedit), check, clear it
"""

from __future__ import annotations

import argparse
import itertools
import json
import math
import random
import sys
import zlib
from dataclasses import asdict, dataclass
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import corpus  # noqa: E402
import keys  # noqa: E402

PLAN_VERSION = 1

# Setting axes. Values are desktop settings.json spellings
# (desktop/crates/taigi-desktop-core/src/settings/keys.rs, choices.rs).
AXES = {
    "inputMode": ["tl", "poj", "tps"],
    "toneInputScheme": ["standard", "telex"],
    "tones": ["toned", "toneless"],
    "output": ["hanji", "roman", "hanlo"],
    "candidateLayout": ["vertical", "horizontal", "expandable", "verticalExpandable"],
    "candidateColorTheme": ["default", "sakura", "gold", "seaBreeze", "jade", "wisteria", "catppuccin", "custom"],
    "keyboardLayout": ["qwerty", "dvorak", "colemak"],
    "shortcuts": ["shipped", "remapped"],
}
# Remapped shortcut rows: Ctrl+N / Ctrl+P step the list, Ctrl+Alt+Shift+R / Y
# switch romanization / TPS — chords no desktop environment of ours binds.
REMAPPED_COMPOSING = {"nextCandidate": ("c", "n"), "previousCandidate": ("c", "p")}
REMAPPED_GLOBAL = {"toggleRomanization": ("cas", "r"), "toggleTps": ("cas", "y")}
SHIPPED_GLOBAL = {"toggleRomanization": ("ca", "c"), "toggleTps": ("ca", "p")}


@dataclass(frozen=True)
class Family:
    """What one desktop platform's input method reads, as far as a plan cares."""

    # Setting axes it has no setting for.
    skipped_axes: frozenset[str]
    # keys/chord.rs modifier_letters, in win/cmd, ctrl, alt, shift order.
    chord_letters: str
    # The shipped mode-shortcut chords, as (modifier letters in `wcas` order, key).
    shipped_global: dict
    # Whether a global chord written from outside the input method takes effect.
    global_remappable: bool
    # Whether a global chord sits at a layout position (moved by Dvorak / Colemak) or a key code.
    global_positional: bool
    # Whether a posted Caps Lock key toggles the lock.
    caps_lock: bool


FAMILIES = {
    # Linux follows the session's XKB layout and never reads keyboardLayout (settings/keys.rs KEYBOARD_LAYOUT).
    "linux": Family(frozenset({"keyboardLayout"}), "wcas", SHIPPED_GLOBAL, True, True, True),
    "windows": Family(frozenset(), "wcas", SHIPPED_GLOBAL, True, True, True),
    # macOS: no candidate color theme in SettingsStore; ⌃⌘C / ⌃⌘P shipped (ShortcutActions.swift) and
    # kept in the KeyboardShortcuts library, which never sees an outside write, as Carbon hotkeys
    # registered by key code; a posted Caps Lock key does not toggle the lock.
    "macos": Family(frozenset({"candidateColorTheme"}), "dcos",
                    {"toggleRomanization": ("cw", "c"), "toggleTps": ("cw", "p")}, False, False, False),
}
# Standard picks with these letters, Telex with the digits (keys/slot_key_set.rs BARE_KEY_ROW).
BARE_KEY_ROW = ["q", "w", "d", "f", "z", "x", "v", "y", ";"]
# Keys beside each letter on a US keyboard, for a realistic typo.
NEIGHBOURS = {
    "a": "qsz", "b": "vghn", "c": "xdfv", "d": "serfcx", "e": "wsdr", "f": "drtgvc", "g": "ftyhbv",
    "h": "gyujnb", "i": "ujko", "j": "huikmn", "k": "jiolm", "l": "kop", "m": "njk", "n": "bhjm",
    "o": "iklp", "p": "ol", "q": "wa", "r": "edft", "s": "awedxz", "t": "rfgy", "u": "yhji",
    "v": "cfgb", "w": "qase", "x": "zsdc", "y": "tghu", "z": "asx",
}
# The exact-checked pools (article, sentence) get most of the draws.
POOL_WEIGHTS = {"article": 0.35, "corpus": 0.3, "sentence": 0.35}
# Pairwise segments stay short so a run covers every pair early; the
# random ones after them run longer.
PAIRWISE_CLAUSES, RANDOM_CLAUSES = (3, 6), (5, 15)
# A 30-minute plan types a few hundred clauses; a thousand per pool leaves room.
CANDIDATE_SAMPLE = 1000
# How often each behaviour happens: drawn once per run inside these ranges,
# so no two runs type with the same habits (USER 2026-12-01: more randomness).
PROFILE_RANGES = {
    "neighbours": (0.15, 0.35),  # a clause brings the next one or two along
    "burst": (0.05, 0.25),  # a clause typed at burst speed
    "typo": (0.04, 0.12),  # per syllable: wrong neighbour key, fixed
    "redo": (0.02, 0.06),  # per syllable: typed, deleted, retyped
    "pause": (0.01, 0.04),  # per syllable: a 3–10 s pause
    "literal": (0.05, 0.15),  # Commit as Typed
    "browse": (0.10, 0.30),  # browse the list / pick a slot
    "double_enter": (0.02, 0.08),
    "abandon": (0.04, 0.12),  # half a clause, then Escape
    "interrupt": (0.08, 0.18),  # app / IME switch, caret, settings, shortcut mid-composition
    "capslock": (0.01, 0.05),
    "long": (0.03, 0.08),  # 3–4 clauses without a commit
    "random_segment": (0.1, 0.3),  # a random combination slipped between pairwise ones
}
# Key pacing: a person's gaps are log-normal around 130 ms; a burst types every 20 ms.
HUMAN_GAP_MEDIAN_MS, HUMAN_GAP_SIGMA, HUMAN_GAP_RANGE_MS = 130, 0.5, (40, 600)
BURST_GAP_MS = 20
# Seconds a step takes on average, to size the plan (the driver stops at its deadline).
KEY_SECONDS, READ_SECONDS = 0.18, 1.2


def platform_family(platform: str) -> str:
    return platform.split("-")[0]


def pairwise(axes: dict[str, list[str]], rng: random.Random) -> list[dict[str, str]]:
    """Greedy all-pairs: rows until every pair of values of every two axes appears."""
    names = list(axes)
    uncovered = {
        (a, va, b, vb)
        for a, b in itertools.combinations(names, 2)
        for va in axes[a]
        for vb in axes[b]
    }
    rows = []
    while uncovered:
        best, best_gain = None, -1
        open_pairs = sorted(uncovered)
        for _ in range(60):
            row = {name: rng.choice(axes[name]) for name in names}
            # Seed the row with one uncovered pair so every round makes progress.
            a, va, b, vb = rng.choice(open_pairs)
            row[a], row[b] = va, vb
            gain = sum((x, row[x], y, row[y]) in uncovered for x, y in itertools.combinations(names, 2))
            if gain > best_gain:
                best, best_gain = row, gain
        rows.append(best)
        uncovered -= {(x, best[x], y, best[y]) for x, y in itertools.combinations(names, 2)}
    return rows


def next_mode(action: str, mode: str) -> str:
    """Where a mode shortcut leaves `mode` (desktop-tps-roadmap.md: ToggleTps
    enters or leaves TPS; ToggleRomanization swaps TL / POJ, and from TPS goes
    to the romanization other than the last one used — `lastRomanizationMode`,
    TL on a clean install, so POJ)."""
    if action == "toggleTps":
        return "tl" if mode == "tps" else "tps"
    return "tl" if mode == "poj" else "poj"


def random_color(rng: random.Random) -> str:
    return f"#{rng.randrange(0x1000000):06X}"


def chord_value(letters: str, key: str, family: Family) -> str:
    """keys/chord.rs raw_value: modifier letters | the key's hex scalar."""
    mapped = "".join(family.chord_letters["wcas".index(letter)] for letter in letters)
    return f"{mapped}|{ord(key):04X}"


def settings_for(combo: dict[str, str], family: Family, rng: random.Random) -> dict:
    values: dict = {
        "inputMode": combo["inputMode"],
        "toneInputScheme": combo["toneInputScheme"],
        "candidateLayout": combo["candidateLayout"],
        # Hanji and Han-Lo lead with Hanji; romanization output leads with romanization.
        "isTranslateSwapped": combo["output"] != "roman",
        "hanLoMixedEnabled": combo["output"] == "hanlo",
    }
    # The axes the family skips are not in the combo, so neither is their setting.
    for axis in ("keyboardLayout", "candidateColorTheme"):
        if axis in combo:
            values[axis] = combo[axis]
    if combo.get("candidateColorTheme") == "custom":
        for key in ("candidateTextColor", "candidateSelectedTextColor", "candidateBackgroundColor", "candidateSelectedBackgroundColor"):
            values[key] = random_color(rng)
    values |= shipped_shortcuts(family)
    if combo["shortcuts"] == "remapped":
        for action, (letters, key) in REMAPPED_COMPOSING.items():
            values[f"composingShortcut.{action}"] = chord_value(letters, key, family)
        if family.global_remappable:
            for action, (letters, key) in REMAPPED_GLOBAL.items():
                values[f"globalShortcut.{action}"] = chord_value(letters, key, family)
    return values


def shipped_shortcuts(family: Family) -> dict:
    """Every shortcut a plan may remap, at null = removed = the shipped chord."""
    names = [f"composingShortcut.{action}" for action in REMAPPED_COMPOSING]
    if family.global_remappable:
        names += [f"globalShortcut.{action}" for action in REMAPPED_GLOBAL]
    return dict.fromkeys(names)


class Planner:
    def __init__(self, platform: str, seed: int) -> None:
        self.family = FAMILIES[platform_family(platform)]
        # Each target draws from its own stream, so targets run in different orders.
        self.rng = random.Random(seed ^ zlib.crc32(platform.encode()))
        self.profile = {name: round(self.rng.uniform(*span), 3) for name, span in PROFILE_RANGES.items()}
        pools = corpus.load_pools(self.rng)
        self.pool_sizes = {name: len(pool) for name, pool in pools.items()}
        # Sample candidates per pool, keeping each sample in source order so a
        # neighbour can follow, and convert them all in one converter call.
        chosen: dict[str, list[corpus.Clause]] = {}
        for name in POOL_WEIGHTS:
            pool = pools[name]
            if not pool:
                continue
            picked = sorted(self.rng.sample(range(len(pool)), min(CANDIDATE_SAMPLE, len(pool))))
            # Keep runs of neighbours: each sampled index brings the next two along.
            chosen[name] = [pool[j] for j in sorted({j for i in picked for j in (i, i + 1, i + 2) if j < len(pool)})]
        flat = [clause for clauses in chosen.values() for clause in clauses]
        converted = iter(keys.convert([(c.romanization, c.system) for c in flat]))
        self.samples = {name: [(clause, next(converted)) for clause in clauses] for name, clauses in chosen.items()}

    # --- clause drawing ---

    def draw(self) -> list[tuple[corpus.Clause, dict]]:
        """One clause, sometimes with its next one or two from the same document."""
        names = list(self.samples)
        weights = [POOL_WEIGHTS[name] for name in names]
        pool = self.samples[self.rng.choices(names, weights)[0]]
        index = self.rng.randrange(len(pool))
        run = [pool[index]]
        if self.rng.random() < self.profile["neighbours"]:
            document = pool[index][0].source.rsplit(":", 1)[0]
            for clause, converted in pool[index + 1: index + 1 + self.rng.randint(1, 2)]:
                if clause.source.rsplit(":", 1)[0] == document:
                    run.append((clause, converted))
        return run

    # --- one clause → steps ---

    def text(self, characters: str, pace: str) -> dict:
        """A text step with the wait before each key, so every driver types
        at the same rhythm: log-normal around 130 ms, or 20 ms in a burst."""
        if pace == "burst":
            gaps = [BURST_GAP_MS] * len(characters)
        else:
            low, high = HUMAN_GAP_RANGE_MS
            gaps = [round(min(high, max(low, HUMAN_GAP_MEDIAN_MS * math.exp(self.rng.gauss(0, HUMAN_GAP_SIGMA)))))
                    for _ in characters]
        return {"t": "text", "keys": characters, "gaps_ms": gaps}

    @staticmethod
    def spelling(converted: dict, mode: str) -> str:
        """The clause in the typed romanization, digit tones (convert.mjs)."""
        return converted["poj_num"] if mode == "poj" else converted["tl_num"]

    def chunks(self, converted: dict, combo: dict) -> list[str]:
        if combo["inputMode"] == "tps":
            return keys.tps_chunks(converted["tps"])
        return keys.roman_chunks(self.spelling(converted, combo["inputMode"]), combo["toneInputScheme"],
                                 combo["tones"] == "toned")

    def typed(self, chunks: list[str], combo: dict, edges: list[str]) -> list[dict]:
        """The text steps for `chunks`, with typos, redone syllables and pauses."""
        pace = "burst" if self.rng.random() < self.profile["burst"] else "human"
        steps: list[dict] = []
        for chunk in chunks:
            roll = self.rng.random()
            # A wrong key must stay a plain letter: under Standard the slot
            # keys pick a candidate, under Telex the tone keys write a tone.
            reserved = set(BARE_KEY_ROW) if combo["toneInputScheme"] == "standard" else keys.TELEX_KEYS
            letters = [i for i, c in enumerate(chunk) if set(NEIGHBOURS.get(c, "")) - reserved]
            if roll < self.profile["typo"] and letters and combo["inputMode"] != "tps":
                # Wrong neighbour key mid-syllable, noticed, deleted, retyped.
                at = self.rng.choice(letters)
                wrong = self.rng.choice(sorted(set(NEIGHBOURS[chunk[at]]) - reserved))
                steps += [self.text(chunk[:at] + wrong, pace),
                          {"t": "key", "name": "backspace"},
                          self.text(chunk[at:], pace)]
                edges.append("typo")
            elif roll < self.profile["typo"] + self.profile["redo"]:
                # Whole syllable typed, deleted, retyped.
                steps += [self.text(chunk, pace)]
                steps += [{"t": "key", "name": "backspace"}] * len(chunk)
                steps += [self.text(chunk, pace)]
                edges.append("redo-syllable")
            else:
                steps.append(self.text(chunk, pace))
            if self.rng.random() < self.profile["pause"]:
                steps.append({"t": "pause", "ms": self.rng.randint(3000, 10000)})
                edges.append("pause")
        return steps

    def interrupt(self, combo: dict, edges: list[str]) -> list[dict]:
        """Something that happens to an open composition before it is committed."""
        remapped = combo["shortcuts"] == "remapped" and self.family.global_remappable
        global_chords = REMAPPED_GLOBAL if remapped else self.family.shipped_global
        options = [
            ("app-switch", [{"t": "away", "kind": "app"}]),
            ("ime-switch", [{"t": "away", "kind": "ime"}]),
            ("caret-move", [{"t": "key", "name": "left"}, {"t": "key", "name": "left"}, {"t": "key", "name": "end"}]),
            ("live-settings", [{"t": "settings", "values": {
                axis: self.rng.choice(AXES[axis]) for axis in ("candidateLayout", "candidateColorTheme")
                if axis not in self.family.skipped_axes}}]),
        ]
        for action in ("toggleRomanization", "toggleTps"):
            letters, key = global_chords[action]
            mods = [{"w": "cmd", "c": "ctrl", "a": "alt", "s": "shift"}[m] for m in letters]
            # Pressed twice: the mode goes there and back, so the rest of the
            # segment still types in its own mode.
            # The mode each press leaves (settings/engine_settings.rs next_input_mode):
            # ToggleTps enters or leaves TPS; ToggleRomanization always lands on a
            # romanization, so from TPS the second press only swaps TL / POJ and the
            # segment's mode is written back after. `mode_after` lets the player stop
            # the keyboard-layout remap under TPS.
            first = next_mode(action, combo["inputMode"])
            second = next_mode(action, first)
            # `positional: false` = a key-code chord, pressed at its US key whatever the layout.
            chords = [{"t": "chord", "mods": mods, "key": key, "mode_after": mode,
                       "positional": self.family.global_positional} for mode in (first, second)]
            back = {"t": "settings", "values": {"inputMode": combo["inputMode"]}}
            options.append((f"shortcut-{action}", [chords[0], {"t": "pause", "ms": 400}, chords[1], back]))
        name, steps = self.rng.choice(options)
        edges.append(name)
        return steps

    def commit(self, combo: dict, chunks: list[str], clause: corpus.Clause, converted: dict, interrupted: bool,
               edges: list[str]) -> list[dict]:
        """How the composition ends, and what the read afterwards expects."""
        mode = combo["inputMode"]
        exact = clause.exact and not interrupted
        # After an interrupt the composition may be gone, so a digit can land as text (checks.py).
        loose = {"kind": "clean", "interrupted": True} if interrupted else {"kind": "clean"}
        roll = self.rng.random()
        if roll < self.profile["literal"]:
            edges.append("literal")
            if mode == "tps":
                check = {"kind": "tps_literal", "expected": keys.tps_glyphs(converted["tps"])} if exact else loose
            else:
                check = {"kind": "literal", "typed": "".join(chunks), "expected": self.spelling(converted, mode)} \
                    if not interrupted else {**loose, "as_typed": True}
            return [{"t": "read", "press": {"name": "enter", "shift": True}, "check": check}]
        if roll < self.profile["literal"] + self.profile["browse"]:
            edges.append("browse-pick")
            if mode == "tps":
                # Space after a closed syllable opens the window; the number row picks (D7).
                slot = self.rng.randint(1, 4)
                steps = [{"t": "key", "name": "space"}, self.text(str(slot), "human")]
                return steps + [{"t": "read", "press": {"name": "enter"}, "check": loose, "drain": "enter"}]
            if self.rng.random() < 0.5:
                # Step down the list, then confirm the highlighted cell.
                step = ({"t": "chord", "mods": ["ctrl"], "key": "n"} if combo["shortcuts"] == "remapped"
                        else {"t": "key", "name": "tab"})
                return [step] * self.rng.randint(1, 5) + [{"t": "read", "press": {"name": "enter"}, "check": loose, "drain": "space"}]
            slot = self.rng.randint(1, 6)
            pick = BARE_KEY_ROW[slot - 1] if combo["toneInputScheme"] == "standard" else str(slot)
            return [self.text(pick, "human"), {"t": "read", "check": loose, "drain": "space"}]
        # The common case: confirm the first candidate — Space for TL / POJ,
        # Enter (commit as shown) under TPS.
        confirm = "enter" if mode == "tps" else "space"
        if not exact:
            check = loose
        elif mode == "tps":
            # TPS commits Hanji, or the glyphs a row has no Hanji for (D4).
            check = {"kind": "hanlo"}
        elif combo["output"] == "hanji":
            check = {"kind": "hanji"}
        elif combo["output"] == "hanlo":
            check = {"kind": "hanlo"}
        else:
            check = {"kind": "roman", "expected": self.spelling(converted, mode), "toned": combo["tones"] == "toned"}
        read = {"t": "read", "press": {"name": confirm}, "check": check, "drain": confirm}
        if self.rng.random() < self.profile["double_enter"]:
            # A second Enter once the composition is gone belongs to the host: no second commit.
            edges.append("double-enter")
            read["then"] = "enter"
        return [read]

    def clause_steps(self, combo: dict, clause: corpus.Clause, converted: dict) -> dict | None:
        try:
            chunks = self.chunks(converted, combo)
        except keys.Untypeable:
            return None
        if not chunks:
            return None
        edges: list[str] = []
        roll = self.rng.random()
        if roll < self.profile["abandon"]:
            # Half a clause, then Escape: the composition is cancelled, nothing written.
            half = chunks[: max(1, len(chunks) // 2)]
            steps = self.typed(half, combo, edges) + [{"t": "read", "press": {"name": "escape"}, "check": {"kind": "empty"}}]
            edges.append("abandon")
        else:
            interrupted = roll < self.profile["abandon"] + self.profile["interrupt"]
            steps = self.typed(chunks, combo, edges)
            if interrupted:
                cut = self.rng.randrange(1, len(steps) + 1)
                steps = steps[:cut] + self.interrupt(combo, edges) + steps[cut:]
            if self.rng.random() < self.profile["capslock"] and combo["inputMode"] != "tps" and self.family.caps_lock:
                edges.append("capslock")
                steps = [{"t": "key", "name": "capslock"}] + steps + [{"t": "key", "name": "capslock"}]
                interrupted = True
            steps += self.commit(combo, chunks, clause, converted, interrupted, edges)
        syllables = [letters for letters, _, _ in keys.roman_syllables(converted["tl_num"])]
        half = len(syllables) // 2
        if half and syllables[:half] == syllables[half:]:
            # A reduplicated clause (看覓看覓) legitimately reads as one half twice.
            for step in steps:
                if step["t"] == "read":
                    step["check"]["may_double"] = True
        return {**asdict(clause), "edges": edges, "steps": steps}

    def long_composition(self, combo: dict) -> dict | None:
        """Three or four clauses with no commit between them (40+ syllables)."""
        drawn = [self.draw()[0] for _ in range(self.rng.randint(3, 4))]
        try:
            chunks = [chunk for _, converted in drawn for chunk in self.chunks(converted, combo)]
        except keys.Untypeable:
            return None
        edges = ["long-composition"]
        steps = self.typed(chunks, combo, edges)
        confirm = "enter" if combo["inputMode"] == "tps" else "space"
        steps.append({"t": "read", "press": {"name": confirm}, "check": {"kind": "clean"}, "drain": confirm})
        first = drawn[0][0]
        return {**asdict(first), "source": "+".join(c.source for c, _ in drawn), "edges": edges, "steps": steps}

    def segment(self, index: int, combo: dict, clause_range: tuple[int, int]) -> dict:
        steps_by_clause = []
        target = self.rng.randint(*clause_range)
        while len(steps_by_clause) < target:
            if self.rng.random() < self.profile["long"]:
                planned = self.long_composition(combo)
                if planned:
                    steps_by_clause.append(planned)
                continue
            for clause, converted in self.draw():
                planned = self.clause_steps(combo, clause, converted)
                if planned:
                    steps_by_clause.append(planned)
        window = [{"t": "window", "at": self.rng.choice(["center", "bottom", "right"])}]
        return {
            "id": index,
            "combo": combo,
            "settings": [{"t": "settings", "values": settings_for(combo, self.family, self.rng)}] + window,
            "clauses": steps_by_clause,
        }


def estimated_seconds(segment: dict) -> float:
    total = 0.0
    for clause in segment["clauses"]:
        for step in clause["steps"]:
            if step["t"] == "text":
                total += sum(step["gaps_ms"]) / 1000 + KEY_SECONDS * len(step["keys"])
            elif step["t"] == "pause":
                total += step["ms"] / 1000
            elif step["t"] == "read":
                total += READ_SECONDS
            else:
                total += KEY_SECONDS
    return total


STEP_FIELDS = {"settings": ("values",), "text": ("keys",), "key": ("name",), "chord": ("mods", "key"),
               "pause": ("ms",), "away": ("kind",), "window": ("at",), "read": ("check",)}


def validate_segment(segment: dict) -> None:
    """An agent-written segment, checked before 30 minutes ride on it."""
    name = segment.get("name", "extra segment")
    if not isinstance(segment.get("settings"), list) or not isinstance(segment.get("clauses"), list):
        raise ValueError(f"{name}: needs a `settings` list of steps and a `clauses` list")
    steps = [*segment["settings"], *(step for clause in segment["clauses"] for step in clause.get("steps", []))]
    for step in steps:
        missing = [f for f in STEP_FIELDS.get(step.get("t"), ("unknown step type",)) if f not in step]
        if missing:
            raise ValueError(f"{name}: step {step} lacks {missing} (plan.py step vocabulary)")
    for clause in segment["clauses"]:
        if not clause.get("steps") or clause["steps"][-1]["t"] != "read":
            raise ValueError(f"{name}: every clause ends with a `read` step")


def with_shipped_shortcuts(segment: dict, family: Family) -> dict:
    """An agent segment that leaves a shortcut out gets the shipped one, not
    whatever remap the segment before it left (a settings step merges: an
    inherited Ctrl+N Next Candidate turns Tab into the host's key)."""
    shipped = shipped_shortcuts(family)
    settings = [dict(step) for step in segment["settings"]]
    first = next((step for step in settings if step["t"] == "settings"), None)
    if first is None:
        settings.insert(0, {"t": "settings", "values": shipped})
    else:
        first["values"] = {**shipped, **first["values"]}
    return {**segment, "settings": settings}


def build(platform: str, minutes: float, seed: int, extra_segments: list[dict] | None = None) -> dict:
    """`extra_segments` = segments the running agent wrote itself (plan step
    vocabulary, `settings` + `clauses`); each lands at a random place in the
    first half of the plan, so a run reaches it."""
    planner = Planner(platform, seed)
    axes = {name: values for name, values in AXES.items() if name not in planner.family.skipped_axes}
    combos = pairwise(axes, planner.rng)
    planner.rng.shuffle(combos)
    pairwise_count = len(combos)
    segments: list[dict] = []
    # Typing runs faster than the estimate; a plan the clock outlasts leaves the target idle.
    budget = minutes * 60 * 3
    spent = 0.0
    while spent < budget:
        if combos and planner.rng.random() >= planner.profile["random_segment"]:
            combo, clause_range = combos.pop(0), PAIRWISE_CLAUSES
        else:
            combo, clause_range = {name: planner.rng.choice(values) for name, values in axes.items()}, RANDOM_CLAUSES
        segment = planner.segment(len(segments), combo, clause_range)
        segments.append(segment)
        spent += estimated_seconds(segment)
    for extra in extra_segments or []:
        validate_segment(extra)
        at = planner.rng.randrange(0, len(segments) // 2 + 1)
        segments.insert(at, {"combo": {"extra": extra.get("name", "agent")}, **with_shipped_shortcuts(extra, planner.family)})
    for index, segment in enumerate(segments):
        segment["id"] = index
    return {
        "plan_version": PLAN_VERSION,
        "platform": platform,
        "minutes": minutes,
        "seed": seed,
        "profile": planner.profile,
        "pool_sizes": planner.pool_sizes,
        "pairwise_segments": pairwise_count,
        "segments": segments,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--platform", required=True, help="linux-gnome-ibus, linux-kde-fcitx5, windows, macos")
    parser.add_argument("--minutes", type=float, default=30)
    parser.add_argument("--seed", type=int, default=None, help="default: random, printed in the plan")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    seed = args.seed if args.seed is not None else random.SystemRandom().randrange(1 << 31)
    plan = build(args.platform, args.minutes, seed)
    args.out.write_text(json.dumps(plan, ensure_ascii=False), encoding="utf-8")
    clauses = sum(len(s["clauses"]) for s in plan["segments"])
    print(f"plan: {args.platform} seed {seed}, {len(plan['segments'])} segments "
          f"({plan['pairwise_segments']} pairwise), {clauses} clauses → {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
