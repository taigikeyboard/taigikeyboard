# Automatic Conversion — Asteria and BopoMola

> **Type**: Reference deep-dive
> **Keywords**: `automatic conversion`, `whole-sentence decoding`, `language model`, `rerank`, `n-gram`, `beam search`, `Han-Lo`, `homophone`
> **Purpose**: how two 2026 IMEs pick the whole sentence's Hanji without the user going back to fix homophones, and what of it fits our engine. Input to any future plan for automatic conversion — word choice in every mode, and per-word Hanji-or-romanization choice in Hàn-Lô lām mode.
> **Status**: Research snapshot 2026-12-07. Nothing here is scheduled.
> **Read at**: `references/Asteria-Japanese-IME/` `f7a581c` (2026-12-07), `references/BopoMola/` `c82d102` (2026-12-07). Paths below are relative to each clone.
> **Related**: [`mainstream-ime-comparison.md`](./mainstream-ime-comparison.md) cards #32 and #33 · [`../architecture/bigram-lm-roadmap.md`](../architecture/bigram-lm-roadmap.md) (our walker bigram) · [`../reports/2026-12-07-hanlo-usage-tsbp.md`](../reports/2026-12-07-hanlo-usage-tsbp.md) (which words Han-Lo text writes in romanization)

---

## Summary

- Both projects decode the **whole sentence** on every conversion and put a language model on top. They differ in what the model may do:
  - **Asteria** (Japanese, Windows) lets a small conversion model **generate** whole sentences from the reading plus the preceding text, keeps only those the dictionary lattice can explain, and scores them with a general LLM. Re-ranking the lattice's own candidates stalled at 60–62 %; generation took it to 85–91.5 %.
  - **BopoMola** (Mandarin Bopomofo, macOS + Windows) runs an **n-gram beam decoder** per keystroke (bigram + trigram + word-class backoff + Kneser-Ney continuation, interpolated with a lexicon prior). A 31M-parameter character model only **re-ranks the decoder's top 8** in the background; it never adds text. Most of the accuracy is the n-gram decoder.
- Both treat every output token as an independent word chosen by the language model. In our modes that matches **Hàn-Lô lām** (漢羅濫, `AppConfig.han_lo_mixed`), where a word's Hanji and its romanization twin are separate words in the walker (`engine/lexicon/src/continuous/han_lo.rs:1-29`) — so automatic Hanji-or-romanization choice per word is implemented there (maintainer, 2026-12-07). The default **Hanji–Romanization Pairing** (漢羅對應) keeps one `(漢字, TL)` pair per word with a manual script switch; there the transferable part is automatic word choice (homophones, segmentation) only.
- Hàn-Lô lām's twin prior is a flat penalty today, and a twin shares its Hanji sibling's context hit, so context cannot pick the script. The Han-Lo report measures both the per-word practice and its context dependence: on 11 words written both ways, the neighbouring words raise script accuracy from 95.3 % (per-word default) to 97.3 %, 愛 / ài from 65.7 % to 83.1 % (word sense: modal `ài` vs 愛 "love"); a script-aware `(word, previous, next)` table is the smallest model that captures it.
- The binding constraint for Taigi is **running text**, not engine design: both projects trained on 10⁸–10⁹ tokens; our corpus is mostly dictionary entries. n-gram counts over `(漢字, TL)` words need text with readings; a re-ranker over lattice candidates needs plain Hanji / Han-Lo text only (§5).

---

## 1. Asteria — generate, verify against the lattice, rescore

### Pipeline

