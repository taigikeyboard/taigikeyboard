"""Walker cost of every `dictionary.bin` record — E1 plan §3 / D1
(`docs/architecture/unified-word-frequency-roadmap.md`).

One unigram model over the segmented corpus counts in
`shared/data/word_unigrams.tsv`, with the `taigi_typing` column held out (it
feeds the walker gold set's calib / final splits):

    p(w)           = (max(c(w) − α, 0) + α·S · f(w)/Σf) / N
    walker_cost(w) = round_half_even(−ln p(w) × 1000)  milli-nats, u16

- A model word is `(hanzi, tl_num.lower())`, the token `corpus_bigrams`
  counts. The counter cannot tell `tshut-lâi` from `tshut--lâi`, so records
  sharing that key share one count and one cost.
- N = Σ counts; S = model words with a count; V = distinct model words over the
  records. α is taken off every counted word, and what that frees is shared out
  over all words in proportion to `f`.
- `f(w)` = the largest of 1, `DictionaryRecord.frequency` and the word's count
  per ten million words of Mandarin (`mandarin_words.tsv`), so among words the
  corpus never saw the more usual one is cheaper.
- `WalkerModel` is the same corpus with a flat add-α, `(c + α) / (N + α·V)`: N, V
  and α go into the binary's header, where the engine prices a user's own words
  from them, and `corpus_bigrams` breaks ties with it.

`create_dictionary_bin` calls `record_costs` and writes the result into the
v4 `walker_cost` field; the engine prices on it from P3 on. `corpus_bigrams`
builds its subsegment tie-break model through the same `model_from_counts`.
"""

from __future__ import annotations

import csv
import math
from collections import defaultdict
from collections.abc import Callable, Iterator, Mapping
from dataclasses import dataclass
from functools import cached_property
from pathlib import Path

from build.common import (
    BIGRAMS_TSV,
    MANDARIN_WORDS_TSV,
    UNIGRAMS_TSV,
    WALKER_ALPHA,
    WALKER_BIGRAM_DISCOUNT,
    WALKER_MANDARIN_SCALE,
    WALKER_SOURCE_WEIGHTS,
    read_tsv,
)
from build.dictionary_records import DictionaryRecord

ALPHA = WALKER_ALPHA  # `build.common`: build_id hashes it
# Typing-practice articles: the gold set's calib / final excerpts.
HELD_OUT_SOURCE = "taigi_typing"
# A lyric repeats its lines, so its raw counts say more about one song than
# about the language. ungian_guliau_supin is larger than the other Han-Lo sources
# together, and part of it repeats texts counted already. Sources not named count once.
SOURCE_WEIGHTS = WALKER_SOURCE_WEIGHTS  # `build.common`: build_id hashes it
# Mandarin counts are per million words, `DictionaryRecord.frequency` is not:
# ten times the rate puts a word both know at about the same size.
MANDARIN_FREQUENCY_SCALE = WALKER_MANDARIN_SCALE  # `build.common`: build_id hashes it
MILLI_NATS = 1000
MAX_WALKER_COST = 0xFFFF
HANZI_LESS_UNSEEN_MULTIPLE = 4
BIGRAM_DISCOUNT = WALKER_BIGRAM_DISCOUNT  # `build.common`: build_id hashes it

ModelWord = tuple[str, str]


def model_word(record: DictionaryRecord) -> ModelWord:
    """The corpus counter's token for this record (`corpus_bigrams.load_lexicon`)."""
    return (record.hanzi or "", (record.tl_num or record.tl).lower())


@dataclass(frozen=True)
class WalkerModel:
    counts: dict[ModelWord, int]
    tokens: int  # N
    vocabulary: int  # V
    alpha: float

    def cost(self, word: ModelWord) -> int:
        return self.cost_of_count(self.counts.get(word, 0))

    def cost_of_count(self, count: int) -> int:
        # Capped at 1 (cost 0) like the engine's `WalkerModel::cost_of_count`:
        # an effective user count may exceed a tiny fixture corpus.
        probability = min((count + self.alpha) / (self.tokens + self.alpha * self.vocabulary), 1.0)
        milli_nats = round(-math.log(probability) * MILLI_NATS)  # round() is half-to-even
        if milli_nats > MAX_WALKER_COST:
            raise ValueError(f"walker cost {milli_nats} (count {count}) exceeds u16")
        return milli_nats

    @property
    def unseen_cost(self) -> int:
        return self.cost_of_count(0)

    @property
    def hanzi_less_cost(self) -> int:
        """A word with no hanzi spelling is never counted (the corpus keys on hanzi), and the
        walker discounts long spellings, so an unseen price would let one edge outbid common
        words. Spelling-penalty style: it takes a path only when no reading covers the span."""
        return min(HANZI_LESS_UNSEEN_MULTIPLE * self.unseen_cost, MAX_WALKER_COST - 1)  # 0xFFFF = unpriced


