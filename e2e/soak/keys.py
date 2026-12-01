"""Keys a user presses to type one clause, per input mode and tone scheme.

Input is the converter's digit-tone spelling (convert.mjs): `tsit8 sin1-khu1`.
Output is a list of syllable chunks, each the US-layout characters typed for
that syllable, so the behaviour layer can insert typos, pauses and
backspaces between syllables. Every rule is read from the desktop core:

- Standard: a digit after the syllable types the tone; tones 1 and 4 are
  left unmarked, the way people type (`keys/tone_input_scheme.rs`).
- Telex: `x v y d z w q` for tones 1/4, 2/8, 3, 5, 6, 7, 9 (same file,
  `dispatch::TELEX_KEYS`); 1 / 4 stay unmarked here too.
- Neutral tone: `--` before the syllable and no tone key
  (e2e/scenarios/s69-khi-ah.json types `khi--ah`).
- TPS: each glyph's key from `keys/tps_layout.rs` `KEYS`; a syllable with no
  tone mark is closed by Space, the separator (desktop-tps-roadmap.md D0).
"""

from __future__ import annotations

import json
import re
import subprocess
import unicodedata
from pathlib import Path

TELEX_TONE_KEYS = {"2": "v", "8": "v", "3": "y", "5": "d", "6": "z", "7": "w", "9": "q"}
# Every Telex key, `x` (tones 1 / 4) included.
TELEX_KEYS = frozenset("x" + "".join(TELEX_TONE_KEYS.values()))
# keys/tps_layout.rs KEYS, glyph → typed character. Tone 8 also arrives as
# the combining dot U+0307 from the converter; the key types U+02D9.
TPS_KEYS = {
    "ㄅ": "1", "ㆠ": "!", "ㄆ": "q", "ㄇ": "a", "ㄉ": "2", "ㄊ": "w", "ㄋ": "s", "ㄌ": "x",
    "ㄍ": "e", "ㆣ": "E", "ㄎ": "d", "ㄫ": "D", "ㄏ": "c", "ㄐ": "r", "ㆢ": "R", "ㄑ": "f",
    "ㄒ": "v", "ㄗ": "y", "ㆡ": "Y", "ㄘ": "h", "ㄙ": "n",
    "ㄚ": "8", "ㆩ": "*", "ㄛ": "i", "ㄜ": "k", "ㆤ": "o", "ㆥ": "O", "ㆨ": "m", "ㆦ": ".",
    "ㆧ": ">", "ㄝ": ",", "ㄧ": "u", "ㆪ": "U", "ㄨ": "j", "ㆫ": "J", "ㄞ": "9", "ㆮ": "(",
    "ㄠ": "l", "ㆯ": "L",
    "ㄢ": "0", "ㆰ": ")", "ㄤ": ";", "ㆲ": "-", "ㆱ": "_", "ㄣ": "p", "ㆬ": "P", "ㄥ": "/", "ㆭ": "?",
    "ㆴ": "t", "ㆵ": "g", "ㆻ": "b", "ㆷ": "z",
    "ˋ": "4", "˪": "3", "ˊ": "6", "ˇ": "#", "˫": "5", "˙": "7", "̇": "7",
    "ˆ": "^",
    # The hyphen that writes the neutral tone (`--`), on the free `=`.
    "-": "=",
}
TPS_TONE_MARKS = {"ˋ", "˪", "ˊ", "ˇ", "˫", "˙", "̇", "ˆ"}
SYLLABLE = re.compile(r"(--)?([a-z]+)(\d?)")
CONVERTER = Path(__file__).with_name("convert.mjs")


class Untypeable(ValueError):
    """The clause has a sound this keyboard has no key for (TPS neutral tone, a stray ⁿ)."""


def convert(items: list[tuple[str, str]]) -> list[dict]:
    """[(text, "tl" | "poj")] → convert.mjs's {tl_num, poj_num, tps} each, in one node call."""
    if not items:
        return []
    request = json.dumps([{"text": text, "from": system} for text, system in items], ensure_ascii=False)
    done = subprocess.run(["node", str(CONVERTER)], input=request, capture_output=True, text=True, check=True)
    return json.loads(done.stdout)