| Step | What | Where |
|---|---|---|
| Keys → kana, lattice | Mozc composer and converter; top-4 whole-sentence lattice paths | `docs/adr/0016-generation-and-llm.md:18-25` |
| Generation | zenz-family model, beam search (now 6 beams), prompt `U+EE02 + left context + U+EE00 + katakana reading + U+EE01` | `docs/adr/0090-drafted-beam-search.md:32-33`; `docs/adr/0085-genmai.md:28` |
| Verification | a generated sentence that does not match the reading is dropped (`MatchesReading`); generated sentences carry a small penalty so a lattice path wins a near-tie | `mozc/patches/0002-kotori-lm-rerank.patch:41611-41617, 41802-41804` |
| Rescoring | λ·log P_zenz(sentence \| reading, context) + w·log P_LLM(sentence \| context); defaults 1.0 / 0.7 | patch `:41695, 41800-41801, 44386-44387` |
| Re-segmentation | the winning sentence re-cuts Mozc's segments | `docs/adr/0016-generation-and-llm.md:18-25` |

- **Models**: genmai-310M (Q8_0, zenz-v2.5-medium fine-tuned for conversion) generates; zenz-v2.5-small (91M) is the CPU tier; TinySwallow-1.5B (Q5_K_M) scores context on GPU; an optional Swallow-8B breaks ties within 3 points (`docs/adr/0085-genmai.md:25-29`; `docs/adr/0016-generation-and-llm.md:29-32`; `docs/adr/0086-tiers-and-model-download.md:39-45`). Runtime is llama.cpp on Vulkan / CUDA (`docs/licenses.md:30`).
- **Context**: the host's preceding text through TSF, or the committed history; last 40 characters, 120 during whole-sentence generation (patch `:39675-39695, 46828, 46380-46386`).
- **When it runs**: only on Space; the model stays resident from login (`README.md:71-76`; `docs/adr/0069-resident-ai.md:19`). RTX 3060 median ≈ 62–65 ms, CPU 287 ms (`docs/PERFORMANCE.md:16-31`). Needs a ≥ 3 GB VRAM GPU for the default tier (`README.md:126-128`).

### Evidence that generation, not re-ranking, carries accuracy

| Configuration (AJIMEE-Bench, 200 items) | Acc@1 | Source |
|---|---:|---|
| Mozc alone | 51.0 % | `docs/adr/0013-lm-rerank-in-mozc.md:51-63` |
| Mozc + LM re-rank of K = 8 / 16 candidates | 62.0 / 62.5 % | same |
| Re-rank only (ADR 0015), with previous sentence | 76.0 % | `docs/adr/0016-generation-and-llm.md:43-57` |
| zenz generation + zenz score (no GPU), with previous sentence | 85.0 % | same |
| zenz generation + zenz + LLM score, with previous sentence | 91.5 % | same |

- ADR 0013 names the cause: per-segment re-ranking cannot fix segmentation or whole-sentence agreement (`docs/adr/0013-lm-rerank-in-mozc.md:59-63`).
- The dictionary engine is not the lever: Mozc vs their Rust rewrite without AI is 83.0 vs 82.7 % heldout; with AI 96.0 vs 98.7 % (`docs/adr/0093-mozc-shell-rust-engine.md:20-25`).
- Without the previous sentence their context-homophone set falls from 91 % to 46 % (`docs/verification/accuracy-realinput-20261111.md:35-41`).

### Other mechanisms

- **Typo correction**: noisy-channel posterior, log P(keys \| intended reading) + log P(sentence \| context), applied at posterior ≥ 2/3 (`docs/adr/0076-typo-posterior.md:24-29`); the default light mode uses lattice cost instead of the model, threshold 0.9, one edit (`docs/adr/0089-light-typo-correction.md:23-39`).
- **Learning**: exact-sentence memory — same reading + same context replays the committed sentence without the model; "never repeat a corrected mistake" 13/22 → 22/22 (`docs/adr/0082-same-mistake-never-twice.md:31-53`). Context-cued word learning did **not** improve held-out sets (`docs/adr/0075-context-aware-learning.md:54`).
- **Fallback**: model missing → Mozc candidates; over the time budget (2 s GPU, 0.6 s CPU) → zenz scores Mozc's candidates (`docs/adr/0069-resident-ai.md:22`; `docs/adr/0024-cost-and-cpu-low.md:54-55`).
- **Training data**: ≈ 190M (context, reading, output) triples (zenz-v2.5-dataset) plus Wikipedia and Aozora; triples cut to 1–40 characters with 0–96 characters of left context, 30 % without context, and pairs the lattice cannot explain dropped (`docs/SPEC.md:301-317`).

