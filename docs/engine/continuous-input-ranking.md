# Continuous-Input Ranking

> **Type**: Specification
> **Keywords**: `Continuous`, `Ranking`, `CandidateSortKey`, `user_weight`, `walker`, `FrequencyData`
> **Related**: [composing.md](composing.md), [continuous-commit-and-display.md](continuous-commit-and-display.md), [binary-format.md](binary-format.md)
> **Authority**: the module docs of [`engine/composing/src/continuous/mod.rs`](../../engine/composing/src/continuous/mod.rs) (`assemble_candidates`), [`engine/lexicon/src/continuous/`](../../engine/lexicon/src/continuous/) (span-local fetch, `ContinuousFetchCtx`), [`engine/ranking/src/sort_key.rs`](../../engine/ranking/src/sort_key.rs) (`CandidateSortKey`) and [`engine/composing/src/lattice/cost.rs`](../../engine/composing/src/lattice/cost.rs) (walker cost). When this document and those module docs disagree, the module docs win.

---

## Pipeline

One `FetchAtPos` is answered by `composing::continuous::assemble_candidates` ([`continuous/assemble.rs`](../../engine/composing/src/continuous/assemble.rs)):

| Step | What | Code |
|---|---|---|
| 1 | Syllabify the pending `raw` and build the left-anchored FST keys (all modes: TL / POJ / TPS / English) | `shadow::build_continuous_keys` |
| 2 | No key → whole-buffer partial-prefix scan; else span-local exact fetch per key | `fetch_via_lexicon_partial_inner` / `lexicon::fetch_candidates_for_keys_with_barriers` |
| 3 | Recase each candidate's `roman`, and the Taigi romanized words of its Han-Lo `hanji`, to the user's typed segment | `recase_roman`, `recase_hanji` |
| 4 | Prepend the whole-sentence walker's best path at slot 0. A path of several words is not sort-compared (only step 4d's picked extension can displace it); a one-word path joins the step 4d sort like any other row (a word picked through the abbreviation `kip` can pass 級), then step 4d's post-pass places it | `synth_cut` → `walker_slot0` |
| 4b | Whole-input prefix-extension scan (`COVERAGE_KIND_PARTIAL_PREFIX`) | `fetch_via_lexicon_partial_inner` |
| 4c | Whole-buffer abbreviation lookup (uncapped; `dedupe_same_commit_hanji` when plain-Hanji) | `continuous/assemble.rs` Step 4c |
| 4d | Re-sort the merged blocks by `CandidateSortKey`, keeping a slot 0 of several words in place; a picked multi-syllable partial prefix covering the whole input then swaps above a slot 0 composed from several edges that is not itself a dictionary word (`antsua` → 按怎 over 安紙). The walker has no edge past the input. A dictionary word that is several edges keeps slot 0 (`hoogua` → 予我), and so does a sentence against a one-syllable pick, which is keyed by reading, not by what was typed. Post-pass, for the same reason: the picks the sort put directly before a one-word path form a run, which a never-picked row ends. The run's one-syllable prefix picks move behind the path in their own order (`sia` → 寫 before a picked 仙); its other picks stay ahead (`anko` → a picked 按講 before 安哥; `ia` → a picked 以後 `í-āu`, 也, a picked 抑 `ia̍h`). A never-picked custom word directly before the path leaves the run empty (`ko` → a picked 講, a custom 姑, 哥) | `ranking::sort_by_candidate_key`, `picked_extension_outranks_sentence`, `lead_one_syllable_prefix_picks` |
| 5 | POJ mode only: render `roman` as POJ, then dedupe the rendered list | `recase_tl_as_poj_display`, `dedupe_rendered_continuous` |

The dispatch caller runs the fetch twice: a neutral pass discovers the candidates, then their `user_frequency.db` rows — and those of every word the sentence walk could write on an edge (`composing::requests::walker_edge_words`) — are read and the fetch re-runs ranked (`engine/dispatch/src/fetch.rs` `fetch_at_pos` / `candidate_frequency`). No platform sends frequency rows.

---

## 3. Ranking

### 3.2 User weight and sort key

**Sort key.** `CandidateSortKey` ([`sort_key.rs`](../../engine/ranking/src/sort_key.rs)) is a lexicographic 13-field key, shared by the span-local list, the partial-prefix and abbreviation blocks, the Step 4d merged re-sort and the walker's per-edge word pick (`lexicon::pick_edge_word`):

