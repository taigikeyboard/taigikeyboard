# Live conversion in model-based IMEs — survey

> **Type**: Research report (frozen snapshot)
> **Question**: TaigiKeyboard's TL / POJ preedit shows the text as typed; the whole-sentence pick (the walker's best path) sits only in candidate slot 0 and must be picked. Only desktop TPS converts the preedit while typing (`docs/architecture/desktop-tps-hanji-conversion-roadmap.md`). How do IMEs that choose candidates with a language model show that choice **before Enter** — and what would carry over to TL / POJ and to mobile?
> **Scope**: only `references/` IMEs whose candidate choice comes from a model — statistical n-gram, neural or LLM (maintainer, 2026-12-08). Rule- or table-only IMEs are out.
> **Related**: [`../references/auto-conversion-reference.md`](../references/auto-conversion-reference.md) (Asteria, BopoMola) · [`2026-12-07-hanlo-usage-tsbp.md`](2026-12-07-hanlo-usage-tsbp.md)

## Summary

- **Live conversion = the top whole-input candidate shown as the preedit.** In every implementation it is a thin layer over the normal candidate request, not a separate engine (azooKey: `AzooKeyKanaKanjiConverter/Docs/conversion_algorithms.md:191-193`).
- **The unfinished tail stays as typed.** Every implementation shows raw input wherever the best candidate does not cover it (azooKey, hazkey, rakukan, Asteria); several skip converting at all until 2–3 characters. This is the rule desktop TPS already follows (closed syllables converted, the open one as typed).
- **Enter commits exactly what is shown (WYSIWYG).** rakukan learned it from bugs where a never-shown result got committed; Asteria, setsuna, karukan, azooKey do the same. Our TPS conversion already does.
- **Anti-flicker is the hard part**: freezing settled text (karukan chunks, azooKey first-clause auto-commit), biasing the shown end toward stable forms (setsuna), raw display right after Backspace (azooKey-Desktop). A length-ratio guard is a documented failure (rakukan).
- **Accepting a live result usually does not teach** — only explicit picks do (azooKey iOS, setsuna, rakukan, karukan, mozc). Only akaza learns from every commit. Matches our TPS rule B4.
- **Defaults split**: 5 of 9 live implementations ship it **on** (azooKey iOS, azooKey-Desktop, hazkey, karukan, setsuna / rittoku); 3 ship it **off** (rakukan, akaza, Asteria). Every on-by-default one keeps a quick way back to the raw input.
- **Synchronous is enough for a lattice / n-gram engine** (akaza, setsuna ≈ 1 ms, karukan cached chunks). Async plus a generation counter that drops stale results is needed only for LLM inference (Asteria, rakukan, Bonolith, Sumibi ambient). Our walker is synchronous and already runs per key for slot 0.

## Repos read

| Repo | Revision | Model | Live conversion |
| --- | --- | --- | --- |
| `AzooKeyKanaKanjiConverter/` | `fddde10` (2026-11-22) | lattice + Zenzai neural | engine for the four below |
| `azooKey/` (iOS) | `568849c3` (2026-11-24) | same | on by default |
| `azooKey-Desktop/` (macOS) | `ae198fc` (2026-11-23) | same | on by default |
| `azooKey-Windows/` | `65835aa` (2026-03-18) | same | always |
| `hazkey/` (Fcitx5) | `23c78b1` (2026-02-28) | same | on for ≥ 2 chars |
| `karukan/` | `2f0a00a` (2026-11-21) | LLM, main + light | on by default |
| `setsuna-ime/`, `rittoku-ime/` (fork) | `a387c85`, `66c194c` | non-autoregressive neural + optional LM rerank | on by default, ≥ 3 chars |
| `rakukan/` | `6b7e0ca` (2026-11-21) | LLM (jinen) + dictionary | off by default |
| `Asteria-Japanese-IME/` | `f7a581c` (2026-12-07) | Mozc + LLM | off by default |
| `akaza/` | `4672228` (2026-06-08) | n-gram | off by default |
| `mozc/` | `ebe10d6c8` (2026-11-25) | statistical lattice | none — auto-convert on punctuation only, off |
| `Bonolith/`, `fcitx5-slm-ime/`, `ibus-jig/`, `Sumibi/` | — | LLM / small LM | none — explicit convert key |
| `Kanaemi/` | `38a3de3` | statistical ranking | none, by design ("convert only when the user asks", `docs/concept.md:35`) |
| `ainuKey/` | `c69c6fe` | n-gram completion; LSTM experiment | none (rule-based conversion) |

Not in scope: Bopomofo IMEs except BopoMola (covered in `auto-conversion-reference.md`), Taigi IMEs, RIME, mobile keyboard frameworks — none chooses candidates with a model.

## Findings by question

### 1. What the preedit shows, and when it updates