### License

Code AGPL-3.0-only since 2026-12-02 (earlier releases Apache-2.0 OR MIT); Mozc parts BSD-3; zenz / genmai weights CC BY-SA 4.0 (`docs/licenses.md:10-12, 27-35`). Read for design; do not copy code.

---

## 2. BopoMola — n-gram beam decoder, small re-ranker

### Pipeline

| Step | What | Where |
|---|---|---|
| Per keystroke | DP beam search over lexicon words, `BEAM_S1` = 64, paths merged on (string, last two words) | `core/src/lib.rs:35`; `docs/spec/decoder.md:143-147` |
| Word score | λ·log₁₀ P + (1−λ)·lp − δ + reading term; λ = 0.5 chat, 0.7 formal; `lp` = lexicon score | `docs/spec/decoder.md:87, 132, 153` |
| P | absolute-discount bigram (D = 0.75) → Brown word classes (K = 512) → Kneser-Ney continuation; trigram on top | `docs/spec/decoder.md:80-119` |
| Context terms | bonus for character pairs already in the left 64 characters; n-gram history = last two Hanji before the cursor | `docs/spec/decoder.md:166, 181-192` |
| Output | distinct-string n-best; n-gram top-1 shown first | `docs/spec/decoder.md:172-175`; `docs/spec/semantic-rerank.md:13` |
| Re-rank job | top-8 non-fuzzy paths → `RerankJob` on a background thread; dropped if the composition re-decoded meanwhile | `docs/spec/semantic-rerank.md:11-14` |
| Fusion | s = ng + α·LL, only when ng₀ − ng₁ < τ, switch only if the winner beats top-1 by ≥ δ | `docs/spec/semantic-rerank.md` §3.3 |

- **Re-ranker 會意 (SJ-SR-10-31M)**: causal decoder, 8 layers, width 512, 30.57M params, int8, 30.9 MB; input `[BOS] + last 62 chars of context + candidate`; hand-written Rust inference (Accelerate / SME on Apple, AVX2/AVX-512 elsewhere), no CoreML / ONNX (`docs/spec/semantic-rerank.md:42` §2.4, §3.2; `docs/spec/models.md:332-338`). Re-rank p95 7–23 ms (`eval/bench/results/v2-*.json`). Training code is not in the repo (`docs/spec/training.md:9, 247`).
- **Anti-surprise**: a result is not applied when the composition changed, the candidate window is open or the prediction row is in use; user-taught words are masked (`docs/spec/semantic-rerank.md` §3.4, §6.2, §6.4). Known flicker: text can flip back to the n-gram result on the next key, then flip again (§11).
- **Learning**: key = 1–2 Hanji before the word + reading (sentence start: next 1–3 syllables); +1 per teach, 14-day half-life, displaced word halved; lookup exact key → last character → global; effect `lp = max(lp, best + 6·w/(w+1))` (`docs/spec/learning.md:133-150` §5–§6; `core/src/learn.rs:32`). Learning pauses in Secure Input and password managers (`docs/spec/learning.md` §3.1).
- **Lexicon layers**: McBopomofo `data.txt` → Wikipedia / Wiktionary overlay → sandhi rows → names → optional packs (`docs/spec/decoder.md:15, 23`). Mandarin sandhi is decoded through alternate readings with a penalty (`docs/spec/decoder.md:307-316`).

### Data and size

