"""Mandarin counts for the words our dictionary shares with Mandarin.

Taiwanese text is scarce next to Mandarin, and the two share much of their
vocabulary in writing. The counts come from ChiaKey's lexicon
(https://github.com/chiakich/ChiaKey, release `stats-2026.12.14` of
ChiaKey-Lexicon-V2, unpacked): word counts per source (`uni-*.tsv`) and
three-word counts (`tri-*.tsv`: before, word, next, count).

Outputs (committed; `build.walker_lm` and `build.corpus_bigrams` read them):
  shared/data/mandarin_words.tsv  hanji per_million     words of two or more characters;
                                                        the mean rate over the sources
  shared/data/mandarin_pairs.tsv  prev next count       only words with one reading in the
                                                        dictionary, since Mandarin text
                                                        cannot tell the readings apart

A pair's count is damped (`PAIR_WEIGHT` of 1 + ln count per source): it says
which words go together, and must not outweigh Taiwanese text.

Usage (from dictionary/, by hand):
  python3 -m build.mandarin_counts --stats <unpacked release>
"""

from __future__ import annotations

import argparse
import math
import sys
from collections import Counter, defaultdict
from collections.abc import Iterable, Iterator
from pathlib import Path

from build.common import MANDARIN_PAIRS_TSV, MANDARIN_WORDS_TSV, MERGED_CSV, write_tsv
from build.dictionary_records import load_dictionary_records
from build.hanji_segment import folded
from build.walker_lm import model_word
from common.cjk import is_cjk

WORD_SOURCES = ("news", "press", "ly", "wiki", "ptt-body", "ptt-push", "plurk")
PAIR_SOURCES = ("news", "press", "wiki", "ly")
PAIR_WEIGHT = 0.3


def _rows(path: Path) -> Iterator[list[str]]:
    with path.open(encoding="utf-8") as f:
        next(f)  # header
        for line in f:
            yield line.rstrip("\n").split("\t")


def word_rates(stats: Path, hanji: set[str]) -> dict[str, float]:
    """Mean occurrences per million words, over the sources."""
    rates: Counter[str] = Counter()
    for source in WORD_SOURCES:
        counts: Counter[str] = Counter()
        total = 0
        for word, count, *_ in _rows(stats / f"uni-{source}.tsv"):
            total += int(count)
            if (word := folded(word)) in hanji:
                counts[word] += int(count)
        for word, count in counts.items():
            rates[word] += 1_000_000 * count / total / len(WORD_SOURCES)
    return dict(rates)


def damped(counts: Iterable[int]) -> int:
    """One pair's count per source → the count written."""
    return int(round(sum(1 + math.log(count) for count in counts)) * PAIR_WEIGHT + 0.5)


def pair_counts(stats: Path, hanji: set[str]) -> dict[tuple[str, str], int]:
    per_source: dict[tuple[str, str], list[int]] = defaultdict(list)
    for source in PAIR_SOURCES:
        counts: Counter[tuple[str, str]] = Counter()
        for _, previous, word, count in _rows(stats / f"tri-{source}.tsv"):
            pair = (folded(previous), folded(word))
            if pair[0] in hanji and pair[1] in hanji:
                counts[pair] += int(count)
        for pair, count in counts.items():
            per_source[pair].append(count)
    return {pair: count for pair, counts in per_source.items() if (count := damped(counts)) > 0}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--stats", type=Path, required=True)
    args = parser.parse_args(argv)

    readings: dict[str, set[tuple[str, str]]] = defaultdict(set)
    spellings: dict[str, set[str]] = defaultdict(set)
    for record in load_dictionary_records(MERGED_CSV):
        if record.hanzi and len(record.hanzi) > 1 and all(map(is_cjk, record.hanzi)):
            readings[folded(record.hanzi)].add(model_word(record))
            spellings[folded(record.hanzi)].add(record.hanzi)

    rates = word_rates(args.stats, set(readings))
    rows = sorted((spelling, rate) for word, rate in rates.items() for spelling in spellings[word])
    write_tsv(
        MANDARIN_WORDS_TSV,
        ("hanji\tper_million", *(f"{word}\t{rate:.3f}" for word, rate in rows if rate >= 0.0005)),
    )
    pairs = pair_counts(args.stats, {word for word, found in readings.items() if len(found) == 1})
    write_tsv(
        MANDARIN_PAIRS_TSV,
        ("prev\tnext\tcount", *(f"{a}\t{b}\t{count}" for (a, b), count in sorted(pairs.items()))),
    )
    print(f"{len(rows)} words → {MANDARIN_WORDS_TSV}\n{len(pairs)} pairs → {MANDARIN_PAIRS_TSV}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
