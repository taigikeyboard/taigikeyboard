# -*- coding: utf-8 -*-
"""Shared constants + helpers for dictionary build scripts.

Each build script needs the same BASE_DIR / OUTPUT_DIR / logger / build
id, so centralise here. Scripts import from this module instead of
rebuilding the boilerplate prelude.
"""

from __future__ import annotations

import gzip
import io
import sys
import zlib
from collections.abc import Iterable
from pathlib import Path
from typing import TextIO

BASE_DIR = Path(__file__).resolve().parent.parent
OUTPUT_DIR = BASE_DIR / "output"
LOG_DIR = BASE_DIR / "logs"
MERGED_CSV = OUTPUT_DIR / "dictionary.csv"
SHARED_DATA_DIR = BASE_DIR / "shared" / "data"
# Segmented corpus word counts (`build.corpus_bigrams`); the walker model's input.
UNIGRAMS_TSV = SHARED_DATA_DIR / "word_unigrams.tsv"
# Cross-word pair counts from the same pass: association.bin word keys + the walker bigram.
# Gzipped: every pair is kept, one per line, and the plain text is over 90 MB.
BIGRAMS_TSV = SHARED_DATA_DIR / "word_bigrams.tsv.gz"
# Column of `BIGRAMS_TSV` that holds the Mandarin pairs.
MANDARIN_SOURCE = "mandarin"
# Mandarin counts on our dictionary's words (`build.mandarin_counts`).
MANDARIN_WORDS_TSV = SHARED_DATA_DIR / "mandarin_words.tsv"
MANDARIN_PAIRS_TSV = SHARED_DATA_DIR / "mandarin_pairs.tsv"
# Walker model smoothing α (`build.walker_lm`); here because `build_id` hashes it.
# α is taken off every counted word and shared out over the whole vocabulary by
# dictionary frequency. 0.5 replaced a flat add-10 on 2026-12-25, together with a walk
# that compares homophones in context (docs/architecture/bigram-lm-roadmap.md D8).
WALKER_ALPHA = 0.5
# Walker bigram absolute discount D (`build.walker_lm`); here because `build_id` hashes it.
# 0.75 = the usual single-discount KN value; the 2026-10-30 gold-set spike moved by ≤ 1 item
# across {0.5, 0.75, 0.9} (docs/architecture/bigram-lm-roadmap.md D6).
WALKER_BIGRAM_DISCOUNT = 0.75
# What `build.walker_lm` multiplies a source's counts and the Mandarin rates by; hashed too.
WALKER_SOURCE_WEIGHTS = {"taigilyrics": 0.25, "ungian_guliau_supin": 0.25}
WALKER_MANDARIN_SCALE = 10

# Build scripts live under dictionary/build/; importing common.* requires
# dictionary/ on sys.path. Each build script calls this once at import time.
if str(BASE_DIR) not in sys.path:
    sys.path.insert(0, str(BASE_DIR))


def build_id() -> int:
    """The u32 written into the `build_ts` header slot of both binaries.

    CRC-32 of the merged `output/dictionary.csv` — the input both
    `dictionary.bin` and `association.bin` are built from — chained over the
    walker model's inputs: `word_bigrams.tsv.gz` (both binaries read it),
    `word_unigrams.tsv`, `mandarin_words.tsv`, α, D, the source
    weights and the Mandarin scale (only `dictionary.bin` reads them). So the
    same inputs always produce byte-identical binaries, a model change changes
    the id, and the two binaries of one build always carry the same value. It
    was `time.time()`, which made every rebuild differ from the committed
    artifact even when nothing else had changed. The engine stores the slot
    but never reads it.
    """
    checksum = zlib.crc32(MERGED_CSV.read_bytes())
    checksum = zlib.crc32(UNIGRAMS_TSV.read_bytes(), checksum)
    checksum = zlib.crc32(MANDARIN_WORDS_TSV.read_bytes(), checksum)
    checksum = zlib.crc32(BIGRAMS_TSV.read_bytes(), checksum)
    parameters = (
        f"alpha={WALKER_ALPHA!r} discount={WALKER_BIGRAM_DISCOUNT!r} "
        f"weights={WALKER_SOURCE_WEIGHTS!r} mandarin={WALKER_MANDARIN_SCALE!r}"
    )
    return zlib.crc32(parameters.encode(), checksum)


def read_tsv(path: Path) -> TextIO:
    """A TSV opened for `csv` reading; gzipped when its name ends in `.gz`."""
    if path.suffix == ".gz":
        return gzip.open(path, "rt", encoding="utf-8", newline="")
    return path.open(encoding="utf-8", newline="")


def write_tsv(path: Path, lines: Iterable[str]) -> None:
    """Write lines, gzipped when the name ends in `.gz`; the gzip header carries no name or time, so equal rows give equal bytes."""
    with path.open("wb") as raw:
        if path.suffix != ".gz":
            raw.writelines(f"{line}\n".encode() for line in lines)
            return
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as packed:
            with io.BufferedWriter(packed) as out:
                out.writelines(f"{line}\n".encode() for line in lines)
