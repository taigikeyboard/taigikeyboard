# -*- coding: utf-8 -*-
"""Romanization conversion helpers.

Tone-number conversion via the taigi-converter Node.js subprocess.
"""

from collections.abc import Iterable

from .taigi_bridge import (
    prefetch_to_tone_number,
    to_tone_number,
    to_tone_number_ascii,
)


def _to_numeric_tone_word(roman: str, ascii_only: bool = False) -> str:
    """
    Convert a single word (syllables separated by "-") to its digit-tone form.

    Args:
        roman: A single word's romanization (e.g. "m̄-bat" or "phàu").
        ascii_only: Whether to use ASCII characters only (for POJ).

    Returns:
        The digit-tone form (no hyphens), e.g. "m7bat4" or "phau3".
    """
    converter = to_tone_number_ascii if ascii_only else to_tone_number
    result = converter(roman).lower()

    # Split into syllables and check whether each already carries a tone digit.
    syllables = result.split("-")
    processed = []
    for syllable in syllables:
        if syllable and not syllable[-1].isdigit():
            # Toneless syllable: infer the tone from the coda. A stop coda
            # (-p/-t/-k/-h) is tone 4 (checked); everything else is tone 1.
            if syllable[-1] in "ptkh":
                syllable = syllable + "4"
            else:
                syllable = syllable + "1"
        processed.append(syllable)

    return "".join(processed)


def to_numeric_tone(roman: str, ascii_only: bool = False) -> str:
    """
    Convert to the digit-tone form (hyphens removed).

    Supports space-separated multi-word input (e.g. "m̄ bat") — each word is
    processed separately then joined. A toneless syllable is marked tone 1.

    Args:
        roman: Romanization with tone marks; may contain spaces (word
            boundaries) or hyphens (syllable boundaries).
        ascii_only: Whether to use ASCII characters only.

    Returns:
        The digit-tone form (no hyphens or spaces), e.g. "m7bat4".
    """
    # Split by space (word boundary), process each word separately
    words = roman.split(" ")
    if len(words) <= 1:
        return _to_numeric_tone_word(roman, ascii_only)

    parts = []
    for word in words:
        if word:
            parts.append(_to_numeric_tone_word(word, ascii_only))
    return "".join(parts)


def prefetch_numeric_tone(romans: Iterable[str], ascii_only: bool = False) -> None:
    """Prefetch the converter calls `to_numeric_tone` makes for `romans`."""
    words: set[str] = set()
    for roman in romans:
        parts = roman.split(" ")
        if len(parts) <= 1:
            words.add(roman)
        else:
            words.update(word for word in parts if word)
    prefetch_to_tone_number(words, ascii_only)
