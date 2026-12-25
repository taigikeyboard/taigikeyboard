"""build/hanji_segment.py — words and readings for text without a parallel romanization.

Run from `dictionary/`:
    PYTHONPATH=. python3 -m pytest tests/test_hanji_segment.py -q
"""

from __future__ import annotations

import math

from build.hanji_segment import HanjiSegmenter, spellings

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


def test_a_romanized_syllable_settles_the_reading() -> None:
    assert segmenter().words(["好", "jin5"]) == [HO, JIN]
    assert segmenter().words(["tai5", "灣", "lang5"]) == [TAIUAN, LANG]


def test_a_unit_inside_a_longer_word_needs_no_word_of_its_own() -> None:
    butterfly = ("蝴蝶", "oo5tiap8")
    split = HanjiSegmenter({**PROBABILITY, butterfly: 0.1}, lambda word: -math.log(PROBABILITY.get(word, 0.1)), {})
    assert split.words("好蝴蝶") == [HO, butterfly]
    assert split.words("蝶好") == [None, HO]


def test_long_words_are_spelled_in_one_script() -> None:
    assert set(spellings(TAIUAN)) == {"台灣", "台uan5", "tai5灣", "tai5uan5"}
    assert list(spellings(("一二三四五", "it4ji7sam1su3ngoo2"))) == ["一二三四五", "it4ji7sam1su3ngoo2"]
