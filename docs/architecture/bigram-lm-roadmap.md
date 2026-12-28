# Bigram Language Model — Roadmap

> **Type**: Design record
> **Keywords**: `bigram`, `language model`, `next-word`, `association.bin`, `taigi-corpus`, `lattice`, `walker`, `prediction`
> **Status**: Done — P3–P6 shipped (D6 merged 2026-10-30, #563–#565); D8 (2026-12-25) replaces D6's cost rule and adopts P7; D9 adds Han-Lo prose to the counts; D7 cut. Unscheduled leftovers are in § Techniques not in this roadmap.

---

## Summary

- **Goal**: a **cross-word bigram model** built from running Taiwanese text replaces the old dictionary-word-completion next-word table (intra-word character pairs, `台→灣`), and the same data re-ranks composing candidates by the previous word.
- **Shape**: offline pair-count build (checked-in TSV) → `association.bin` v2 (word-keyed entries, char-keyed entries kept for backspace) → engine next-word looks up the word key → composing re-rank by previous word → conditional bigram in the lattice walker, which also chooses each word's homophone (D6, D8).
- **Two tracks, different risk**: the next-word track stays inside `engine/nextword` + `engine/dispatch/src/predict.rs`; the composing track touches whole-sentence ranking and needs `/code-review` + golden re-checks.
- Mainstream IME comparison (who puts a bigram in the walker, smoothing, caps): [`docs/references/mainstream-ime-comparison.md`](../references/mainstream-ime-comparison.md).

---

## Design

### D1 — Model: word bigrams over `(漢字, canonical-TL)` tokens

- Token identity = `(hanji, canonical TL)` (Core Principle #6). Two count files: `c(w₁, w₂)` across a **word boundary** and `c(w₁)` (unigram from the same running text — distinct from the dictionary `frequency` column, which is a lexicon weight).
- Sentence punctuation `。！？.!?`, line end and clause punctuation `，、；：` break the chain; the next-word context rule breaks on the same marks (`behavioral-invariants.md` §40). There is no sentence-start key.
- A token that is **not** a dictionary `(hanji, tl)` row breaks the chain: a next-word suggestion must be a word the engine can commit with its reading (librime-predict likewise keeps only lexicon words).
- **Scoring — next-word track**: within one key, order by `count`, top-K per key, min count 2 (librime-predict `make_predict_data` pruning). No smoothing: the list is per-key. **Source priority**: bundled score is capped at `DICT_SCORE_CAP` = 250, below `LEARNING_BONUS` (300), so every user row outranks every bundled row (`behavioral-invariants.md` §8 "always", not "at equal count").
- **Scoring — composing track**: ordering only (D5); the walker's own term is the conditional cost of D8.

### D2 — Build location: this repository, checked-in intermediate

- **Corpus intake stays in `taigi-corpus`** (ingest, normalize, manifest; its "no tokenization" principle keeps alignment out of it). Alignment line N of `text` ↔ line N of `parallel_poj`.
- **Alignment + counting live here**: `dictionary/build/corpus_bigrams.py` reads `corpus/taigi-corpus/data/normalized/*.jsonl` and `corpus/taigi-typing/articles.js` directly (only derived counts are committed, never text), with `dictionary/output/dictionary.csv` as the token whitelist. Romanization goes through `taigi-converter` (Core Principle #3), never a hand-rolled table.
- Output = `dictionary/shared/data/word_bigrams.tsv.gz` (`prev_hanji, prev_tl, next_hanji, next_tl, count`, one raw-count column per source) + `word_unigrams.tsv`, **committed**, regenerated on demand when the opt-in submodule is checked out (same pattern as `char_freq_merged.txt`; provenance row in `docs/SOURCES.md`). `make dict` therefore works without the 670 MB submodule and `association.bin` stays reproducible.
- Alignment — "1 hanji = 1 syllable" is measured per source, not assumed:
  1. Split the paragraph pair into sentences on shared punctuation; keep a sentence only when both sides split into the same count.
  2. TL side: normalize through `taigi-converter`; split on spaces; strip punctuation; `--` (khin-siann) stays attached to the preceding word.
  3. Hanji side: assign characters to TL words by syllable count; a hanlo Latin run is an **anchor** that must equal its TL word verbatim, otherwise the sentence is dropped. Totals differ → dropped.
  4. Whitelist each `(hanji, tl)` against `dictionary.csv`; an OOV token breaks the chain.
  5. Count pairs and unigrams; write TSVs sorted and deterministic.

### D3 — Artifact: `association.bin` **v2**, not a new file

- Same TKWA container, `version = 2`, same offset table and entry encoding. Two key namespaces in one sorted key section:
  - **word keys** `hanji\u{1}tl` (canonical TL; `\u{1}` keeps raw-UTF-8 byte sort, `binary-format.md` §6 rule 1) — corpus bigrams;
  - **character keys** (v1 shape, one hanji) — kept for the backspace path (`INVARIANT_NEXTWORD_LOOKUP_KEY_LAST_GRAPHEME` §24) and as the backoff when a word key is absent.
- Entry `bitmask` keeps its meaning (source flags of the **next** word, so `AssocFilter` keeps working); `count` = corpus pair count for word keys. Format: `binary-format.md` §2.
- Why not a new `bigram.bin`: five artifact install sites (iOS app + extension, Android, macOS, desktop) plus `InstallRequest`, `LexiconPaths` and `deploy.sh` for no gain over a versioned container. Why not SQLite: the bundled read path is mmap + binary search everywhere; user data is the only SQLite. The file stays mmapped, so it does not count against the iOS extension's 64 MB.

### D4 — Engine next-word adopts the word key (techniques 1 + 8)

- `predict.rs::filter_request`: key = `(predict.word, canonical TL of predict.roman)` → word-key lookup; **backoff** to the last-grapheme character key only when the word key returns nothing. This is the n-gram model's own lower-order backoff, not the "A fails → fall back to B" anti-pattern. **Empty roman → character key** always (hanji-only commits arrive with an empty roman).
- The backoff lives in the lexicon (`lexicon::api::lookup_associations`, its `previous_tl` argument); dispatch never builds keys. The reader filters by source while reading (`AssociationReader::lookup` takes the `AssocFilter`), so a key whose head comes from disabled sources is not starved.
- Lost continuous pairs (technique 2): the final commit carries the nailed segments (`NextWordWordSelected.preceding` / `WordSelected.preceding`, `CommittedWord`), applied verbatim by `engine/dispatch` in the composing call; NextWord learns the whole commit as one sequence; nails learn nothing (`behavioral-invariants.md` §40 `INVARIANT_NEXTWORD_COMMIT_SEQUENCE_LEARNING`). Recording at nail time would learn reversed pairs (an unnail would have to take the pair back) and pairs from abandoned compositions. The 10 s window gates only the link to the previous commit.
- `DICT_SCORE_CAP` caps each prediction's **summed** dictionary contribution, after the `(hanzi, tl)` merge and the reading-variant fold. §24 `INVARIANT_NEXTWORD_WORD_KEY_BACKOFF` pins the backoff order.

### D5 — Composing re-rank by previous word (technique 7)

- **Engine-side snapshot, no proto field**: `nextword::EngineHandle::context_snapshot(now_ms) -> Option<(hanji, tl)>` takes the `nextword` mutex, applies `decide::committed_context` (the 10 s association window), clones two fields and releases the lock before returning. Inside a composition the list follows the word of the composition before it — the converted word ending where it starts, else the last nailed segment; glyphs cut the context (`composing::Engine::pending_snapshot` → `PendingSnapshot.context: ListContext`, `engine/composing/src/api.rs`). `dispatch` calls it before taking the composing lock — never nested, so no lock-order cycle. The snapshot is advisory; the composing generation check still governs the response. Both entry points (`handle_composing` and the user-data path) see the same `prev`.
- `dispatch::fetch` (`ranking_inputs`, over `dispatch::context`) turns the previous word into `ranking::ContextRanks` (user bigrams over bundled `lookup_associations` continuations, `dispatch::context::bundled_continuations`) and passes it into the fetch (`Intent::FetchAtPos.context` → `ContinuousFetchCtx.context`); the lexicon stamps `RawCandidate.context_rank`. Desktops without user-data stores get the bundled context through the same module.
- `CandidateSortKey.context_rank` (user hit 0 < bundled hit 1 < none 2) sits below `coverage_kind` / `tier` / `user_weight` and above `score`, so the bonus is bounded by construction. Slot 0 is the walker's word, so the walker's per-edge pick (`lexicon::pick_edge_word`) uses the same key, restricted to homophones with the context-free winner's `syllable_count`.
- Segmentation is untouched, **proven by cost identity**: `edge_cost` reads only `span_walker_cost` (pick-independent), the pick's `syllable_count` (held equal) and `user_weight` (equal, since `context_rank` sits below it) — `behavioral-invariants.md` §56 `INVARIANT_CONTINUOUS_CONTEXT_RERANK`.

### D6 — Penalty-only conditional bigram in the lattice walker

> The cost rule (`max(uni, cond)`, one word per edge, the syllable term) was replaced by D8. The counts, the discount and the artifact idea stand.

**Trigger** (v3.9.0 fix list row 2, `docs/roadmap.md`): the unigram walker lets two hyper-frequent single-syllable words undercut one mid-frequency word. TL `ue5` → slot 0 `有的` (`ū`+`ê`) over `鞋`; `khikhi` → `去去` over `起去` (TL and POJ). Costs (`cost.rs::edge_cost`, `word_unigrams.tsv`): `有` 4.496 + `的` 4.173 = 8.669 < `鞋` 10.024 / 2^0.2 = 8.726; `去`+`去` 8.768 < `起去` 9.273. Negative control: POJ `oe5` (`ôe` is one syllable, no split edge) and `taiuan` → `台灣`.

**Model.** Interpolated absolute discounting (the lower-order mix KenLM's modified Kneser-Ney generalises), counts from `word_bigrams.tsv` / `word_unigrams.tsv` minus the held-out `taigi_typing` column:

```text
C(w₁)     = Σ_w c(w₁, w)          N(w₁) = |{w : c(w₁, w) > 0}|
p(w₂|w₁)  = max(c(w₁,w₂) − D, 0) / C(w₁) + D·N(w₁)/C(w₁) · p_uni(w₂)        D = 0.75
base(e)   = max(−ln p_uni(e), −ln p(pick(e) | pick(prev edge)))           # penalty-only
```

`p_uni(e)` is today's edge price (`span_walker_cost`, the key's homophone minimum), and it is also the `p_uni(w₂)` in the backoff term — the pair counts are looked up on the edge's pick, the unigram stays the edge's, so an empty table is exactly today's walk (simulator: 43 912 keys, 0 differences). The length / syllable biases and the user discount apply to `base` exactly as today. A `w₁` with no recorded continuation (`C = 0`) and the first edge take no penalty — no D5 context in the walker (YAGNI until a case needs it).

**Why penalty-only, not the full conditional** (offline spike over the E1 walker gold set, `dictionary/tools/walker_gold.py` simulator, same edge picks as the engine):

| Model | calib exact / seg | dev phrase exact | whole-key word loses slot 0 (of 39 527 2–3 syllable keys) | `ue5` | `khikhi` |
|---|---|---|---|---|---|
| unigram (today) | 91 % / 96 % | 90 % | 223 | split | split |
| full conditional `−ln p(w₂\|w₁)` | 91 % / 93 % | 90 % | 666 | word | word |
| **penalty-only** `max(uni, cond)` | 91 % / 96 % | 92 % | 127 | word (9.18 > 8.73) | word (9.31 > 9.27) |

The full conditional makes frequent collocations (`攏→是`) cheaper than their unigrams, so it splits words the gold set keeps whole. Penalty-only can only raise a multi-edge path's cost: word→split flips = 0 by construction, split→word = 96 (台視, 唬人, 受教, 有價, 彼个, 來路); 2 gold items change, both toward gold.

**Identity invariant.** The walker state is `(offset, incoming edge)`; each edge keeps one `EdgeBest` pick (no top-N alternatives, so custom / learned / `user_weight_delta` pricing is untouched). With an empty bigram table every walk returns the unigram walker's edges, choices and cost; with data, a single-edge path's cost never changes (proofs under Engine (P6.3)).

**Data.** `association.bin` v2 keeps the top 30 continuations with count ≥ 2 per key (`associations.py` `WORD_TOP_K` / `WORD_MIN_COUNT`), so its counts cannot give `C(w₁)`, `N(w₁)` or an unseen-vs-pruned answer. The walker needs every seen pair (283 234 pairs over 22 046 previous words today) as raw counts, so `p_uni` stays the runtime edge price under the user's source toggles.

**Artifact (P6.2): `dictionary.bin` v6 bigram section** (`binary-format.md` §1.5), keyed by rowid → model-word id. Measured on the 2026-10-30 build: 28 889 model words in a pair, 3.28 MB section, `dictionary.bin` 5.5 → 8.6 MB (mmapped, outside the iOS extension's 64 MB).

| Option | Size | Why not / why |
|---|---|---|
| **`dictionary.bin` v6 section, rowid → word id** | 3.28 MB | chosen: a rowid-keyed table must ship in the file that defines the rowids; the walker model (N, V, α) already lives in this header, so `D` joins it |
| `association.bin` v3 namespace, string keys | 5.42 MB | mixes next-word semantics (top-K, Bible ×0.5, variant folds) with raw walker counts; the pick carries display TL, and 460 model words have two display spellings (`tshut--lâi` / `tshut-lâi`), so `(hanji, tl)` keys would split their counts |
| new `walker_bigram.bin` | ≈ 3.3 MB | D3: five install sites for no gain, and rowid keys could drift from `dictionary.bin` |

**Engine (P6.3).** `DictionaryRecord` / `RawCandidate` carry their rowid (`NO_ROWID` = 0 for custom, learned, synthesized and OOV rows, which take and give no penalty). `walk_best` keeps one state per incoming edge and takes the bigram as a `WalkerBigram` lookup (`DictionaryReader` in production); `cost::bigram_penalty` mirrors `walker_lm.py::BigramCounts.penalty`, added to the corpus base before the user-row and user-entry caps (a custom or learned row under the key still prices the span at most at the custom-word tier). The bigram prices each edge's context-free winner (`EdgeBest::bigram_rowid`), so a previous-word context (D5, §56) still never moves the segmentation. Proofs: a proptest walks random lattices against the `HEAD~1` per-offset walker under an empty table (same edges, choices, cost — both tie rules mutation-checked) and, with random tables, checks the best cost never drops and a single-edge path's cost never changes; `walker_fixed_inputs_prod.rs` pins `ue5` / `khikhi` (TL, POJ) and POJ `oe5`.

Engine gold set (`walker_gold_metrics`, unigram → penalty-only): dev all-variant exact 84.7 → 85.6 %, dev phrase `tl_full` 90.0 → 91.7 %, calib all 83.1 → 84.0 %; no aggregate row drops. Eleven items change slot 0 in some variant: six toward gold (是按怎, 對角是, 無伊法, 哪會, 彼个, 人士), four with a worse word split that were already wrong or are toneless / TPS (calib-0201, dev-0083 TPS `有時陣` → `有 時陣`, dev-0136, dev-0140) and one wrong either way (dev-0120 TPS).

### D8 — Homophones in context, full conditional, more data (2026-12-25)

**Trigger.** D6 gave each edge one word, chosen before the walk, so the neighbouring words could only move the cut, never the word: `伊去矣` came out right by luck of the most frequent homophone. Whole Hanji sentences typed without tones were right 42 % of the time on 800 news sentences the counts never saw.

**Walk.** Each edge offers its pick and up to seven homophones (`lexicon::edge_words_for_key_with_barriers`, `EDGE_HOMOPHONES`), each at its own corpus cost, and the walker state is `(offset, incoming word)`:

```text
base(e, w) = −ln p(w | previous word)        # D6's p(w₂|w₁), both directions
cost(e, w) = base / toneless_len^0.2 − ln(1 + applied_δ)
```

- The full conditional replaces D6's `max(uni, cond)`. D6 rejected it because one word per edge made it cut words the gold set keeps whole; with homophones in the walk and the counts below, whole sentences gain far more than the cut loses. khiin's `× syllable_count^0.2` goes with it: it taxed the longer word twice.
- **The user still decides.** A custom row under the key, or a word the user selected, stands alone on its edge; a learned phrase competes (§50). A previous-word context (D5) or a selected romanization (Hàn-Lô lām) names the word that is written, while the homophones keep pricing the path, so §56 holds.
- **No neighbour, no homophones.** An edge that is the whole buffer, or that follows a typed `--`, keeps the single pick: pair counts say nothing there (`tsiah--ah` is 食矣, not 食鴨).
- **Switched-off dictionaries.** Inside a sentence the walk also reads iTaigi, Taiwan plants, Taihoa and Taijit (`SENTENCE_SOURCES`), and so does a one-word input of two or more syllables that nothing switched on spells: `tangsia` is 當時仔, not 冬寫; a word that meets a typed `--` never reads them (`khi--ah` is 去矣, not Taihoa's 去啊); the candidate list keeps to the user's switches (§57).

**Unigram.** Absolute discounting instead of flat add-α: `p(w) = (max(c − α, 0) + α·S·f(w)/Σf) / N`, α = 0.5, `f` = the largest of 1, the dictionary frequency and the word's rate in Mandarin (`dictionary/build/walker_lm.py`). Unseen words are now ordered by how usual they are.

**Data** (`dictionary/build/corpus_bigrams.py`, 1 614 949 counted pairs, 1 408 420 of them in the binary):

| Source | Romanization | How |
|---|---|---|
| the P2 sources, `naer_tggl`, `taigilyrics` (× 0.25) | yes | aligned as before |
| `taigitv_news`, `taigitv_youtube` up to 2026-06-30 | no | `hanji_segment.py` splits and reads each clause with the counts of the row above (P7, now adopted) |
| Mandarin word and pair counts | — | `mandarin_counts.py`, only for words the Taiwanese dictionary has; a prior for unseen words, never a next-word suggestion |

News from 2026-07-01 on is kept out of the counts, for measuring. The counts and sizes in this section are those of D8; D9 has the current ones.

**Artifact.** `dictionary.bin` v7 packs a pair into one u32 (`binary-format.md` §1.5): 8.7 → 12.3 MB with 5.7 × the pairs. Dropping the pairs seen once would save 3 MB and cost 1.6 points.

**Result**, right as a whole sentence, no tones typed:

| Set | before | after |
|---|---|---|
| 800 news sentences from 2026-07-01 on | 42.1 % | 81.4 % |
| one key press, mean / slowest per sentence (p95) | 3.7 / 22 ms | 3.7 / 20 ms |
| gold set, dev / calib (all input variants) | 85.4 / 84.0 % | 90.2 / 91.9 % |
| gold set, final (read once, after every choice was made) | 75.3 % | 86.4 % |

**The previous word** (§56) names the first word of the sentence only: with the first word committed and the rest typed after it, that gets 81.9 % of 753 sentences right against 79.0 % when it names any word.

**Rare words.** A word nobody selected is priced as it is inside a sentence. A word that is the whole input costs at most about 15.6 nats (`cost.rs` `whole_input_cost_cap`), so typing exactly one rare word still gives that word.

**Known cost.** A homophone the user has picked settles its key everywhere, so someone with a long history sees less of the gain than the table shows. Rare spelling variants and words the corpus never saw lose to commoner homophones more often than before.

**Undo.** Revert the change as a whole: the engine reads v7 only, and the count tables, both binaries and the engine belong together. No user data or setting changes format.

### D9 — Han-Lo prose in the counts (2026-12-25)

**Trigger.** Text that mixes Hanji and romanization got its sentences right less often than news. The counts held news, scripture, dictionary examples, lyrics and a century of romanized writing, but little present-day prose.

**Data.** Three more sources, 5.1 million words (2 323 780 counted pairs in all):

| Source | What | Weight |
|---|---|---|
| `tsbp` | the magazine 台文BONG報 | 1 |
| `tgb_tongsin` | the newsletter 台文通訊 | 1 |
| `ungian_guliau_supin`, the `subset:HL` documents | written Taiwanese collected by Ungian | 0.25: larger than the other two together, and part of it repeats texts counted already |

**Splitting.** None has a parallel romanization, so `hanji_segment.py` splits them as it does Hanji news, by the counts of the romanized sources. A clause is now a list of units, each a Hanji or one romanized syllable; the syllable settles its own reading, and a dictionary word matches in any mix of the two (`台uân`). Three things are kept out of the counts:

- the sentence particle written `a`, whose key would read as the prefix 阿;
- the spelling 個 for the classifier ê: it is counted as 个, the 教典 form. Folding every spelling of `variants.csv` the same way was tried and made general text worse;
- the articles of `held_out_articles.txt`, for measuring, and every clause of theirs of five or more syllables that another of the three sources printed.

**One toned syllable is one word.** An input that spells one syllable with its tone, in TPS also with its closing Space, is not cut in two when a word has that reading (`walk_buffer`). `ue5` was 鞋 by 0.1 nats only, and the new sources turned it into 有的. The rule changes 52 of the dictionary's one-syllable inputs: `tee5` 底的 → 茶, `giau7` 夯有 → 尿, `kiu7` 期有 → 舊. The cost: `iau7` is 耀, and 也有 needs its boundary (`ia7u7`, `ia-u7`). Without a tone nothing changes: `mau` stays 嘛有.

**Result**, right as a whole sentence:

| Set | D8 | D9 |
|---|---|---|
| 676 sentences of held-out `tsbp` articles, no tones typed | 69.8 % | 73.7 % |
| the same, tones typed | 85.2 % | 88.2 % |
| 800 news sentences from 2026-07-01 on, no tones | 81.4 % | 82.0 % |
| gold set, dev / calib (all input variants) | 90.2 / 91.9 % | 90.3 / 91.9 % |

**Cost.** `dictionary.bin` 12.3 → 13.5 MB, `association.bin` 7.0 → 7.9 MB. A key press takes as long as before.

**Undo.** Revert the change as a whole. The formats are those of D8.

### D7 — Two-word context (technique 4) — cut

Not planned (YAGNI). If one-word context proves limiting, it returns as its own plan: user layer only (`user_association` + `prev2_word / prev2_tl`, lookup `(prev2, prev1) → prev1 → character`, age factor per vChewing `LXPerceptor.swift:968-1017`). Bundled trigrams never.

---

## Phase labels (cited from code)

| Phase | What it was |
|---|---|
| P3 | `association.bin` v2 writer + reader + artifact (D3) |
| P4a | Next-word word-key lookup + character backoff + `DICT_SCORE_CAP` (D4) |
| P4b | Lost continuous pairs: final commit carries `preceding` (D4) |
| P5 | Composing re-rank by previous word (D5) |
| P6 | Walker penalty-only bigram (D6), four PRs: P6.0 design · P6.1 `walker_gold.py bigram` simulator + report · P6.2 pair-count artifact + lexicon reader · P6.3 walker state + penalty + identity proof + prod regressions (`ue5`, `khikhi`) |
| P7 | Hanji-only sources — adopted in D8, split by the paired sources' counts; Han-Lo sources in D9 |

## USER decisions

1. Predictions after Space — removed; Space keeps hiding predictions. Not to re-propose.
3. Hanji-only text, Han-Lo text and Mandarin counts may train the model (2026-12-25, reversing "P7 not adopted"). A sentence may read dictionaries the user switched off when that predicts better.
4. Clause punctuation `，、；：,;:` — breaks the bundled chain and the next-word context (`behavioral-invariants.md` §40).
5. Source priority — `DICT_SCORE_CAP` = 250, clamp (§8 "equal count" → "always").
6. `phonetics::api::is_hanji` reads `CJK_RANGES`, the same table as `dictionary/common/cjk.py` (parity test `lexicon/tests/cjk_ranges_parity.rs`; `behavioral-invariants.md` §15).

## Techniques not in this roadmap

The smart-suggestion techniques are numbered 1–11: (1) associated phrases keyed by `(漢字, TL)`; (2) record lost continuous pairs; (3) zero-query continuation from learned phrases; (4) two-word context with backoff; (5) negative feedback — drop user entries rarely picked when shown; (6) rule table for zero-query (`「`→`」`, number → measure word); (7) previous-word re-rank of composing candidates; (8) static word-bigram next-word table from a sentence corpus; (9) word → emoji; (10) offensive-word filter on unsolicited suggestions; (11) privacy gates (no learning in password / no-personalized-learning fields). This roadmap shipped 1, 2, 7, 8 and cut 4; 3, 5, 6, 9, 10, 11 are unscheduled.

---

## Deliberately not adopted

| Pattern | Why not |
|---|---|
| Neural LM re-rank (azooKey Zenzai, GGUF + llama.cpp) | no Taigi model; collides with the iOS 64 MB extension cap |
| Mandarin sentences as Taiwanese text, LLM-generated Taiwanese text (`tw-hokkien-seed-text`) | different grammar / synthetic model bias; Mandarin word counts are used only as a prior (D8) |
| New `bigram.bin` artifact | five install sites for zero gain (D3) |
| SQLite bundled LM (khiin, ChiaKey) | bundled read path is mmap everywhere; SQLite is user-data only (user-data-engine roadmap U2) |
| Full modified Kneser-Ney (continuation counts, three discounts) | next-word is per-key top-K; the walker uses only the interpolated absolute-discount form (D6) — one constant, enough to price a split |
| ChiaKey's `max(topBigram, topUnigram + bow(prev))` node rule as the walker cost (`references/ChiaKey/ChiaKey-Source/Frameworks/Manjusri/Headers/Node.h:419-445`) | the interpolated conditional of D6 / D8 does the same job with one constant |
| Bonus-only walker term (the pre-2026-10-30 D6) | a seen pair (`有→的`, 411) would make the reported split cheaper still |
| mozc POS connection matrix | needs POS tags no Taigi source carries |
| Bundled trigrams | sparse corpus, table size (D7) |
| Tokenization inside `taigi-corpus` | that repo's principle; alignment stays in `dictionary/build` |
| Building `association.bin` from the submodule at `make dict` time | opt-in 670 MB submodule would make the artifact machine-dependent; the checked-in TSV keeps the SHA gate |