def weighted_count(sources: Mapping[str, int]) -> int:
    """Σ of the per-source counts, each weighted and rounded; `HELD_OUT_SOURCE` left out."""
    return sum(
        int(count * SOURCE_WEIGHTS.get(source, 1.0) + 0.5)
        for source, count in sources.items()
        if source != HELD_OUT_SOURCE
    )


def model_from_counts(
    per_source: Mapping[ModelWord, Mapping[str, int]],
    vocabulary: int,
    alpha: float,
) -> WalkerModel:
    """Model over per-source counts, the `HELD_OUT_SOURCE` column left out."""
    if not (math.isfinite(alpha) and alpha > 0):
        raise ValueError(f"alpha must be finite and positive, got {alpha}")
    counts = {word: weighted_count(sources) for word, sources in per_source.items()}
    return WalkerModel(counts, sum(counts.values()), vocabulary, alpha)


def _source_count_rows(tsv: Path, fixed: tuple[str, ...]) -> Iterator[tuple[int, dict[str, str], dict[str, int]]]:
    """(line, row, per-source counts) of a `corpus_bigrams` count TSV; fails on a missing
    `HELD_OUT_SOURCE` column or a `count` that is not the sum of the source columns."""
    with read_tsv(tsv) as f:
        reader = csv.DictReader(f, delimiter="\t")
        sources = [c for c in reader.fieldnames or [] if c not in fixed]
        if HELD_OUT_SOURCE not in sources:
            raise ValueError(f"{tsv.name}: no `{HELD_OUT_SOURCE}` column")
        for line, row in enumerate(reader, start=2):
            row_counts = {s: int(row[s]) for s in sources}
            total = int(row["count"])
            if min(row_counts.values()) < 0 or total != sum(row_counts.values()):
                raise ValueError(f"{tsv.name}:{line}: count {total} != Σ sources {list(row_counts.values())}")
            yield line, row, row_counts


def load_model(
    records: list[DictionaryRecord],
    unigrams_tsv: Path = UNIGRAMS_TSV,
    alpha: float = ALPHA,
) -> WalkerModel:
    """Counts per model word; fails on a malformed or unmatched TSV row."""
    word_by_row = {(r.hanzi, r.tl): model_word(r) for r in records if r.hanzi}
    per_source: dict[ModelWord, dict[str, int]] = {}
    for line, row, row_counts in _source_count_rows(unigrams_tsv, ("hanji", "tl", "count")):
        word = word_by_row.get((row["hanji"], row["tl"]))
        if word is None:
            raise ValueError(f"{unigrams_tsv.name}:{line}: {row['hanji']}/{row['tl']} is not a dictionary record")
        if word in per_source:
            raise ValueError(f"{unigrams_tsv.name}:{line}: second row for model word {word}")
        per_source[word] = row_counts
    return model_from_counts(per_source, len({model_word(r) for r in records}), alpha)


@dataclass(frozen=True)
class BigramCounts:
    """Cross-word pair counts per previous model word (`weighted_count`) — the walker's bigram
    (`docs/architecture/bigram-lm-roadmap.md` D6).

    p(w₂|w₁) = max(c(w₁,w₂) − D, 0) / C(w₁) + D·N(w₁)/C(w₁) · p_uni(w₂), interpolated absolute
    discounting; C = Σ continuation counts, N = distinct continuations.
    """

    followers: dict[ModelWord, dict[ModelWord, int]]
    discount: float = BIGRAM_DISCOUNT

    @cached_property
    def totals(self) -> dict[ModelWord, int]:
        """C(w₁) per previous word."""
        return {previous: sum(counts.values()) for previous, counts in self.followers.items()}

    def conditional_cost(self, previous: ModelWord, word: ModelWord, unigram_cost: float) -> float:
        """−ln p(word | previous) in nats; `unigram_cost` (−ln p_uni) when `previous` has no continuation."""
        total = self.totals.get(previous, 0)
        if total == 0:
            return unigram_cost
        followers = self.followers[previous]
        seen = max(followers.get(word, 0) - self.discount, 0.0) / total
        backoff = self.discount * len(followers) / total * math.exp(-unigram_cost)
        return -math.log(seen + backoff)


