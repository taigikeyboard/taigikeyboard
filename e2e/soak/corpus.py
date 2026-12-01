"""Random clauses for the soak run, read from corpus/ at run time.

Nothing here is copied into the repository: the 教典 sentences are CC BY-ND
and the articles belong to their authors (corpus/README.md § Licensing), so
the plan reads them when it is built and the report quotes at most one
clause per finding.

Every clause carries romanization the planner can turn into keys. Pools:

| Pool | Source | Romanization | `exact` |
|---|---|---|---|
| `article` | taigi-typing/articles.js, `type: "mapped"` | TL marks | yes |
| `sentence` | taigi-typing/exampleSentences.js (教典) | TL marks | yes |
| `corpus` | taigi-corpus POJ-parallel prose + all-romanized news | POJ / TL, digits or marks, old spellings | no |

`exact` = the expected romanization can be compared character for
character; old corpus spellings (`chh`, `oa`, `e5`) make a mismatch there
ambiguous, so a corpus clause only checks that typing it commits and never
breaks.
"""

from __future__ import annotations

import functools
import json
import random
import re
from dataclasses import dataclass
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
TYPING_DIR = REPO_ROOT / "corpus" / "taigi-typing"
CORPUS_DIR = REPO_ROOT / "corpus" / "taigi-corpus" / "data" / "normalized"

# Clause boundaries: full- and half-width sentence punctuation and newlines.
CLAUSE_SPLIT = re.compile(r"[，。；：！？,.;:!?「」『』（）()\n]+")
# A clause worth typing: 2–12 romanized syllables (a syllable = letters
# with an optional digit tone), nothing but romanization, hyphens and spaces.
SYLLABLE = re.compile(r"[^\W\d_]+\d?", re.UNICODE)
ROMAN_ONLY = re.compile(r"^[A-Za-z0-9\u00c0-\u024f\u1e00-\u1eff\u0300-\u036f\u0358\u207f\u1d3a\s'-]+$")
MIN_SYLLABLES, MAX_SYLLABLES = 2, 12
# ASCII POJ writes the nasal ⁿ as a capital N after the vowel (`seN`, `koh-iuN7`,
# `hoNh`); the converter reads only ⁿ, so the plan would type `sen` / `iun`.
# Lowercase vowels only: all-caps titles (`TIUN`, `AN-HIOH`) stay as written.
ASCII_POJ_NASAL = re.compile(r"(?<=[aeiou\u0300-\u036f])N(?=h?(?![A-Za-z]))")
# taigi-corpus sources with full romanization: (file, field, from-system).
# `text` = the document is romanization; `parallel_poj` = metadata field.
CORPUS_SOURCES = (
    ("kipsupin_2009.jsonl", "parallel_poj", "poj"),
    ("nmtl_dadwt.jsonl", "parallel_poj", "poj"),
    ("khinhoan_pojbh.jsonl", "parallel_poj", "poj"),
    ("icorpus.jsonl", "text", "poj"),
    ("ungian_guliau_supin.jsonl", "text", "poj"),
)
# Documents read per corpus file — enough variety for one run without
# reading half a gigabyte.
CORPUS_DOCS_PER_FILE = 400


@dataclass(frozen=True)
class Clause:
    pool: str  # article / sentence / corpus
    source: str  # "<file>#<doc>:<clause index>" — enough to find it again
    title: str
    romanization: str  # as written in the source
    system: str  # tl / poj
    hanji: str  # aligned Hanji when the source has it, else ""
    exact: bool


def clauses_of(text: str) -> list[str]:
    return [part.strip() for part in CLAUSE_SPLIT.split(text) if part.strip()]


def typeable(roman: str) -> bool:
    # A digit not right after a letter is a number ("1 e5"), not a tone.
    if re.search(r"(?<![^\W\d_])\d", roman):
        return False
    return bool(ROMAN_ONLY.match(roman)) and MIN_SYLLABLES <= len(SYLLABLE.findall(roman)) <= MAX_SYLLABLES


