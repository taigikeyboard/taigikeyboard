# Han-Lo usage in 台文通訊BONG報 (tsbp)

> **Type**: Research report (frozen snapshot)
> **Question**: in published Han-Lo (Hanji + romanization) text, which words are written in romanization and which in Hanji — and is the choice regular enough for an IME to pick the script per word automatically?
> **Related**: [`../references/auto-conversion-reference.md`](../references/auto-conversion-reference.md) (automatic whole-sentence conversion) · [`../architecture/bigram-lm-roadmap.md`](../architecture/bigram-lm-roadmap.md) (word bigrams over `(漢字, canonical-TL)`)

## Summary

- Han-Lo writing has a **fixed core and a free tail**. The 300 most frequent romanized words cover 80 % of all romanized word tokens; the remaining 19,000 word types share the last 20 %.
- The core is **function words, particles and words whose standard Hanji is rare or unknown to readers** (`ê`, `tī`, `kap`, `mā`, `koh`, `hōo`, `leh`, `in`, `bē`, `bat`, `án-ne`, `ē-tàng` …). Content words stay in Hanji (`是` 29,735 vs `sī` 1,527).
- "There is a standard Hanji" does **not** decide it: 275 of the top 300 romanized readings match a 教典 main-form Hanji row in our dictionary (matched by reading only, so an upper bound), and the articles declare they use 教育部推薦漢字 — the authors still write these words in romanization.
- A middle band appears both ways in large numbers (`ài` / 愛, `ē` / 會, `ná` / 若). The choice there follows **context — word sense and part of speech — more than the author**: modal `ài` ("must") is romanized, 愛 "love / like" stays Hanji. The neighbouring words predict the script better than a per-word default or the article's own habit (§ Context dependence).
- Where this applies: only the opt-in **Hàn-Lô lām** mode (`AppConfig.han_lo_mixed`), which already treats a word's Hanji and its romanization as two independent words — the romanization twin `(canonical-TL, canonical-TL)` has its own weight and prior and competes in the walker's whole-sentence path (`engine/lexicon/src/continuous/han_lo.rs:1-29`). The default **Hanji–Romanization Pairing** (漢羅對應) keeps one `(漢字, TL)` pair per word with a manual script switch; there, automatic conversion means choosing the word only (maintainer, 2026-12-07).
- Gap these counts fill: the twin's prior is a flat `ROMAN_TWIN_COST_PENALTY` = 1000 milli-nats ("no Han-Lo corpus prices it yet", `han_lo.rs:38-41`), lifted only for the 499 LKK-recommended romanization words (`LKK_ROMAN_COST_BONUS`). 152 of the top 300 tsbp romanized words are LKK words; the rest (`ē-sái`, `mi̍h`, POJ spellings such as `hō͘`, `chit`) and the graded middle band (`ài`, `beh`) have no price beyond the flat penalty.

## Inputs

| Input | Revision |
| --- | --- |
| `corpus/taigi-corpus` `data/normalized/tsbp.jsonl` (2,265 articles, 2012–2026) | `3fbb7bb03a726cd4fbc4ed3602114ebb6f7d198d` |
| `dictionary/output/dictionary.csv` (reading → Hanji lookup) | `b200f4fea` |

License: `sources/tsbp/source.yaml` records the license as `unknown` and says reuse needs the editors' permission before any public release. Only derived counts are quoted here.

## Method

1. Cut each article at its donation footer (`歡迎捐款贊助`) and remove URLs.
2. A romanized word = a run of Latin letters (with tone diacritics, `ⁿ`, `·`) joined by `-` / `--`; NFC, lower-cased, `--` folded to `-`. TL and POJ spellings are **not** unified (`tsit` and `chit` count separately).
3. Each romanized word is looked up by TL and POJ reading in `dictionary.csv`.
4. Article orthography declarations (`本文使用…`) are counted from the raw text.

Scripts: Appendix A (counts), Appendix B (context test). Hanji counts below are plain substring counts over the whole text, so a Hanji with several readings (`會` hōe / ē, `若` ná / nā / ji̍k) is over-counted; treat them as order-of-magnitude.

## Results

### Volume

