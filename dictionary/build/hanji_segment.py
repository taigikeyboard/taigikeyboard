"""Split Hanji-only text into dictionary words `(hanji, tl_num)`.

News articles and video titles come without romanization. The words and their
readings are chosen by the counts of the romanized sources
(`build.corpus_bigrams`): each clause takes the cheapest path under an
absolute-discount word-pair model over the walker's unigram prices. Spellings
the dictionary does not know break the chain, as in the romanized sources.
"""

from __future__ import annotations

import math
from collections import defaultdict
from collections.abc import Callable, Iterable, Mapping

from build.common import WALKER_BIGRAM_DISCOUNT

Word = tuple[str, str]  # (hanji, tl_num)

# Readings compared per spelling, cheapest first.
READINGS_PER_SPELLING = 4
# Words a path may end in at one position.
BEAM = 8
# The walker's length term: a path's edge costs `cost / characters^0.2`.
LENGTH_EXPONENT = 0.2


def folded(hanji: str) -> str:
    """One spelling of Taiwan: sources and dictionary both mix 臺 and 台."""
    return hanji.replace("臺", "台")


class HanjiSegmenter:
    def __init__(
        self,
        vocabulary: Iterable[Word],
        unigram_cost: Callable[[Word], float],
        pairs: Mapping[tuple[Word, Word], int],
    ) -> None:
        self._discount = WALKER_BIGRAM_DISCOUNT
        readings: dict[str, list[tuple[float, Word]]] = defaultdict(list)
        for word in vocabulary:
            readings[folded(word[0])].append((unigram_cost(word), word))
        # (word, its probability) per spelling
        self._readings = {
            spelling: [(word, math.exp(-cost)) for cost, word in sorted(found)[:READINGS_PER_SPELLING]]
            for spelling, found in readings.items()
        }
        self._longest = max(map(len, self._readings), default=0)
        self._followers: dict[Word, dict[Word, int]] = defaultdict(dict)
        for (previous, word), count in pairs.items():
            self._followers[previous][word] = count
        self._totals = {previous: sum(counts.values()) for previous, counts in self._followers.items()}

    def words(self, clause: str) -> list[Word | None]:
        """The clause's words in order; `None` stands for a character no dictionary word spells."""
        out: list[Word | None] = []
        run = ""
        for ch in folded(clause):
            if ch in self._readings:
                run += ch
                continue
            out += self._best_path(run)
            run = ""
            out.append(None)
        return out + self._best_path(run)

    def _best_path(self, run: str) -> list[Word]:
        # ends[i]: last word of a path ending at i → (cost, start of that word, word before it)
        ends: list[dict[Word | None, tuple[float, int, Word | None]]] = [{} for _ in range(len(run) + 1)]
        ends[0][None] = (0.0, 0, None)
        for start in range(len(run)):
            # Every single character is a word here, so each position is reached.
            kept = sorted(ends[start].items(), key=lambda item: item[1][0])[:BEAM]
            contexts = [
                (last, cost, self._followers.get(last), self._totals.get(last, 0)) for last, (cost, _, _) in kept
            ]
            for end in range(start + 1, min(len(run), start + self._longest) + 1):
                length = (end - start) ** LENGTH_EXPONENT
                for word, probability in self._readings.get(run[start:end], ()):
                    for last, cost, followers, total in contexts:
                        p = probability
                        if followers:
                            seen = max(followers.get(word, 0) - self._discount, 0.0)
                            p = (seen + self._discount * len(followers) * probability) / total
                        candidate = cost - math.log(p) / length
                        best = ends[end].get(word)
                        if best is None or candidate < best[0]:
                            ends[end][word] = (candidate, start, last)
        path: list[Word] = []
        end = len(run)
        last = min(ends[end], key=lambda word: ends[end][word][0]) if run else None
        while last is not None:
            path.append(last)
            _, end, last = ends[end][last]
        return path[::-1]
