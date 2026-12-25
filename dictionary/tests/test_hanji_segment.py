"""build/hanji_segment.py — words and readings for text that has no romanization.

Run from `dictionary/`:
    PYTHONPATH=. python3 -m pytest tests/test_hanji_segment.py -q
"""

from __future__ import annotations

import math

from build.hanji_segment import HanjiSegmenter

TAI, UAN, TAIUAN = ("台", "tai5"), ("灣", "uan5"), ("臺灣", "tai5uan5")
LANG, JIN, HO = ("人", "lang5"), ("人", "jin5"), ("好", "ho2")
PROBABILITY = {TAI: 0.05, UAN: 0.05, TAIUAN: 0.1, LANG: 0.3, JIN: 0.1, HO: 0.2}


def segmenter(pairs=None) -> HanjiSegmenter:
    return HanjiSegmenter(PROBABILITY, lambda word: -math.log(PROBABILITY[word]), pairs or {})


def test_longer_word_wins_and_both_spellings_of_tai_match() -> None:
    # trace: −ln 0.1 / 2^0.2 = 2.00 < 2 · −ln 0.05 = 5.99
    assert segmenter().words("台灣好") == segmenter().words("臺灣好") == [TAIUAN, HO]


def test_the_previous_word_decides_the_reading() -> None:
    assert segmenter().words("好人") == [HO, LANG]
    # trace: after 好 (C 10, N 1) 人/jin5 = (9.25 + 0.075) / 10, 人/lang5 = 0.75 · 0.3 / 10
    assert segmenter({(HO, JIN): 10}).words("好人") == [HO, JIN]


def test_a_character_no_word_spells_breaks_the_chain() -> None:
    assert segmenter().words("好龘人") == [HO, None, LANG]
    assert segmenter().words("") == []