| # | Field | Order | Meaning |
|---|---|---|---|
| 1 | `tier` | 0 first | 0 = the candidate consumes the whole input, 1 = only its front (`taiuanl` → 台灣人 before 台灣) |
| 2 | `preference_class` | 0 first | 0 = selected (`user_weight > 0`, any source), 1 = never-selected custom-dictionary word, 2 = the rest. The user's picks lead the words the user filed, which lead the rest ("the word I put in shows up", USER 2026-10-12; below the picks, USER 2026-10-16: a bulk-filed custom 屢 `lí` no longer buries 你 on `li2`). A selected partial prefix therefore leads a never-selected full syllable (except a one-word walker path, which a one-syllable prefix pick stands aside for: step 4d), and a custom word reached through its initials leads the never-selected readings (`thng` → a custom 退伍 `thui-ńg` before 湯 / 糖). §43 bounds which custom words reach class 1 |
| 3 | `coverage_kind` | partial prefix last | a partial prefix sorts after a full syllable or an abbreviation, which tie (`mk` → the abbreviation 物件 before the extension 毋甘). The stored ordinal stays full `0`, prefix `1`, abbreviation `2` |
| 4 | `user_weight` | descending | decayed user-selection weight; orders the selected words (field 2 already put them before every never-selected one) — a picked custom word gets no lift over a heavier-picked dictionary word. An abbreviation hit reads only the picks made through an abbreviation (`abbrev_count`), a reading only the rest |
| 5 | `abbreviation` | 0 first | 1 = abbreviation hit (`COVERAGE_KIND_ABBREV`); among rows the fields above tie, a reading leads an abbreviation (librime's abbreviation credibility penalty). A word picked through the abbreviation itself leads the never-picked readings on field 2 |
| 6 | `space_tone` | 0 first | TPS only: 1 = in a span with a typed tone mark, a syllable the user closed with an interior space reads as a tone other than 1 / 4 (behavioral-invariants §17 case 4). `ㄍㆲ`␣`ㄍㄛ˪` → 公告 before 廣告; below the picks and the custom words, above the previous word's context, which is a guess where this is typed. Read only for a word covering the whole input (and a walker edge over its own span): tier 1 mixes words of every length, so there it would sink a longer word below rare single syllables |
| 7 | `context_rank` | ascending | continuation of the previous word (behavioral-invariants §56 `INVARIANT_CONTINUOUS_CONTEXT_RERANK`) |
| 8 | `walker_cost` | ascending | `dictionary.bin` corpus cost (milli-nats); `WALKER_COST_UNPRICED` for custom / learned / synthesized rows, which therefore follow every priced row of their tier unless a field above lifts them |
| 9 | `score` | descending | `calculate_continuous_score` = `freq × (1 + 0.1 × (syllables − 1))`, purely dictionary-derived |
| 10 | `freq` | descending | raw dictionary frequency |
| 11 | `coverage` | descending | consumed bytes — a weak tiebreak only |
| 12 | `source_rank` | ascending | `source_tier_rank`: custom 0, kautian 1, taigitv 2, stti 3, kungge 4, other 5 |
| 13 | `stable_idx` | ascending | insertion order |

Fields 2–5 are the order the Ranking Engine Lab's proposal settled on (2026-11); before it, `abbreviation` was field 2, so every reading of a tier led every abbreviation, and a one-word walker path stayed at slot 0. Since then a one-word path is sorted, except that one-syllable prefix picks stand aside for it (step 4d).

There is no recency field: recency enters only through the decay inside `user_weight`. The TPS word list re-sorts the step 4d order by consumed length, longer first and stable (H4): its whole-input rows keep the sentence list's order (a never-picked list reads full readings, abbreviations, prefix extensions), and the front-segment rows follow by length whatever the counts or the custom source; within one length the never-picked front rows put `space_tone` 0 first. `CandidateSortKey::without_context` neutralizes field 7 for the walker's context-free edge pick.

**User weight.** `FrequencyData::user_weight(now_ms)` → `decayed_user_weight_delta(count, now_ms, last_used_ms)` ([`engine/ranking/src/score.rs`](../../engine/ranking/src/score.rs)):

```text
boost = min(1.0 + count × BOOST_ALPHA, MAX_BOOST)     // BOOST_ALPHA 0.1, MAX_BOOST 5.0 (saturates at count 40)
delta = (boost − 1.0) × exp(−age_ms / USER_WEIGHT_DECAY_TAU_MS)   // τ = 30 days
```

The cap is applied **before** the decay, so a huge stale count is not pinned high (Gap B: the user signal is bounded so one hot entry cannot dominate). A missing wall clock, a never-used row, or clock skew all return `0.0`. The user signal lives only in `user_weight` — never also inside `score`.

**Storage and ownership.**

| Item | Location |
|---|---|
| `FrequencyData { count: i32, last_used_ms: i64 }`, `FrequencyMap`, `user_freq_boost`, `decayed_user_weight_delta` | `engine/ranking/src/score.rs` |
| `FrequencyMap` key | the `(display_text, canonical_tl)` pair (Core Principle #6); `get` falls back to the legacy `(display_text, "")` bucket, never sums |
| Store | `user_frequency.db`, `UNIQUE(word, tl)` — `engine/userdata` `UserFrequencyStore` (`rows_for_words`) |
| Write | `UserDataStores::record_usage` (`engine/userdata/src/stores.rs`): count + 1 and `last_used` = now for the pair; a Hanji pick also touches its learned phrase. The engine records every pick itself (`CommitContinuous`, `CommitPrediction`) |
| Read | `fetch.rs` `candidate_frequency` → `ContinuousFetchCtx.freq_map` + `now_ms` |
| Sort | `ranking::sort_by_candidate_key`, called from `engine/lexicon/src/continuous/` and Step 4d |

### Walker cost (slot 0)

The slot-0 path is `min Σ edge_cost` over the lattice (`lattice::walker::walk_best`), a port of khiin's segmenter ([`cost.rs`](../../engine/composing/src/lattice/cost.rs) `edge_cost`):

The v5 dictionary header carries the same `N`, `V`, and `α` used to price its
records. Once per walk, the engine derives the custom-word cost as
`round_half_even(−ln((2_000 + α)/(N + αV)) × 1000)`. The effective count
`2_000` is an engine policy parameter; the derived price is never compiled
into the engine. The edge provider and selected-word cap use that same price.

- **Dictionary edge**: `base / toneless_len^0.2 − ln(1 + applied_δ)`, `base = walker_cost / 1000`.
- **Homophones**: inside a sentence an edge offers its `CandidateSortKey` pick, priced at the key's lowest homophone cost (`EdgeBest::span_walker_cost`), and up to seven more homophones at their own cost; the path chooses among them. The pick is the only word when a custom or selected word sits under the key, when the edge is the whole buffer, and after a typed `--`. Switched-off iTaigi, plants, Taihoa and Taijit words take part inside a sentence (`SENTENCE_SOURCES`), and name a one-word input of two or more syllables only when nothing switched on spells it; no other row of the list reads them.
- **Walker bigram** ([`bigram-lm-roadmap.md`](../architecture/bigram-lm-roadmap.md) D6, D8): after a previous word, `base = −ln p(w₂|w₁)`, interpolated absolute discounting over the `dictionary.bin` pair counts (`cost::conditional_cost`). The first edge, a word with no recorded continuation, and an edge with no dictionary row on either side (custom, learned, OOV) keep their own price. The walker state is `(offset, incoming word)`; with an empty table the walk is the unigram walk. The previous committed word names the first word of the walk without changing any price, so it never moves the segmentation (§56).
- **User preference**: `applied_δ` is the edge word's `user_weight`, scaled to 0 on single-syllable edges (`WALKER_SINGLE_SYLLABLE_USER_DELTA_SCALE`) so a hot single character cannot sweep the sentence. A selected multi-syllable word's base cost is capped by `user_entry_cost_cap`; so is an unselected one that is the whole input (`whole_input_cost_cap`). An input that spells one syllable with its tone (in TPS a closing Space counts as one) costs nothing as one word, so it is not cut in two when a word has that reading: `ue5` is 鞋, while `mau` can still be 嘛有 and `u7e5` is 有的.
- **User rows**: the pick of an edge with a custom or learned row under its key is priced at most at the loaded dictionary model's custom-word cost (its conditional cost when cheaper).
- **OOV edge** (no dictionary hit): `OOV_PER_CHAR_PENALTY (1e10) × toneless_len`, so a dictionary-coverable buffer never collapses to an OOV blob.
- The walk lives in `continuous::walk_buffer`, the slot-0 decision and its carve-out in `continuous::synth_cut` (`engine/composing/src/continuous/walk.rs`).

---

## 7. Goals

**G3 — the engine is the ranking authority.** Platforms render the engine's ordered list as-is: they never re-rank, add an exact-match bonus or filter by length. Ranking constants (`BOOST_ALPHA`, `MAX_BOOST`, `source_tier_rank`) are defined once in `engine/ranking` (`docs/contributing/cross-platform-alignment.md` §3a).

Mainstream comparison (librime, khiin-rs, McBopomofo): [`docs/references/mainstream-ime-comparison.md`](../references/mainstream-ime-comparison.md) § Candidate ranking.

---

## 9. Open Questions

4. **Expose the consumed span to platform UI for navigation?** E.g. tap a Hanji segment of the composition to revisit its candidate list. A UX feature, not a ranking fix.
6. **Per-candidate metadata on `CandidateMessage`?** Hanji-vs-romanization is carried by the optional `hanji` field; not carried: a word count distinct from `syllable_count`, and the first-match dictionary source label (the data exists in the record's source bitmask).
7. **Segment-level commit instead of byte-level?** `CommitContinuous` still sends `consumed_bytes` taken verbatim from the candidate; a "commit candidate N at the current nail" contract (MOE `NailCandidate`) would remove that round-trip.

---

## 10. Commit Behavior & Display Split (Model B)

Moved → [`continuous-commit-and-display.md`](continuous-commit-and-display.md) §10.

### 10.2

Moved → [continuous-commit-and-display.md §10.2](continuous-commit-and-display.md#102-display-contract).