def load_bigrams(
    records: list[DictionaryRecord],
    bigrams_tsv: Path = BIGRAMS_TSV,
    discount: float = BIGRAM_DISCOUNT,
) -> BigramCounts:
    """Pair counts per model word; rows whose spellings share a model word are summed. Fails on a
    malformed or unmatched TSV row."""
    word_by_row = {(r.hanzi, r.tl): model_word(r) for r in records if r.hanzi}
    followers: dict[ModelWord, dict[ModelWord, int]] = defaultdict(dict)
    fixed = ("prev_hanji", "prev_tl", "next_hanji", "next_tl", "count")
    for line, row, row_counts in _source_count_rows(bigrams_tsv, fixed):
        previous = word_by_row.get((row["prev_hanji"], row["prev_tl"]))
        word = word_by_row.get((row["next_hanji"], row["next_tl"]))
        if previous is None or word is None:
            raise ValueError(f"{bigrams_tsv.name}:{line}: a word of the pair is not a dictionary record")
        count = weighted_count(row_counts)
        if count > 0:
            followers[previous][word] = followers[previous].get(word, 0) + count
    return BigramCounts(dict(followers), discount)


def word_frequencies(
    records: list[DictionaryRecord], mandarin_tsv: Path = MANDARIN_WORDS_TSV
) -> dict[ModelWord, float]:
    """`f(w)` per model word with a hanzi spelling."""
    with mandarin_tsv.open(encoding="utf-8", newline="") as f:
        mandarin = {row["hanji"]: float(row["per_million"]) for row in csv.DictReader(f, delimiter="\t")}
    frequencies: dict[ModelWord, float] = {}
    for record in records:
        if record.hanzi:
            word = model_word(record)
            frequencies[word] = max(
                frequencies.get(word, 1.0),
                record.frequency or 0,
                mandarin.get(record.hanzi, 0.0) * MANDARIN_FREQUENCY_SCALE,
            )
    return frequencies


def price_words(
    counts: Mapping[ModelWord, int], frequencies: Mapping[ModelWord, float], alpha: float
) -> Callable[[ModelWord], float]:
    """`−ln p(w)` in nats (module header) for the words of `frequencies`."""
    tokens = sum(counts.values())
    if tokens == 0:
        raise ValueError("no corpus counts: the walker model needs at least one")
    counted = sum(1 for count in counts.values() if count > 0)
    shared = alpha * counted / sum(frequencies.values())

    def cost(word: ModelWord) -> float:
        return -math.log((max(counts.get(word, 0) - alpha, 0.0) + shared * frequencies[word]) / tokens)

    return cost


def record_costs(
    records: list[DictionaryRecord], model: WalkerModel, mandarin_tsv: Path = MANDARIN_WORDS_TSV
) -> list[int]:
    """`walker_cost` per record, in rowid order."""
    cost = price_words(model.counts, word_frequencies(records, mandarin_tsv), model.alpha)
    costs = [round(cost(model_word(r)) * MILLI_NATS) if r.hanzi else model.hanzi_less_cost for r in records]
    if max(costs) > MAX_WALKER_COST:
        raise ValueError(f"walker cost {max(costs)} exceeds u16")
    return costs


def stats_text(records: list[DictionaryRecord], model: WalkerModel, costs: list[int]) -> str:
    """`output/walker_lm_stats.txt`: the model's parameters and the cost distribution."""
    ordered = sorted(costs)

    def percentile(q: float) -> int:
        return ordered[min(len(ordered) - 1, int(q * len(ordered)))]

    counted = sum(1 for r in records if model.counts.get(model_word(r), 0) > 0)
    lines = [
        f"alpha={model.alpha!r}",
        f"held_out={HELD_OUT_SOURCE}",
        "model_word=(hanzi, tl_num.lower())",
        f"tokens_N={model.tokens}",
        f"vocabulary_V={model.vocabulary}",
        f"records={len(records)}",
        f"records_with_count={counted}",
        f"unseen_cost={model.unseen_cost}",
        f"cost_min={ordered[0]}",
        f"cost_p10={percentile(0.10)}",
        f"cost_p50={percentile(0.50)}",
        f"cost_p90={percentile(0.90)}",
        f"cost_max={ordered[-1]}",
    ]
    return "\n".join(lines) + "\n"