| Repo | Shown | Trigger |
| --- | --- | --- |
| azooKey iOS | top exact-match candidate covering the whole input, else raw; never a 1-char input; a final clause shorter than 2 chars shown as kana | every key (`azooKey/Keyboard/Display/LiveConversionManager.swift:66-72, 122-131`) |
| azooKey-Desktop | `mainResults.first` when > 1 char; raw after Backspace; candidate window hidden while composing | every insert (`Core/.../SegmentsManager.swift:324-336, 1100-1110`) |
| azooKey-Windows | selected candidate + unconverted suffix appended raw | every key (`crates/client/src/engine/composition.rs:372-392`) |
| hazkey | first exact-match result; raw when empty | every key; modes Always / ForMultipleChars / Disabled (`hazkey-settings/config_definitions.h:36-40`) |
| karukan | converted text, whole buffer re-chunked each key, results cached | every key, synchronous (`karukan/CLAUDE.md:206`) |
| setsuna / rittoku | converted; the key draws with the cached list, the new result lands when the engine answers (waits 4 ms) | every key, async (`crates/ime-core/src/engine_bridge/live_cache.rs:9-13`, `state.rs:43-47`) |
| rakukan | top candidate + pending romaji appended | 80 ms pause, refreshed at least every 400 ms while typing (`crates/rakukan-tsf/src/engine/config.rs:281-321`; `tsf/candidate_window.rs:2289`) |
| Asteria | the background Space conversion, reading until it answers | 20 ms (GPU) / 450 ms (CPU) after a pause (`docs/adr/0077-live-conversion.md:14-19`) |
| akaza | converted; candidate table hidden | every change, synchronous (`ibus-akaza/src/current_state.rs:446-449`) |

### 2. The unfinished tail

- Shown raw wherever the best candidate does not cover it (azooKey `LiveConversionManager.swift:69-72`; hazkey `state.swift:366-408` — no composition separator, so a trailing romaji letter breaks the exact match).
- Don't convert a tail that cannot be final: rakukan skips conversion while the reading ends in a consonant, "those results were always thrown away" (`rakukan/CHANGELOG.md:275`); karukan never sends an unfinished romaji tail to the model (`CLAUDE.md:205`).
- Asteria appends text typed after the shown conversion as plain reading so the display does not flicker back, and reverts to the reading when it stops matching (`docs/adr/0077-live-conversion.md:22-23`).
- karukan settles a lone trailing `n` ahead of time (`nihon` → 日本), a Japanese-specific case (`CLAUDE.md:203`).

### 3. Commit semantics