def split_syllables(digit_spelling: str) -> list[tuple[str, str, bool]]:
    """(letters, tone digit, is_neutral) per syllable, lowercased, separators dropped."""
    text = unicodedata.normalize("NFC", digit_spelling).lower()
    return [(letters, tone, bool(neutral)) for neutral, letters, tone in SYLLABLE.findall(text)]


def roman_syllables(digit_spelling: str) -> list[tuple[str, str, bool]]:
    """split_syllables for a spelling about to be typed: anything but ASCII is untypeable."""
    if re.search(r"[^a-z0-9\s'-]", unicodedata.normalize("NFC", digit_spelling).lower()):
        raise Untypeable(f"non-ASCII left in {digit_spelling!r}")
    return split_syllables(digit_spelling)


def roman_chunks(digit_spelling: str, scheme: str, toned: bool) -> list[str]:
    """Per-syllable key chunks for TL / POJ. `scheme` = standard / telex."""
    chunks = []
    for letters, tone, neutral in roman_syllables(digit_spelling):
        chunk = ("--" if neutral else "") + letters
        if toned and not neutral and tone not in ("", "1", "4"):
            chunk += tone if scheme == "standard" else TELEX_TONE_KEYS[tone]
        chunks.append(chunk)
    return chunks


def tps_chunks(tps: str) -> list[str]:
    """Per-syllable key chunks for TPS; the converter separates syllables with spaces."""
    chunks = []
    for syllable in tps.split():
        if syllable.startswith("˙") or any(c not in TPS_KEYS for c in syllable):
            raise Untypeable(f"no TPS key for a glyph of {syllable!r}")
        keys = "".join(TPS_KEYS[c] for c in syllable)
        chunks.append(keys if syllable[-1] in TPS_TONE_MARKS else keys + " ")
    return chunks


def tps_glyphs(tps: str) -> str:
    """What Commit as Typed writes for `tps`: the glyphs without spaces. Tone 8
    stays U+0307 over the coda — the display form, which keeps `˙` U+02D9 for
    the neutral tone (engine/phonetics/src/tps.rs TPS_NEUTRAL_MARK)."""
    return tps.replace(" ", "")


# windows/crates/taigi-windows-platform/src/layout_remap.rs (macOS twin in
# SettingsStore): the US position where Dvorak / Colemak type each
# character. Linux reads the session's XKB layout and never sees
# `keyboardLayout`, so its driver sends characters as they are.
DVORAK_ROWS = ("-=qwertyuiop[]asdfghjkl;'zxcvbnm,./", "[]',.pyfgcrl/=aoeuidhtns-;qjkxbmwvz")
COLEMAK_ROWS = ("qwertyuiop;asdfghjklzxcvbnm", "qwfpgjluy;oarstdhneizxcvbkm")


# The US key pairs (unshifted, Shift): every Dvorak and Colemak pair is one of them
# (layout_remap.rs), so a shifted character maps through its unshifted partner.
US_SHIFT_PAIRS = dict(zip("`1234567890-=[]\\;',./", '~!@#$%^&*()_+{}|:"<>?'))
US_UNSHIFT = {shifted: base for base, shifted in US_SHIFT_PAIRS.items()}


def us_base(character: str) -> tuple[str, bool]:
    """(the unshifted character of its US key, whether Shift is held)."""
    if character.isupper():
        return character.lower(), True
    if character in US_UNSHIFT:
        return US_UNSHIFT[character], True
    return character, False


# The US position where each layout types a character, built once per layout.
POSITIONS = {name: {typed: position for position, typed in zip(*rows)}
             for name, rows in (("dvorak", DVORAK_ROWS), ("colemak", COLEMAK_ROWS))}


def physical_keys(text: str, layout: str) -> str:
    """The US-position characters to press so `layout` types `text`."""
    position_of = POSITIONS.get(layout)
    if position_of is None:
        return text
    out = []
    for character in text:
        base, shifted = us_base(character)
        position = position_of.get(base, base)
        if shifted:
            position = position.upper() if position.isalpha() else US_SHIFT_PAIRS.get(position, position)
        out.append(position)
    return "".join(out)