def sentence_clauses() -> list[Clause]:
    """教典 example sentences, the way .claude/skills/dogfood/pick.py reads them."""
    text = (TYPING_DIR / "exampleSentences.js").read_text(encoding="utf-8")
    body = text[text.index("=") + 1: text.rindex("]") + 1]
    groups = json.loads(re.sub(r",\s*([\]}])", r"\1", body))
    out: list[Clause] = []
    for group_index, group in enumerate(groups):
        for entry_index, entry in enumerate(group if isinstance(group, list) else [group]):
            hanji_parts = clauses_of(entry.get("hanji", ""))
            for clause_index, roman in enumerate(clauses_of(entry.get("tailo", ""))):
                if typeable(roman):
                    hanji = hanji_parts[clause_index] if len(hanji_parts) == len(clauses_of(entry["tailo"])) else ""
                    out.append(Clause("sentence", f"exampleSentences.js#{group_index}.{entry_index}:{clause_index}",
                                      entry.get("dic_url", ""), roman, "tl", hanji, True))
    return out


# One article object starts at `id:`; its fields are read one by one, since
# their order and the optional ones (`new`, `tags`) vary between articles.
ARTICLE_START = re.compile(r"^\s*id:\s*(\d+),", re.M)


def article_field(chunk: str, name: str) -> str:
    found = re.search(rf"\b{name}:\s*(?:\"([^\"]*)\"|`([^`]*)`)", chunk)
    return (found.group(1) or found.group(2) or "") if found else ""


def article_clauses() -> list[Clause]:
    text = (TYPING_DIR / "articles.js").read_text(encoding="utf-8")
    starts = list(ARTICLE_START.finditer(text))
    out: list[Clause] = []
    for number, start in enumerate(starts):
        chunk = text[start.start(): starts[number + 1].start() if number + 1 < len(starts) else len(text)]
        if article_field(chunk, "type") != "mapped":
            continue
        article_id, title = start.group(1), article_field(chunk, "title")
        hanji, tailo = article_field(chunk, "hanji"), article_field(chunk, "tailo")
        roman_lines, hanji_lines = tailo.strip().splitlines(), hanji.strip().splitlines()
        aligned = len(roman_lines) == len(hanji_lines)
        index = 0
        for line_no, line in enumerate(roman_lines):
            roman_parts = clauses_of(line)
            hanji_parts = clauses_of(hanji_lines[line_no]) if aligned else []
            for part_no, roman in enumerate(roman_parts):
                if typeable(roman):
                    hanji_clause = hanji_parts[part_no] if len(hanji_parts) == len(roman_parts) else ""
                    out.append(Clause("article", f"articles.js#{article_id}:{index}", title, roman, "tl", hanji_clause, True))
                index += 1
    return out


@functools.cache
def corpus_lines(path: Path) -> list[str]:
    """A corpus file's documents, read once per process (every target's plan samples them)."""
    with path.open(encoding="utf-8") as lines:
        return lines.readlines()


def corpus_clauses(rng: random.Random) -> list[Clause]:
    """A random sample of each romanized taigi-corpus source; empty when the
    opt-in submodule is not checked out."""
    out: list[Clause] = []
    for file_name, field, system in CORPUS_SOURCES:
        path = CORPUS_DIR / file_name
        if not path.exists():
            continue
        documents = corpus_lines(path)
        for line in rng.sample(documents, min(CORPUS_DOCS_PER_FILE, len(documents))):
            document = json.loads(line)
            metadata = document.get("metadata") or {}
            if "parallel-status:mismatched" in str(metadata.get("tags", "")):
                continue
            roman = document.get("text", "") if field == "text" else metadata.get(field, "")
            title = str(metadata.get("title", ""))
            roman = roman or ""
            if system == "poj":
                roman = ASCII_POJ_NASAL.sub("ⁿ", roman)
            for index, clause in enumerate(clauses_of(roman)):
                if typeable(clause):
                    out.append(Clause("corpus", f"{file_name}#{document['id']}:{index}", title, clause, system, "", False))
    return out


def load_pools(rng: random.Random) -> dict[str, list[Clause]]:
    return {"article": article_clauses(), "sentence": sentence_clauses(), "corpus": corpus_clauses(rng)}