- **Enter = as shown**: azooKey (`InputManager.swift:442-443`), azooKey-Desktop (`InputState.swift:136-141`), karukan, setsuna (waits up to 1 s for an in-flight result, `state.rs:37-40`), Asteria (Space's first candidate always equals what was shown, `0077:25-26`). rakukan made it an invariant after three paths committed text never shown (`CHANGELOG.md:330`).
- **As-typed escape**: F6–F10 commit as hiragana / katakana / romaji on the desktops (azooKey-Desktop `InputState.swift:152-163`, azooKey-Windows, hazkey); Esc returns to the raw reading first (karukan `docs/key-bindings.md:13`, setsuna `config.rs:521-524`); azooKey iOS relies on raw-script candidates in the bar (`Docs/conversion_algorithms.md:186-188`).
- **Segment editing**: azooKey-Desktop Space opens selection, Shift+←/→ resizes, → commits a prefix (`SegmentsManager.swift:339-368`, `InputState.swift:286-291`); rakukan Shift+←/→ range from the start, Enter commits it, live conversion resumes on the rest (`README.md:23`). azooKey iOS gives up caret movement while live (`Docs/conversion_algorithms.md:109`) — a caret move commits (`InputManager.swift:702-705`).
- **Partial commit**: a candidate tap commits a prefix (azooKey `InputManager.swift:350-367`); Enter with an unconverted suffix commits the prefix only (azooKey-Windows `composition.rs:142-150`).

### 4. Stability

- **Freeze settled text**: karukan chunks of ≤ 30 reading chars stop changing once behind the caret (`CLAUDE.md:204`, `docs/chunking.md:11`); azooKey iOS auto-commits the first clause after it stays the same for N updates (N = 16 / 13 / 10 / 6, default 16; `LiveConversionManager.swift:136-154`).
- **Bias the shown end**: setsuna penalizes (default 3.0) a shown end that keeps switching, preferring 明日え over 明日絵 (`config.rs:505-510, 693`).
- **Prefix guard**: rakukan extends the shown preview only if its reading is still a prefix of the current reading; the earlier length-ratio guard wrongly reverted ≈ 160 times a month (`CHANGELOG.md:239`).
- **Literal protection**: rakukan keeps digits and Latin out of conversion (`README.md:14`).

### 5. Model, latency and fallback

- **Synchronous where the model is cheap**: akaza (n-gram), setsuna (≈ 1 ms / sentence on CPU, `README.md:3`), karukan (cache keyed by reading, left context, model role, beam width — only edited chunks reach the model, `CLAUDE.md:206`).
- **Async with stale-result drop for LLMs**: generation counters in rakukan (`candidate_window.rs:2688-2695`), Asteria (`docs/SPEC.md:156` — dictionary result first, model update second), Bonolith (`src/engine/mod.rs:449-460`), Sumibi ambient (result applied only if the text is unchanged, `AMBIENT.md:90-94`).
- **Budgets and fallback**: karukan 500 ms per live call, an overrunning model rested 2–60 s while a light model takes over, no model → kana + dictionary (`CLAUDE.md:202, 214`); Asteria median 323–541 ms last key → shown on its test machine (`0077:32-37`).
- **Context fed**: committed left text plus already-converted earlier chunks (karukan, setsuna, fcitx5-slm-ime last 100 chars); keep raw-reading echoes out of it (rakukan `README.md:65`).
- **Zenzai and live conversion**: the neural path skips the lattice cache (`KanaKanjiConverter.swift:1233`) and rich candidates are "not recommended for live conversion" (`ConvertRequestOptions.swift:245`).

### 6. Learning

| Teaches on accepting a live result | Repos |
| --- | --- |
| No — explicit picks only | azooKey iOS (Enter calls `updateLog` only, `InputManager.swift:432-483`), setsuna (`handlers.rs:761, 1476-1477`), mozc (`user_segment_history_rewriter.cc:710, 822`) |
| Limited | rakukan (dictionary surfaces only, `CHANGELOG.md:385`), karukan (surfaces ≤ 50 chars, `karukan-engine/src/learning.rs:33-36`) |
| Yes | akaza (`context.rs:369-374`), azooKey-Desktop when the shown text matches a candidate (`SegmentsManager.swift:847-849`), hazkey (`state.swift:182-187`) |
| Never learns | azooKey-Windows |

Auto-committed first clauses on azooKey iOS go through the pick path and do teach (`InputManager.swift:1021`).

### 7. Low-resource evidence (ainuKey)

A word-level LSTM (4.2M params, ≈ 4 MB int8) on a 1.09M-token Ainu corpus overfits by epoch ≈ 7 — data, not model size, is the limit — yet beat the n-gram by 7 points of keystroke savings (38.3 vs 31.3); combining both added nothing (`ainuKey/tools/neural/README.md:22-59`). The shipped path is the n-gram, with the typed word always candidate 0 (`src/candidates.rs:30-75`).

## Evaluation for TaigiKeyboard

What already exists (grounded in code): the walker's best path is computed per key for slot 0; desktop TPS has the full live-conversion machinery — closed part converted, open reading as typed, ↓ at the caret, Enter as shown, Shift+Enter as typed, explicit picks only teach (`engine/composing/src/conversion.rs`, gated to TPS buffers at `:236-239`; desktop enables it under TPS only, `desktop/crates/taigi-desktop-core/src/settings/document.rs:417`). Extending it to TL / POJ reverses two recorded decisions: `behavioral-invariants.md` §30 (TL / POJ preedit shows the text as typed) and U8 (TL and POJ untouched).

| Survey practice | Fit for TL / POJ |
| --- | --- |
| Unfinished tail as typed | Needs a TL / POJ "closed syllable" rule. TPS closes on a tone mark or Space; romanization is ambiguous (`tsia` may still take `h`). Candidates: a tone digit closes; a following onset closes the previous syllable; toneless syllables close only on lookahead. |
| Enter as shown + as-typed escape | Desktop: Shift+Enter (as TPS). Mobile has none — the §34 typed-text candidate in the strip is the natural escape (azooKey iOS uses the bar the same way). |
| Freeze settled text | Our walker re-walks the whole buffer; a karukan-style freeze or azooKey first-clause auto-commit is new work. |
| Explicit picks only teach | Already our rule (TPS B4). |
| Synchronous | Fits: the walker is a lattice decode already run per key. |
| Raw output is valid | Unlike kana, typed TL / POJ is a legitimate final script. Romanization-led output gains little from live conversion except tone marks for toneless input; the main gain is Hanji-led output. |
| Default | Survey splits; every on-by-default implementation keeps a fast way back to the raw input. |

Mobile is the least-charted part: only azooKey iOS ships live conversion in a keyboard extension (`setMarkedText`, `DisplayedTextManager.swift:147-150`); no Android model-based IME in the set does.

## Open decisions (for the maintainer)

1. Platforms: desktop TL / POJ first (reusing the TPS conversion), or desktop and mobile together.
2. ~~Which script the live preedit shows~~ — **decided 2026-12-08**: both — the lead script (Hanji-led shows Hanji, romanization-led shows the dictionary romanization); one switch, working name 「漢字羅馬字自動轉」 with a one-sentence description so it does not read as Hanji ↔ romanization conversion. Final Taigi wording and the English label are checked against platform guidelines when the setting is added.
3. The TL / POJ closed-syllable rule.
4. Freeze / anti-flicker policy for long compositions.
5. Default of the switch.