| Measure | Value |
| --- | ---: |
| Hanji characters | 1,472,872 |
| Romanized word tokens | 394,966 |
| Romanized word types | 19,298 |
| Romanized tokens with no Hanji row in the dictionary (names, foreign words, `siraya`, `guaraní`, `youtube`) | 4.7 % |

### Concentration

| Top N romanized word types | Share of romanized tokens |
| ---: | ---: |
| 20 | 48.8 % |
| 50 | 62.4 % |
| 100 | 70.8 % |
| 300 | 79.9 % |
| 1,000 | 87.0 % |

### Top 40 romanized words (token count)

ê 71,650 · tī 11,498 · ē 8,106 · kā 7,884 · kap 7,845 · mā 7,598 · lóng 7,565 · koh 7,195 · beh 7,111 · kah 6,615 · hōo 6,250 · tsit 6,198 · m̄ 5,720 · leh 5,666 · lán 5,199 · in 4,813 · bē 4,387 · ài 3,995 · hit 3,826 · khah 3,819 · ah 3,704 · tsiah 3,315 · án-ne 2,677 · m̄-koh 2,633 · ē-tàng 2,476 · tsiânn 2,418 · tńg 2,198 · hō͘ 2,162 · ná 2,100 · bong 2,026 · iáu 2,009 · tsiok 1,933 · tse 1,617 · kám 1,600 · bat 1,567 · sī 1,527 · iah 1,442 · thang 1,416 · chit 1,404 · mi̍h 1,356