- Bigram: 396,927 words, 9.7M bigrams, 88 MB at `--prune 6` (prune 2 gave ≈ 220 MB) (`docs/spec/models.md:245-249`). Trigrams entropy-pruned to 7.7M (formal, 133 MB) / 950K (chat, 15 MB) (`docs/spec/models.md:315-318`).
- Training text: 240.8M characters of Wikipedia + 2.9M colloquial characters weighted ×5 = 255M tokens (`docs/research-excerpt.en.md:261`).
- An earlier attempt with a general LLM hit a **candidate ceiling**: only 94.7 % of the top 16 contained the answer, and reading-constrained character generation did worse (82.5 %) because the model prefers fluent common words (`docs/research-excerpt.en.md:28-33`).
- Per-key p95 3.3 ms, engine RSS ≈ 380 MB, dev302 sentence accuracy 95.7 % chat / 96.4 % formal (`README.md`).

### Evaluation discipline

`context|sentence|reading` rows; whole-sentence top-1 after lenient normalisation, plus oracle@64 and CER; a holdout used at most 8 times and measured only by a non-implementing reviewer; `holdout_guard.py` keeps evaluation sentences out of training counts; ship gate = McNemar + broken/fixed ≤ 0.6 (`docs/spec/evaluation.md:28-35, 647-671` §5, §11.4).

### License and relation to other references

Code Apache-2.0; base lexicon MIT (McBopomofo); bigram, classes and model weights CC BY-SA 4.0 (`docs/spec/models.md:545`). Reuses only McBopomofo's `data.txt`; vChewing / Tekkon / LibVanguard were read for ideas only (`docs/research-excerpt.en.md:736-740`).

---

## 3. Against our engine

| Capability | Asteria | BopoMola | Ours today |
|---|---|---|---|
| Whole-sentence search | Mozc Viterbi N-best + model generation | beam 64, merged on last two words | lattice walker, single best path (`walk_best`, `engine/composing/src/lattice/walker.rs:187`) |
| LM in the search | via rescoring | bigram + trigram + class backoff + KN, interpolated with lexicon prior | unigram walker cost + penalty-only conditional bigram (`bigram-lm-roadmap.md` D6) |
| Context outside the composition | 40–120 chars of host text | last two Hanji (n-gram) + 62 chars (re-ranker) | previous committed word within 10 s (`bigram-lm-roadmap.md` D5) |
| Neural model | generator + scorer, GPU | 31M re-ranker, CPU | none |
| Learning keyed on context | exact sentence replay | (1–2 preceding Hanji, reading), 14-day half-life | per-word user weight; user bigrams for the context rank |
| Hanji vs romanization choice | n/a | n/a | Pairing (default): one manual switch for the whole commit (`CommitScript` LEAD / OTHER, `engine/protos/proto/composing.proto:302`). Hàn-Lô lām: romanization twins compete per word in the walker, flat prior + LKK list (`engine/lexicon/src/continuous/han_lo.rs:38-68`) |

---

## 4. What transfers to Taigi

Ranked by cost against expected gain. None is scheduled.

