"""Split text without a parallel romanization into dictionary words `(hanji, tl_num)`.

News articles and video titles are all Hanji; magazines mix both scripts
(`根本m̄免煩惱`). A clause is a list of units, each a Hanji or the `tl_num` key
of one romanized syllable, which also settles its reading. The words are chosen
by the counts of the romanized sources (`build.corpus_bigrams`): each clause
takes the cheapest path under an absolute-discount word-pair model over the
walker's unigram prices. A unit no dictionary word spells breaks the chain, as
in the romanized sources.
"""

from __future__ import annotations

import itertools
import math
import re
from collections import defaultdict
from collections.abc import Callable, Collection, Iterator, Mapping, Sequence

from build.common import WALKER_BIGRAM_DISCOUNT

Word = tuple[str, str]  # (hanji, tl_num)

# Readings compared per spelling, cheapest first.
READINGS_PER_SPELLING = 4
# Words a path may end in at one position.
BEAM = 8
# The walker's length term: a path's edge costs `cost / characters^0.2`.
LENGTH_EXPONENT = 0.2
# Up to this many syllables a word is found with either script in any place.
MIXED_SYLLABLES = 4
# Price of a unit that is no word of its own, about that of the rarest words.
UNKNOWN_COST = 20.0
SYLLABLE = re.compile(r"[a-z]+[0-9]")


def folded(hanji: str) -> str:
    """One spelling of Taiwan: sources and dictionary both mix 臺 and 台."""
    return hanji.replace("臺", "台")


def spellings(word: Word) -> Iterator[str]:
    """A word's units joined: all Hanji, all romanized and, for a short word, every mix."""
    hanji, syllables = folded(word[0]), SYLLABLE.findall(word[1])
    if len(hanji) != len(syllables):
        yield hanji
    elif len(hanji) > MIXED_SYLLABLES:
        yield from (hanji, "".join(syllables))
    else:
        yield from map("".join, itertools.product(*zip(hanji, syllables, strict=True)))


class HanjiSegmenter:
    def __init__(
        self,
        vocabulary: Collection[Word],
        unigram_cost: Callable[[Word], float],
        pairs: Mapping[tuple[Word, Word], int],
    ) -> None:
        self._discount = WALKER_BIGRAM_DISCOUNT
        readings: dict[str, list[tuple[float, Word]]] = defaultdict(list)
        for word in vocabulary:
            cost = unigram_cost(word)
            for spelling in spellings(word):
                readings[spelling].append((cost, word))
        # (word, its probability) per spelling
        self._readings = {
            spelling: [(word, math.exp(-cost)) for cost, word in sorted(found)[:READINGS_PER_SPELLING]]
            for spelling, found in readings.items()
        }
        self._longest = max((len(word[0]) for word in vocabulary), default=0)
        self._followers: dict[Word, dict[Word, int]] = defaultdict(dict)
        for (previous, word), count in pairs.items():
            self._followers[previous][word] = count
        self._totals = {previous: sum(counts.values()) for previous, counts in self._followers.items()}

    def words(self, clause: Sequence[str]) -> list[Word | None]:
        """The clause's words in order; `None` stands for a unit no dictionary word spells."""
        units = [folded(unit) for unit in clause]
        # ends[i]: last word of a path ending at i → (cost, start of that word, word before it).
        # An unknown unit is the word `("", unit)`, so that every position is reached.
        ends: list[dict[Word | None, tuple[float, int, Word | None]]] = [{} for _ in range(len(units) + 1)]
        ends[0][None] = (0.0, 0, None)
        for start, unit in enumerate(units):
            kept = sorted(ends[start].items(), key=lambda item: item[1][0])[:BEAM]
            contexts = [
                (last, cost, self._followers.get(last), self._totals.get(last, 0)) for last, (cost, _, _) in kept
            ]
            spelling = ""
            for end in range(start + 1, min(len(units), start + self._longest) + 1):
                spelling += units[end - 1]
                length = (end - start) ** LENGTH_EXPONENT
                for word, probability in self._readings.get(spelling, ()):
                    for last, cost, followers, total in contexts:
                        p = probability
                        if followers:
                            seen = max(followers.get(word, 0) - self._discount, 0.0)
                            p = (seen + self._discount * len(followers) * probability) / total
                        candidate = cost - math.log(p) / length
                        best = ends[end].get(word)
                        if best is None or candidate < best[0]:
                            ends[end][word] = (candidate, start, last)
            if unit not in self._readings:
                last, (cost, _, _) = kept[0]
                ends[start + 1]["", unit] = (cost + UNKNOWN_COST, start, last)
        path: list[Word | None] = []
        end = len(units)
        last = min(ends[end], key=lambda word: ends[end][word][0])
        while last is not None:
            path.append(last if last[0] else None)
            _, end, last = ends[end][last]
        return path[::-1]