(`bong` is mostly the magazine's own name, 台文通訊BONG報.)

### Same word, both scripts

| Word | Romanized tokens | Hanji (substring) | Reading |
| --- | ---: | ---: | --- |
| ê / 的 | 71,650 | 1,062 | romanization |
| ū / 有 | 1,085 | 19,497 | Hanji |
| sī / 是 | 1,527 | 29,735 | Hanji |
| beh / 欲·要 | 7,111 | 2,388 (要) | mixed |
| ài / 愛 | 3,995 | 2,066 | mixed |

### Orthography declarations

| Declaration (`本文使用…`) | Articles |
| --- | ---: |
| 教育部推薦漢字kap台羅 | 659 |
| 教育部推薦漢字kap臺灣閩南語羅馬字拼音方案 | 487 |
| 教育部推薦漢字kap傳統白話字 | 153 |
| 白話字 / 傳統白話字 (romanization only) | 92 |

Spelling variants of the same declaration (`kah`, `方案`, spacing) add about 40 more. TL and POJ articles are mixed in one corpus, so any per-word statistic needs `taigi-converter` normalization to canonical TL first (Core Principle #3, #6).

### Context dependence

Eleven single-Hanji words written both ways (愛 ài, 欲 beh, 攏 lóng, 閣 koh, 猶 iáu, 嘛 mā, 佇 tī, 咱 lán, 較 khah, 毋 m̄, 予 hōo). Train on even-numbered articles, test on odd ones (35,403 test occurrences). Each predictor takes the majority script of its key in training; a key seen fewer than 5 times backs off to the per-word default. "Article style" is the article's own majority for the word, leaving the current occurrence out.

| Predictor | All 11 | 愛 / ài | 猶 / iáu | 攏 / lóng | 較 / khah |
| --- | ---: | ---: | ---: | ---: | ---: |
| Romanized share (test) | 95.3 % | 65.7 % | 86.6 % | 96.2 % | 95.6 % |
| Per-word default (no context) | 95.3 % | 65.7 % | 86.6 % | 96.2 % | 95.6 % |
| + previous token | 97.2 % | 82.9 % | 86.6 % | 98.9 % | 98.7 % |
| + next token | 96.9 % | 79.4 % | **99.5 %** | 96.2 % | 96.7 % |
| + previous and next token | **97.3 %** | **83.1 %** | 90.8 % | 98.9 % | 98.7 % |
| Article style | 95.9 % | 72.8 % | 84.3 % | 95.7 % | 95.5 % |

What the context encodes (most frequent neighbours by script):

| Word | Hanji when | Romanized when |
| --- | --- | --- |
| 愛 / ài | 愛 = love / like, or inside a word: 無愛, 上愛, 戀愛, 愛情, 愛食 | modal "must / need": `ài 有`, `ài 用`, `ài 去`, `定ài`, `就ài`, `嘛ài` |
| 猶 / iáu | inside a word: 猶原, 猶太 | adverb "still / not yet": `iáu 是`, `iáu 未`, `iáu 有`, `iáu 無` |

- Half of the effect is **word identity** (猶原, 戀愛 are words of their own); the engine's lattice already segments into words, so the `(漢字, TL)` of the word carries it.
- The other half is **sense within one word** (modal `ài` vs 愛 "love"), which needs the neighbouring words.
- The author's habit (article style) explains less than the neighbours do.

### Earlier experiment: `taigi-hanlo-converter`

A 2026-04 experiment (private repository `taigikeyboard/taigi-hanlo-converter`, `8d51758`) trained HAN / LO token classifiers (char-BiLSTM, DistilBERT) on tsbp and reported 99.92–99.99 % accuracy. The figure does not measure the task:

- Training input is the original Han-Lo text; every Hanji is labelled HAN and every Latin token LO (`model/tokenizer.py:21-56`), so the model only has to detect Latin script.
- No training example has a Hanji labelled LO, so on all-Hanji input the model has nothing to learn the conversion from.
- The Python conversion path (`_to_hanlo`) never calls the model — it is a dictionary lookup (`model/convert.py:92-157`); the web path runs the model and lets dictionary rules override it (`web/src/onnx-converter.js:47-55`).

Correct setup: neutralize the input — map every romanized token back to its `(漢字, TL)` word so the input no longer shows the script — and keep the written script as the label. That input is what the engine's walker already has for every word of a composition.

### Implication for Hàn-Lô lām

Today a romanization twin shares its Hanji sibling's bundled previous-word context hit (`engine/lexicon/src/continuous/han_lo.rs:13-17`), so context cannot pick the script. A script-aware context table — `(word, previous word, next word) → script`, backing off to the word — is the smallest model that captures the measured gain, fits in Rust and on mobile, and leaves segmentation untouched (twins compete only within their own reading span). A neural classifier is worth trying only if an evaluation set shows a gap the table leaves.

## Open questions

- Does the same core hold in other Han-Lo sources (`ungian_guliau_supin`, `kipsupin_2009`)? This report covers tsbp only.
- The context test covers 11 single-Hanji words with tokens as neighbours; a word-level test needs the Hanji side segmented (an evaluation set with `(漢字, TL)` per word).
- Whether a user's own picks should be keyed on context too (BopoMola keys learning on the preceding Hanji, `auto-conversion-reference.md` §2).
- Reuse permission for tsbp-derived counts in a shipped artifact.

## Appendix A — usage counts

Run: `python3 -I hanlo_stats.py corpus/taigi-corpus/data/normalized/tsbp.jsonl dictionary/output/dictionary.csv out.tsv`

```python
import csv, json, re, sys, unicodedata
from collections import Counter, defaultdict

jsonl, dict_csv, out_path = sys.argv[1:4]
LATIN = r"[A-Za-zÀ-ɏḀ-ỿ̀-ͯⁿ͘·]"
WORD = re.compile(rf"{LATIN}+(?:-{{1,2}}{LATIN}+)*")
HAN = re.compile(r"[㐀-鿿\U00020000-\U0002FFFF]")
URL = re.compile(r"https?://\S+|www\.\S+")
DECL = re.compile(r"本文使用([^。\n]{2,40})")

def norm(s):
    return unicodedata.normalize("NFC", s).lower().strip("-").replace("--", "-")

raw = [json.loads(l)["text"] for l in open(jsonl, encoding="utf-8")]
texts = [URL.sub(" ", t.split("歡迎捐款贊助")[0]) for t in raw]
decl = Counter(m.group(1).strip() for t in raw for m in DECL.finditer(t))
full = "\n".join(texts)

roman = Counter()
for t in texts:
    for m in WORD.finditer(unicodedata.normalize("NFC", t)):
        w = norm(m.group())
        if any(c.isalpha() for c in w):
            roman[w] += 1

by_reading = defaultdict(list)
for r in csv.DictReader(open(dict_csv, encoding="utf-8")):
    if HAN.search(r["hanzi"]):
        key = (r["kautian_main"] == "True", int(r["frequency"] or 0))
        for col in ("tl", "poj"):
            if rd := norm(r[col]):
                by_reading[rd].append((key, r["hanzi"], r["kautian_main"] == "True"))

with open(out_path, "w", encoding="utf-8") as f:
    f.write("roman\troman_count\ttop_hanji\tkautian_main\thanji_substring_count\n")
    for w, n in roman.most_common():
        cands = sorted(set(by_reading.get(w, [])), reverse=True)
        hz, kt = (cands[0][1], cands[0][2]) if cands else ("", False)
        f.write(f"{w}\t{n}\t{hz}\t{kt}\t{full.count(hz) if hz else 0}\n")

print(decl.most_common(12), len(HAN.findall(full)), sum(roman.values()), len(roman))
```

## Appendix B — context test

Run: `python3 -I context_test.py corpus/taigi-corpus/data/normalized/tsbp.jsonl`

```python
import json, re, sys, unicodedata
from collections import Counter, defaultdict

PAIRS = {"愛": "ài", "欲": "beh", "攏": "lóng", "閣": "koh", "猶": "iáu",
         "嘛": "mā", "佇": "tī", "咱": "lán", "較": "khah", "毋": "m̄", "予": "hōo"}
ROM2HAN = {v: k for k, v in PAIRS.items()}
LATIN = r"[A-Za-zÀ-ɏḀ-ỿ̀-ͯⁿ͘·]"
TOK = re.compile(rf"{LATIN}+(?:-{{1,2}}{LATIN}+)*|[㐀-鿿]|[^\s]")
URL = re.compile(r"https?://\S+|www\.\S+")

def toks(t):
    t = unicodedata.normalize("NFC", URL.sub(" ", t.split("歡迎捐款贊助")[0]))
    return [m.group().lower() for m in TOK.finditer(t)]

def events(tokens):
    for i, t in enumerate(tokens):
        if t in PAIRS:
            w, y = t, "H"
        elif t in ROM2HAN:
            w, y = ROM2HAN[t], "L"
        else:
            continue
        prev = tokens[i - 1] if i else "<s>"
        nxt = tokens[i + 1] if i + 1 < len(tokens) else "</s>"
        # neutralize a neighbour that is itself a target word
        prev = ROM2HAN.get(prev, prev); nxt = ROM2HAN.get(nxt, nxt)
        yield w, prev, nxt, y

arts = [json.loads(l)["text"] for l in open(sys.argv[1], encoding="utf-8")]
train, test = [], []
for i, a in enumerate(arts):
    ev = list(events(toks(a)))
    (train if i % 2 == 0 else test).append(ev)

def table(keyf):
    c = defaultdict(Counter)
    for art in train:
        for e in art:
            c[keyf(e)][e[3]] += 1
    return c

A = table(lambda e: e[0]); B = table(lambda e: (e[0], e[1]))
C = table(lambda e: (e[0], e[2])); D = table(lambda e: (e[0], e[1], e[2]))
MIN = 5
def pick(c, k):
    return c[k].most_common(1)[0][0] if k in c and sum(c[k].values()) >= MIN else None

per = defaultdict(lambda: Counter())
for art in test:
    art_cnt = defaultdict(Counter)
    for e in art:
        art_cnt[e[0]][e[3]] += 1
    for e in art:
        w, p, n, y = e
        a = pick(A, w) or "H"
        b = pick(B, (w, p)) or a
        cc = pick(C, (w, n)) or a
        d = pick(D, (w, p, n)) or b
        loo = art_cnt[w].copy(); loo[y] -= 1
        s = loo.most_common(1)[0][0] if sum(loo.values()) > 0 else a
        for name, pred in (("A", a), ("B", b), ("C", cc), ("D", d), ("S", s)):
            per[w][name] += pred == y
            per["ALL"][name] += pred == y
        per[w]["n"] += 1; per["ALL"]["n"] += 1
        per[w]["L"] += y == "L"; per["ALL"]["L"] += y == "L"

print("word  n  roman%  A:prior  B:+prev  C:+next  D:+both  S:article-style")
for w in list(PAIRS) + ["ALL"]:
    r = per[w]; n = r["n"]
    if not n: continue
    print(f"{w} {n:6d} {r['L']/n:6.1%} " + " ".join(f"{r[k]/n:7.1%}" for k in "ABCDS"))
```