1. **Evaluation set first** — `context|sentence|reading` rows split into dev and a guarded holdout, metric = whole-sentence top-1 plus oracle@N. Both projects tune only against such a set; without it no change below is measurable.
2. **Stronger n-gram decoding (BopoMola's path)** — beam over the walker keyed on the last words, smoothed bigram with backoff, λ-interpolated lexicon prior, context-keyed learning with decay. Pure Rust, CPU, fits the mobile memory budget if pruned; mmapped like `association.bin`.
3. **Exact-sentence memory (Asteria ADR 0082)** — same reading + same context replays the committed sentence; no model needed.
4. **Lattice-cost typo posterior (Asteria ADR 0089 light mode)** — one-edit correction scored by lattice cost alone.
5. **Small model re-ranker or generator** — only after running Han-Lo / Hanji text grows by orders of magnitude; fine-tuning an existing character model is the realistic route, not training from scratch (§5). Asteria's finding: a task-specific small model beat general LLMs 10–20× its size (`docs/adr/0015-zenz-vs-small-llm.md:31-32`).

**Deliberately not adopted**: Asteria's GPU-resident 1.6 GB model stack — it does not fit a keyboard extension (64 MB iOS cap) or the CPU-only desktop targets; per-segment LM re-ranking alone — Asteria measured its ceiling at 60–62 %.

**Romanization output**: with tones typed, TL / POJ output has little homophone ambiguity; the gain from either approach is in Hanji output and toneless input. Per-word script choice belongs to Hàn-Lô lām mode only — see Summary.

---

## 5. Low-resource neural re-ranker

Research note 2026-12-11 (maintainer discussion). Nothing here is scheduled.

### Readings are not needed for a re-ranker

BopoMola's re-ranker 會意 is a plain character LM: each training sequence is `BOS` + Hanji, with no Bopomofo (`docs/training.md:157`). The reading constraint comes from the lattice — the model only picks among candidates the decoder already matched to the input. For us the walker plays that role, so a re-ranker learns "which Hanji / Han-Lo sentence reads naturally" and trains on text without readings. Readings stay necessary for n-gram counts over `(漢字, TL)` words and for the evaluation set.

### Approaches, ranked by fit

| Approach | Fit for us |
|---|---|
| Transfer: continue pretraining a Mandarin character model on Taigi text | Best fit. Taigi Hanji overlap Mandarin heavily; the model only has to learn Taigi word choice and order. 會意 (SJ-SR-10-31M, CC BY-SA 4.0) is a ready starting point |
| Re-rank only, never generate | Already the design: discrimination needs less data than generation, and the lattice rejects invented text (BopoMola re-ranks its top 8 only, `docs/spec/models.md:342`) |
| Parameter-efficient fine-tuning (LoRA / adapters) | Less overfitting on a small corpus; small weight delta |
| Data augmentation (台華 parallel text, 教典 example-sentence substitution, LLM synthesis with human review) | Fills colloquial gaps; unreviewed LLM Taigi teaches its errors |
| Distillation from a large model | Needs a good Taigi teacher model; none exists today |
| A smaller model (a few M parameters) | Matches small data; the only size with a chance at the iOS 64 MB cap |

### Constraints of reusing 會意

- **License**: CC BY-SA 4.0 — fine-tuned weights ship under CC BY-SA 4.0 with attribution (Wikipedia, Tatoeba, OpenSubtitles citation; `LICENSES/data.md:71`). Code stays Apache-2.0; BopoMola licenses code and weights separately the same way.
- **Only int8 weights are public**: the f32 `tinylm-L.npz` is not released (`docs/releases/sj-sr-10-31m.md:42`); fine-tuning starts from dequantized int8.
- **No training code**: the architecture is specified (`tools/lib/tinylm.py` `NumpyLM`); the training loop must be written.
- **Vocabulary**: 10,374 characters seen ≥ 5 times in Mandarin text (`docs/training.md:150`; `docs/spec/models.md:339`). Taigi-specific Hanji and all romanization (Han-Lo tokens) are likely UNK — coverage unmeasured; extending the vocabulary means new embeddings learned from scratch.
- **Mandarin prior**: on homophones it leans to Mandarin wording (要 over 欲, 在 over 佇) until fine-tuning moves it.
- **Memory**: 30.9 MB file, 250 MiB inference cap (`docs/spec/models.md:339, 342`) — desktop-only as is.

### Social-media scraping

Facebook / Threads text is not a usable source: Meta's terms forbid automated collection without permission, posts carry personal data and their authors' copyright, and nothing scraped can be redistributed under the CC BY-SA terms the weights need. The text is also mostly Mandarin with Taigi in Mandarin-phonetic spellings (哩賀, 母湯) that map to no `(漢字, TL)` word.

### Order

1. Evaluation set (§4 item 1) — a few hundred reviewed `context|sentence|reading` rows; low-resource training overfits easily, so a guarded holdout matters more, not less.
2. Inventory licensed Taigi text (corpora with explicit licences, author permission, transcribed Taigi broadcasts) — plain text counts, readings optional.
3. Experiment: 會意 + extended vocabulary, continued pretraining on the inventory; compare whole-sentence top-1 against the current walker on the evaluation set. How far transfer lowers the data floor is unknown until measured.
4. Deployment (size, iOS memory, desktop-only) only if step 3 shows a gain.
