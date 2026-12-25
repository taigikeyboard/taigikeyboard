# Mainstream IME Comparison

> **Type**: Reference index
> **Purpose**: Centralised cross-reference of every mainstream IME / keyboard repo cloned under `references/`, plus a few external projects worth knowing. Read this **before** writing a `Best practices alignment` section in a plan, before designing a new engine slice, or before asserting "Project X already does Y".
> **Status**: Authoritative as of 2026-09-24. Update when adding a new repo under `references/` or when an existing deep-dive doc lands in `docs/references/`.
> **Getting the clones**: `references/` is gitignored — run `tools/sync-references.sh` to clone the whole roster (taigikeyboard-org forks preferred, upstream otherwise; `mozc` shallow, `keyboardkit9.9.0` + `fcitx5` tag-pinned) and fast-forward existing clones. Keep that script's roster in sync with this file.
> **Related deep-dives**:
> - [`khiin-reference.md`](./khiin-reference.md) — khiin-rs DP segmentation + bigram + dual-trie
> - [`rime-reference.md`](./rime-reference.md) — librime Pipeline / Spelling Algebra / user-dict decay
> - [`chiakey-reference.md`](./chiakey-reference.md) — ChiaKey lexicon release contract / learning store / IME↔helper coordination / updater trust chain
> - [`auto-conversion-reference.md`](./auto-conversion-reference.md) — Asteria + BopoMola automatic whole-sentence conversion (generation vs n-gram beam + re-rank)

---

## How to use this file

1. **TL;DR matrix** below gives one row per repo + the dimensions TaigiKeyboard cares about (segmentation, ranking, user adaptation, tone handling, license, platform).
2. **Topic index** maps "I am working on X" → "read these repos in order".
3. **Per-repo cards** give a 1-screen summary of *what / why we care / where to look*. They are intentionally short. For depth, follow the deep-dive link if one exists, otherwise grep the path listed under "Where to look".
4. **External pointers** at the bottom list important IMEs not under `references/` — clone them on demand.

> ⚠️ This file is a **snapshot**. Each repo's upstream evolves. Before quoting line numbers in a PR, `git -C references/<repo> log -1 --format='%H %ad'` to record the SHA you read, or re-grep on the current checkout.

---

## TL;DR matrix

| # | Repo (under `references/`) | Lang | Platform | Type | Segmentation / Lattice | Candidate ranking | User adaptation | Tone / Syllabifier | License | Why we keep it |
|---|---|---|---|---|---|---|---|---|---|---|
| 1 | `azooKey/` | Swift / SwiftUI | iOS (KeyboardExt) | Full IME (Japanese) | Kana → kanji DP with Mozc-style cost | Frequency + custom dict + neural LM (`zenz-v3`) | Commit history → personal dict; on-device | Kana syllable rules | MIT (azooKey core) | UI vocabulary, action model, Flick/QWERTY dual-track (card #1) |
| 2 | `azooKey-Desktop/` | Swift | macOS (IMK) | Full IME | Same engine as azooKey iOS, exposed via Input Method Kit | Same | Shared user dict format | Shared | MIT | macOS IMK integration patterns; useful if Taigi ever ships Mac |
| 3 | `CustardKit/` | Swift + JSON | Cross (data format) | Layout DSL | n/a | n/a | n/a | n/a | MIT | Declarative custom-tab JSON schema. Reference for any "export keyboard layout to file" feature |
| 4 | `keyboardkit9.9.0/` | Swift | iOS (framework) | Framework | n/a (host-defined) | n/a | n/a | n/a | MIT (open) + commercial Pro | What our iOS keyboard *runs on top of*. Vendor SDK; consult `KeyboardKit-Documentation/` first |
| 5 | `KeyboardKit-Documentation/` | (markdown) | iOS | Docs | — | — | — | — | MIT | Authoritative KK API docs; treat as gospel before WebSearching |
| 6 | `florisboard/` | Kotlin | Android (IME) | Full keyboard | NLP module gutted in OSS (`libnative/dummy`) — v0.6 milestone | Suggestion engine **not shipped** in OSS | Clipboard history, theme | n/a (text layout only) | Apache 2.0 | **Architecture mirror** for our Android side. Subclassing patterns, IME service skeleton, snygg theming DSL, Compose IME UI. Engine logic *not* here |
| 7 | `Hamster/` | Swift + librime (C++) | iOS | RIME wrapper | Delegates to librime | librime's Spelling Algebra | librime user dict (LevelDB) | librime syllabifier | MIT (v2.1.0+) | How to **embed librime as an iOS framework**; LibrimeKit GitHub Actions build pattern. Closed-source from "Cang" v3+ |
| 8 | `librime/` | C++ | Cross (desktop) | Engine core | DAG segmentation (Aho-Corasick over prism) + Viterbi | Spelling Algebra penalties + LevelDB user dict with dynamic weight + time decay (`exp((ta-t)/200)`) | LevelDB key-value: `commits / dee / tick` | Per-schema YAML (e.g. luna_pinyin) | BSD | Industry-canonical reference for **modular IME pipeline** and **user dict math**. **Deep-dive**: `rime-reference.md` |
| 9 | `librime-predict/` | C++ | Cross | RIME plugin | n/a | Standalone next-word predictor table (`predict.db`) | Reads but does not write user state | n/a | BSD | Minimal predictor reference — fewer than 10 source files. Useful if we ever ship a configurable next-word switch instead of always-on |
| 10 | `rime-moetaigi/` | YAML + dict | Cross (RIME schema) | Schema data | DAG inherits from librime | Frequency from MOE corpus + 楊允言 word stats | Auto user-phrase via librime | TPS (Bopomofo-style) + 9 tone marks | CC0 | **Only mainstream RIME-based Taigi schema**. Reference for keyboard layout, tone-mark placement, Mandarin reverse-lookup mode, TPS-display mode |
| 11 | `McBopomofo/` | Swift + Obj-C++ + C++ | macOS (IMK) | Full IME | **Gramambular**: ReadingGrid + Span + Node, DAG with topological sort + relaxation | Unigram log-prob + Max-Match weighting (`fscale=2.7`) + heterophone penalties (×0.5 / ×0.25 / floor) | UserPhrasesLM + ExcludedPhrases; **per-syllable epsilon boost** prevents single-char overpowering multi-syllable | Bopomofo syllable validator | MIT | Cleanest open-source **Mandarin IME with deep algorithm doc**. `algorithm.md` is mandatory reading before touching our lattice walker. The epsilon-boost trick (`McBopomofoLM.cpp:120`) is directly relevant to Taigi user_freq_boost |
| 12 | `khiin-rs/` | Rust | Desktop (Win/Linux) | Full IME (Taigi) | Word-level DP over `cost_map` with `ln(1/p^FREQ)/word_len^LET * n_syls^SYL` | Unigram `n` then conversion weight (`select_conversions.sql`); `bigrams` table is schema only — the join is commented out | SQLite `unigrams`; nothing in `khiin/src/` writes n-gram counts | POJ/TL syllable regex + Telex tones (`s/f/l/j`) | MIT | **Most architecturally aligned with us**. Our lattice walker cost (`engine/composing/src/lattice/cost.rs`) ports its segmenter. **Deep-dive**: `khiin-reference.md` |
| 15 | `lexical-models/` (Keyman) | TypeScript | Cross (Keyman) | Predictive model registry | Trie-based wordlist + frequency | Keyman's prediction algorithm | Not in scope | n/a (per-locale) | MIT | **Folder convention** (`release/<author>/<bcp47>.<uniq>/`) for shipping pluggable predictive models. Worth borrowing if we ever externalise dictionary distribution |
| 16 | `trime/` | Kotlin/Java + JNI (C++) | Android (IME) | RIME wrapper | Delegates to librime | librime's Spelling Algebra | librime user dict (LevelDB) | librime syllabifier (per-schema YAML) | **GPL-3.0-or-later** | **Android counterpart to Hamster** — only open-source, actively-maintained reference for embedding a native engine into an Android IME via JNI. Async `RimeDispatcher`/`RimeDaemon`/`RimeSession` pattern + 3 candidate-UI modes + on-device RIME data deployment |
| 17 | `mozc/` | C++ (Bazel) | Cross (Android lib / macOS / Win / Linux / ChromeOS) | Full IME (Japanese, Google) | Connector-cost **lattice + Viterbi** (`converter/lattice.cc`, `immutable_converter.cc`, `nbest_generator.cc`) | Connection-matrix + POS cost + segment rerank (`rewriter/`) | `dictionary/user_dictionary.cc` + storage + suppression dict | Kana composer (`composer/`) | BSD-3-Clause | **Canonical n-gram + lattice + Viterbi reference** that modern Japanese IMEs (azooKey incl.) trace lineage to. Promoted from external pointer → cloned `afbf1d089` (2026-05-27) |
| 18 | `rakukan/` | Rust | Windows (TSF) | Full IME (Japanese, LLM) | LLM (llama.cpp `jinen`) + mozc/SKK dict merge; live-conversion + range-select flow | Dict-merge + user-dict learning + literal (digit/alpha) protection | `rakukan-dict` user dict; immediate commit learning | Kana/romaji (`engine/kana.rs`, `romaji/`) | MIT | **Rust IME with out-of-process engine-host** (`rakukan-engine-host.exe` over Named-Pipe + postcard RPC) + **live conversion**. Closest arch analogue for our Rust-engine FFI + continuous input. `ea8e151` (2026-05-29) |
| 19 | `PIME/` | C++ + Python/Node/Go | Windows (TSF) | IME framework (multi-backend host) | per-backend (hosts libchewing, McBopomofoWeb, …) | per-backend | per-backend | per-backend | LGPL-2.1 (mixed; per-part) | **Out-of-process multi-backend IME host**: TSF C++ shell ↔ python/node/go server over JSON (`backends.json`). Reference for hosting a foreign engine (e.g. McBopomofoWeb node backend) behind one Windows IME shell. `571759f` (2026-05-16) |
| 20 | `MacishType/` | Swift + JavaScript | macOS (IMK) | IME shell (JS-pluggable) | engine-defined (external JS) | engine-defined | engine-defined | engine-defined | MIT | **Native-look candidate window** (horizontal / vertical / expandable, app-accent-color match) + **JS-pluggable engine** with `manifest.json`-generated Settings UI. Reference for candidate-window layouts + config-driven engine plugin. `8a6cb3a` (2026-05-27) |
| 21 | `PhahTaigi_iOS/` | Swift (Realm + RxSwift) | iOS (KeyboardExt) | Full IME (Taigi) | Prefix lookup over Realm dict; no lattice | Realm dict frequency | None on-device | POJ/TL (tone-optional) | GPL-3.0 | **Closest iOS Taigi-IME prior art** — keyboard-extension structure, Realm dict store, Han-lo mixed candidates. The "Hanji-with-romanization commits romanization in one tap" UX our §34/S22 literal-roman candidate mirrors ("PhahTaigi parity"). Stale (`bd91e46`, 2022-03-03) |
| 22 | `rime-phah-taibun/` | YAML + Lua + Python | Cross (RIME schema) | Schema data | DAG inherits from librime | Frequency from 7 public corpora (~220K entries) | Auto user-phrase via librime | POJ/TL (tone-optional) + Mandarin reverse lookup | MIT | **Second mainstream RIME Taigi schema** (sibling of #10 `rime-moetaigi`) — larger corpus, 16 Lua modules, Han/Roman mixed output, tone-optional typing. Reference for POJ/TL-unified schema + corpus merge + Mandarin reverse-lookup. Active (`d569c0e`, 2026-06-10) |

| 23 | `vChewing-macOS/` | Swift 6 (SPM multi-package) | macOS (IMK) | Full IME (Mandarin) | **Homa** — DAG dynamic programming assembler (documented in `algorithm.md`) | LangModelAssembly convergence + VanguardLexicon | User phrase editor (`vChewing_PhraseEditorUI`) | **Tekkon** phonabet composer (ㄅㄆㄇ, multi-layout) | MIT-NTL | Actively-maintained macOS IMK IME with a **Chinese-language `algorithm.md`** covering FSM + DAG assembler + LM convergence. Sibling reading to #11 McBopomofo. `a4cccea6` (2026-08-16) |
| 24 | `vChewing-LibVanguard/` | Swift 6.2 (SPM) | Cross (iOS/macOS/Catalyst/visionOS) | Engine only (no UI) | **Homa** sentence assembler | **CandidateKit** | **LexiconKit** + TrieKit | **Tekkon** (vendored copy) | **LGPL-3.0-or-later** | vChewing's engine being **decoupled from macOS frameworks** into a cross-platform Swift package — the same "platform-agnostic engine core" move our Rust engine made. Early stage. `68b63f2` (2026-05-23) |
| 25 | `Tekkon/` | Swift | Cross (SPM) | Phonabet composer | n/a | n/a | n/a | 🔑 **Incremental keystroke → syllable state machine** (ㄅㄆㄇ + multiple keyboard layouts + pinyin trie) | LGPL-3.0-or-later + custom Section-7 exception | Upstream of the Tekkon vendored in #23/#24. **The closest structural analogue to our TPS composing** — same "is this key the previous syllable's coda or the next syllable's onset" ambiguity we hit in #392/#394/#553. `13c4e7a` (2026-08-09) |
| 26 | `ChiaKey/` | Obj-C++ / C++ | macOS (IMK) | Full IME (Mandarin, Yahoo! KeyKey revival) | Manjusri bigram `Graph::walk` over SQLite | unigram + bigram log-prob + learned overrides | 🔑 Capped `LearningStore` (fewest-selections-then-LRU eviction, corpus-measured capacities) + context-keyed → generalized overrides | Bopomofo (`Formosa`) | BSD-style (Yahoo! 2012 + Chiaki.C 2026) | Engine is legacy; the value is **around** it: versioned lexicon release contract (manifest + cross-origin `SHA256SUMS` + atomic symlink + runtime-settled prune/rollback), `Runtime`/`Engine` host-neutral facade with commit ack, XPC-free IME↔helper coordination, updater team-pin + `spctl` chain, beta/stable release workflow. **Deep-dive**: `chiakey-reference.md`. `89aebc8c` (2026-09-18) |
| 27 | `KeyKey/` | C++ / Obj-C++ / C++-CLI | macOS (IMK + legacy TSM) + **Windows (IMM32)** | Full IME (Mandarin, Yahoo! KeyKey 1.1.2528 source drop, 2012) | Manjusri bigram `Graph` walk (ancestor of #26) | unigram + bigram log-prob | user phrase DB (`BPMFUserPhraseHelper`), import/export over RPC | Bopomofo (`Formosa`) | New BSD (Yahoo! 2012); OpenVanilla parts MIT | Frozen 2012 ancestor of #26; unique parts are the **Windows IMM32 loader** = thin `BaseIME` DLL ↔ `BaseIMEServer.exe` over MS-RPC (`BIServerRPCInterface.idl` — `BISHandleKey` returns composition / reading / candidate page / action verb in one call; server owns all UI; `ServerShooter` restart-for-DB-update), the full **Takao distribution pipeline** (`DatabaseCooker` Makefiles, `Manjusri/Tools/*.rb` corpus → LM), extra OpenVanilla modules (`OVAFHomophoneLookup`, `OVOFHanConvert`, `YKAFOneKey`, `OVIMTibetan`…). Corpus data itself is absent (README pointers only). `81e05f0` (2012-12-04) |
| 28 | `KeyKey41-Eten-Tribute/` | C++ (CMake) | **Windows (TSF)** | Full IME (Mandarin, KeyKey-style on McBopomofo) | McBopomofo **Gramambular 2** (vendored, `src/Server/Engine/gramambular2/`) | McBopomofoLM unigram + UserOverrideModel | `UserPhrasesLM` + user-phrase files watched and hot-reloaded by the server | Bopomofo (Eten 41-key + standard layouts) | MIT | **Modern TSF client ↔ server split**: thin `McBopomofoTIP_v2.dll` per host ↔ one `McBopomofoServer.exe` over Named Pipe; server owns engine + settings + candidate / tooltip HWNDs; client routes between TSF UIElement and server popup. x64 + real x86/WOW64 TIPs in one WiX MSI. Closest living peer of our Windows TSF DLL. `82a721e` (2026-08-28) |
| 29 | `fcitx5/` | C++ | Linux (Fcitx5 framework) | IME framework | n/a (engine-defined) | n/a | n/a | n/a | LGPL-2.1-or-later | **Headers our Fcitx5 addon compiles against** (`linux/fcitx5/`): `InputMethodEngineV2/V3`, `CommonCandidateList`, `InputPanel`, `SurroundingText`, `FCITX_ADDON_FACTORY`. Shallow clone pinned at **5.1.7** = Ubuntu 24.04 package; `make -C linux check-cpp` syntax-checks against it. `8274ece` (2024-01-16) |
| 30 | `hazkey/` | C++ + Swift | Linux (Fcitx5 addon) | Full IME (Japanese, azooKey engine) | azooKey `KanaKanjiConverterModule` (#1) | azooKey + optional Zenzai neural LM (llama.cpp) | azooKey learning data, `SaveLearningData` over IPC | Kana (azooKey `ComposingText`) | MIT | **Fcitx5 addon ↔ out-of-process Swift engine server** over a Unix socket with **protobuf** envelopes (`protocol/*.proto`), `flock` + PID lock file single-instance server, Qt settings app talking to the same server. Only open Fcitx5 IME in our set; contrast with our in-process `taigi-linux-ffi` staticlib. `23c78b1` (2026-02-28) |
| 31 | `McBopomofoWeb/` | TypeScript | Browser, Chrome OS, PIME, CLI | Full IME (Mandarin) | **Gramambular 2** ported to TypeScript (`src/Gramambular2/`) | McBopomofo language model (#11) + user override | localStorage + IndexedDB in the example page | Bopomofo (`src/Mandarin/`) | MIT | **The browser IME reference**: synchronous `keydown` → `InputController` → `InputUI`, caret-anchored panel through a mirror element, Playwright by real keystrokes. Basis of `docs/architecture/web-roadmap.md`. `60ad99ef0` (2026-10-27) |
| 32 | `Asteria-Japanese-IME/` | C++ (Mozc patch) + Rust | Windows (TSF) | Full IME (Japanese, LLM) | Mozc lattice top-4 + **model-generated whole sentences**, kept only if the lattice explains the reading | λ·zenz log P + w·LLM log P over generated + lattice sentences; previous text 40–120 chars | Exact-sentence replay (same reading + context) | Romaji → kana (Mozc composer) | AGPL-3.0-only (code, since 2026-12-02); model weights CC BY-SA 4.0 | **Generate-then-verify conversion**: measured that re-ranking lattice candidates stalls at 60–62 % while generation reaches 85–91.5 %. GPU-resident. **Deep-dive**: `auto-conversion-reference.md`. `f7a581c` (2026-12-07) |
| 33 | `BopoMola/` | Rust | macOS (IMK) + Windows (TSF) | Full IME (Mandarin Bopomofo) | Per-keystroke **beam 64** over lexicon words, merged on last two words | λ-interpolated bigram + trigram + Brown-class backoff + KN continuation, then a 31M char model re-ranks top-8 in the background | (1–2 preceding Hanji, reading)-keyed learning, 14-day half-life | Bopomofo, sandhi via alternate readings | Apache-2.0 (code); LM + weights CC BY-SA 4.0 | **CPU-only whole-sentence n-gram decoder** with ~96 % sentence accuracy, 3.3 ms per key; the closest model for our walker. **Deep-dive**: `auto-conversion-reference.md`. `c82d102` (2026-12-07) |

---

## Topic index

If you are working on… → read these in order.

### Segmentation / lattice (DP, DAG, Viterbi)

1. **`McBopomofo/algorithm.md`** — clearest pedagogical write-up (ReadingGrid, Spans, topological-sort relaxation). Required reading before touching `engine/composing/src/lattice/walker.rs`.
2. **`khiin-rs/khiin/src/data/segmenter.rs`** — word-level DP cost function. Ported as our walker cost (`engine/composing/src/lattice/cost.rs`).
3. **`librime/src/rime/algo/syllabifier.cc`** — DAG construction with prism (double-array trie). Industry baseline.
4. **`mozc/src/converter/immutable_converter.cc` + `lattice.cc` + `nbest_generator.cc`** — full connection-cost **Viterbi** + N-best. The "do it properly" end of the spectrum; read when justifying whether a Taigi slice needs a real connection matrix or the cheaper topological-sort relaxation (McBopomofo) / our walker suffices.
5. **`vChewing-macOS/algorithm.md`** (#23) — Chinese-language write-up of the **Homa** DAG dynamic-programming assembler + input FSM + language-model convergence. Sibling to McBopomofo's `algorithm.md`; useful as a second opinion on the same problem class. Source in `vChewing-LibVanguard/Sources/_Modules/Homa/` (#24).
6. **`auto-conversion-reference.md`** (#32, #33) — automatic whole-sentence conversion: BopoMola's per-keystroke n-gram beam decoder + small re-ranker, Asteria's generate-then-verify. Read before any plan for automatic conversion; per-word Hanji-or-romanization choice targets Hàn-Lô lām mode (see its Summary).

### Candidate ranking (user_freq, recency, bigram)

1. **`librime` user-dict math** — `src/rime/dict/user_dictionary.cc` for `formula_d(d, t, da, ta) = d + da * exp((ta - t)/200)`. Time-decay formula reference. See `rime-reference.md`.
2. **`McBopomofo` epsilon boost** — `Source/Engine/McBopomofoLM.cpp:120`. Single-char user phrases get `topScore + 1e-9` so they don't always beat multi-syllable. Our counterpart: `WALKER_SINGLE_SYLLABLE_USER_DELTA_SCALE` in `engine/composing/src/lattice/cost.rs`.
3. **`khiin-rs` bigram** — `khiin/src/db/migrations/001/up.sql` SQL schema for `bigrams(lgram, rgram, n)` (schema only; nothing reads or writes it).
4. **`librime-predict`** — minimal next-word predictor (read all of `src/`, ~500 LOC).

### User adaptation / personal dict

1. **`librime` LevelDB user_dict** — canonical key-value (`{code}\t{phrase}` → `c=N d=D t=T`).
2. **`McBopomofo` UserPhrasesLM + ExcludedPhrases** — separate user-add vs system-exclude pipelines.
3. **`ChiaKey/ChiaKey-Source/Frameworks/Manjusri/Headers/LanguageModel.h`** (#26) — bounded learning store: eviction = fewest selections, then least recent (bucketed, O(1)); capacities measured against a 417k-token corpus; context-keyed override becomes global only after 3 contexts; learned-bigram weight stated as a constant with the rejected tuning recorded beside it. See `chiakey-reference.md` §3.
4. **Manual user dictionary across every repo** — priority model, segmentation, exclusion lists, duplicates: § User dictionary (manual words) below.

### Syllabifier (POJ / TL / Bopomofo / TPS)

1. **`docs/phonetics/taigi-phonetics-reference.md`** — our internal source of truth. Always first.
2. **`khiin-rs/ji/src/lomaji.rs` + `tone.rs`** — closest match for what our Rust syllabifier does.
3. **`rime-moetaigi/rime-moetaigi/moetaigi-tsuim.schema.yaml`** — TPS (Bopomofo-style) tone-mark placement. Reference for `keyboard/tps/*`.
4. **`McBopomofo/Source/Engine/Mandarin/`** — Bopomofo input validation. Useful as a structural mirror; phonetic rules don't transfer.
5. 🔑 **`Tekkon/Sources/Tekkon/Tekkon_SyllableComposer.swift`** (#25) — incremental keystroke → syllable state machine. **Read before touching TPS composing**: it solves the same "this key could be the previous syllable's coda or the next syllable's onset" ambiguity as our §32/§33/S23 work (`engine/phonetics/src/tps_adjust.rs` `adjust_initial_key` / `dual_final_form`). `Tekkon_Constants.swift` holds the layout→phonabet tables; `Tekkon_PinyinTrie.swift` is the romanization→phonabet path. Read-only reference — LGPL, do **not** vendor code.

### Predictive / next-word

1. **`librime-predict/src/predictor.cc`** — full plugin, ~7 source files, easiest to read end-to-end.
2. **`lexical-models/`** — Keyman's external predictive-model registry; relevant if we ever want pluggable dictionaries.
3. **`mozc/src/prediction/dictionary_predictor.cc` + `dictionary_prediction_aggregator.cc`** — production-grade suggestion aggregation (dictionary + zero-query). Read when our prediction needs to merge multiple candidate sources with budget caps.
4. **`rakukan/docs/LIVE_CONV_REDESIGN_REVISED.md`** + `crates/rakukan-engine/src/segments.rs` — **live conversion** (auto-show top candidate on pause) + literal protection. Closest non-Taigi reference for our continuous-input candidate flow.

### Native-engine embedding / FFI threading (mobile)

1. **`trime/app/src/main/java/com/osfans/trime/core/` + `daemon/`** — Android: engine on one dedicated thread, `suspend` `RimeApi` + `SharedFlow` events, lifecycle ready-gating, ref-counted sessions. Closest open-source model for our Android↔Rust FFI threading.
2. **`Hamster/`** — iOS: how to build & embed librime as an iOS framework (the iOS-side counterpart; see card #7).
3. **External: fcitx5-android** — the dispatcher/daemon pattern Trime is adapted from; clone on demand if the abstraction itself needs scrutiny.
4. **`rakukan/` out-of-process host** — `crates/rakukan-engine-host/` + `rakukan-engine-rpc/` (Named-Pipe + postcard) + `rakukan-engine-abi/` (DLL loader). Desktop answer to engine isolation: the heavy Rust/LLM/GPU engine runs in a **separate process** behind a thin RPC. Read when engine crashes / GPU memory ever push us toward sandboxing the engine off the keyboard surface (#18).
5. **`PIME/` multi-backend host** — `backends.json` + `PIMETextService/` + `PIMELauncher/`. One TSF shell ↔ N engines (python/node/go) over JSON IPC; runs McBopomofoWeb as a node backend. The "one shell, many engines, stable IPC boundary" concept (#19). Transport (process fork + IPC) does **not** transfer to a sandboxed mobile keyboard — only the shell/engine separation does.
6. **`ChiaKey/ChiaKey-Source/Frameworks/ChiaKeyCore/`** (#26) — in-process desktop facade: one `Runtime` per process holding a recursive mutex, one `Engine` per text field, snapshot state + `acknowledgeCommit()` handshake + `contextPicks` aligned with candidates, C ABI. Shaped for TSF / Fcitx after evaluating both. See `chiakey-reference.md` §2.
7. **`KeyKey/YahooKeyKey-Source-1.1.2528/Loaders/Windows-IMM/`** (#27) — the 2012 Windows answer to the same split, one generation before #18/#19: per-host-process `BaseIME` IMM32 DLL (`BaseIME/IMEClient.cpp`) does nothing but forward keys; a single `BaseIMEServer.exe` owns the OpenVanilla loader, all databases and every UI window (status bar, input buffer, candidate panel — `BIServerRPCInterface.idl`: `BISHandleKey` returns committed / composition / reading / candidate-page / `actionVerb` strings in one round trip; `BISActivate` / `BISDeactivate` hand residue text back to the client). Server restart for DB update is a separate `ServerShooter.exe`. Contrast with our in-process Rust TSF DLL: read when a host-crash-isolation or single-engine-process argument comes up on Windows.
8. **`KeyKey41-Eten-Tribute/docs/system-architecture.md` + `candidate-ui-routing.md` + `ipc-protocol.md`** (#28) — the same split as #27 rebuilt on TSF in 2026: `src/Client/McBopomofoTIP.cpp` (key sink, `StateEditSession`, caret probe) ↔ Named Pipe (`src/Common/Ipc.h` `KeyEventPayload` → `StateUpdatePayload`) ↔ `src/Server/InputController.cpp` + `KeyHandler.cpp`. The client still owns the TSF `CCandidateListUIElement` path and picks it or the server popup per host. Read when a Windows candidate-UI-in-UIElement-hosts or crash-isolation question comes up.
9. **`hazkey/fcitx5-hazkey/src/hazkey_server_connector.cpp` + `hazkey-server/Sources/hazkey-server/processManager.swift`** (#30) — Linux version of the out-of-process argument: Fcitx5 addon connects over `AF_UNIX` and lazily reconnects; server single-instances itself with `flock` + a PID / version lock file and kills a stale older server. `protocol/base.proto` `RequestEnvelope` / `ResponseEnvelope` is a compact command surface (input char, cursor, delete, candidates, config). Contrast with our in-process Fcitx5 addon over `taigi-linux-ffi`.

### Dictionary distribution / desktop release & update

1. **`ChiaKey/Docs/LexiconContract.md` + `Scripts/install-lexicon-release.sh`** (#26) — dictionary as a separately released, verified artifact: manifest + cross-origin `SHA256SUMS`, versioned dir + atomic symlink, two-line `pending-verification` marker settled by the runtime (prune on success / rollback on load failure), bundled fallback, 3-day release-age delay, user-data overlay never touched. See `chiakey-reference.md` §1.
2. **`ChiaKey/ChiaKey-Source/Utilities/Updater/OSX/ChiaKeyUpdateService.m`** (#26) — in-app update trust chain: CDN appcast first / GitHub API fallback (per-IP rate limit), SHA-256 → Developer ID → **team pinned to installed build** → `spctl` notarized assess → `flock` install lock. Compare `docs/architecture/macos-release.md` ("No auto-update"). See `chiakey-reference.md` §6.
3. **`ChiaKey/.github/workflows/release.yml`** (#26) — `workflow_dispatch` `beta / patch / minor / major / stable` + `dry_run`, tag-derived version, secrets gate before tagging, numeric `CFBundleVersion` + separate release-tag plist key for betas. Compare `docs/architecture/desktop-release.md`. See `chiakey-reference.md` §7.
4. **`ChiaKey/ChiaKey-Source/Loaders/OSX-IMK/ChiaKeyUserPhraseCoordination.h`** (#26) — IME ↔ helper-app protocol without XPC: lock file (30-min staleness, PID list, `flock` sidecar) + dirty file + distributed notification + 5 s poll; IME publishes a status plist. See `chiakey-reference.md` §5.
5. **`lexical-models/`** (#15) — Keyman's folder convention for pluggable predictive models; the "registry" half of the same problem.
6. **`KeyKey/YahooKeyKey-Source-1.1.2528/Distributions/Takao/`** (#27) — the original 2012 shipping pipeline behind #26's lexicon: `DatabaseCooker/` (`Makefile.SmartMandarin`, `Schema.sql`, `AssociatedPhraseCooker.rb`, `generate-noise.rb`) cooks `Manjusri/Tools/*.rb` corpus output (`extract-corpus.rb` → `lm-bpmfmarker.rb` → `prepare-sql.rb`) into the SQLite LM; per-platform installer folders (`Installer-OSX-DB` / `-IMK` / `-TSM` / `Installer-Windows`), `OnlineData` + `OnlineDataTemplates` for the hot-keyword feed, `Keyring` for signed module packages. Read for the shape of a corpus → LM → installer build graph; the corpus itself is not in the repo.

### Custom keyboard layout / UI

1. **`azooKey/AzooKeyCore/Sources/KeyboardViews/Custard/`** — declarative grid-fit layout from JSON. See card #1.
2. **`CustardKit/json/howToMake.md`** — the JSON schema spec itself (Japanese-only doc).
3. **`florisboard/lib/snygg/`** — Compose-based theming DSL for IME. Closest to what we'd want for Android theming.
4. **`KeyboardKit-Documentation/`** — vendor SDK we run on; always consult before suspecting a KK bug.
5. **`trime/app/src/main/java/com/osfans/trime/ime/candidates/`** — three Android candidate-render modes (popup / compact / unrolled); `unrolled/CandidatesPagingSource` pages a large candidate list via AndroidX Paging3.
6. **`MacishType/MacishCandidateWindow/` + `Engines/README.md`** — macOS native candidate-window UX: horizontal / vertical / **expandable** layouts, paging-vs-expand, app-accent-color match, `pageSize` / `fontSize` / index-label knobs. The README `candidateWindow` table is a tidy checklist of candidate-UI options (#20).

### Schema / config-driven IME

1. **`librime/`** — gold standard. YAML schemas with `__include`, `__patch`, `__append`, `__merge`. We do **not** want this level of flexibility, but the YAML shape is the reference if we externalise anything.
2. **`rime-moetaigi/rime-moetaigi/moetaigi-tsuim.schema.yaml`** (+ `moetaigi.unspaced.schema.yaml`) — minimal Taigi-shaped RIME schema.
3. **`trime/app/src/main/java/com/osfans/trime/provider/RimeDataProvider.kt` + `app/data/rime/`** — how a RIME schema/dict bundle is *deployed and exposed* on Android (submodule-vendored data + `DocumentsProvider`).
4. **`PIME/backends.json`** — minimal registry mapping `name → command/workingDir/params` for pluggable engine backends. The whole multi-engine dispatch in ~20 lines.
5. **`MacishType/Engines/README.md`** — `manifest.json` engine contract: declare a field → it's fixed; omit it → host auto-exposes a user control. Clean "config sets it OR user controls it" model for settings-vs-defaults seams.

### Taigi-specific UX / data

1. **`rime-moetaigi`** — 中文反查 (Mandarin reverse-lookup), 注音顯示 (show TPS next to candidate). Both features we have considered.
2. **`rime-phah-taibun`** — second RIME Taigi schema (#22): POJ/TL-unified spelling (no mode switch), tone-optional input, Han/Roman mixed output, Mandarin reverse-lookup; ~220K-entry corpus-merge pipeline.
3. **`PhahTaigi_iOS`** — iOS Taigi-keyboard prior art (#21): keyboard-extension structure, Realm dict store, one-tap Hanji-with-romanization commit ("PhahTaigi parity" for §34/S22).

---

## User dictionary (manual words) — cross-repo comparison

> Snapshot 2026-11-30, static code reads of the clones on that date (nothing executed). Covers every repo under `references/` with its own manual user-dictionary engine; wrappers inherit their engine's row (Hamster / trime → librime; azooKey / azooKey-Desktop → AzooKeyKanaKanjiConverter; McBopomofoWeb / KeyKey41-Eten-Tribute → McBopomofo; KeyKey → ChiaKey). Repos with no manual user dictionary: fcitx5-tamsui, PhahTaigi_Android / _iOS, Tailex, rime-moetaigi, khiin-rs (documented in README, not implemented), and every repo with no `user_dict` / `user_phrase` / `custom_phrase` / `UserDictionary` hit. Our behaviour: `docs/engine/custom-dictionary.md`, `docs/architecture/behavioral-invariants.md` §10 / §26, `engine/ranking/src/sort_key.rs` `preference_class`, `engine/composing/src/lattice/cost.rs` `USER_ENTRY_EFFECTIVE_COUNT`.

### Priority models

| Model | Repos |
|---|---|
| **A. Positional first** (list merge, no score) | rakukan (learned → user → system → LLM, `crates/rakukan-engine/src/lib.rs:418-460`), karukan (`karukan-im/core/src/core/engine/conversion.rs:340-393`), rittoku-ime / setsuna-ime (`ime-core/src/user_dict.rs:293-327`), ohmybias (suggestions, `shared/SuggestionEngine.kt:31-42`), PIME cin tables (`cinbase/__init__.py:2834-2845`) |
| **B. Score at or above the top** | McBopomofo: multi-syllable score `0`, single-syllable `topScore + 1e-9` (`Source/Engine/McBopomofoLM.cpp:186-217`); vChewing: default `0`, single-syllable `min(top + 0.000114514, weight)` (`Packages/vChewing_OSNeutral_LibVanguard/Sources/LexiconAssembly/LXFacade.swift:1212-1227`) |
| **C. Fixed high prior, not guaranteed first** | ChiaKey: 99th-percentile system probability (`Frameworks/Manjusri/Headers/MJSRUserPhrasePrior.h:14-68`); openboard: frequency 250 → 160 of 255 (`latin/UserBinaryDictionary.java:47-48,203-213`); khiin: weight 1000 as a late tie-break (`engine/data/UserDictionary.cpp:38`, `engine/input/CandidateFinder.cpp:33-51`) |
| **D. No bonus — same model as system words** | QBopomofo (libchewing Rust port): `ln(freq/1e6)` for every layer (`base/engine/src/conversion/chewing.rs:193-212`); akaza: system unigram cost (`libakaza/src/graph/lattice_graph.rs:144-155`); mozc: POS cost + `500·ln(N+1)` size penalty (`src/dictionary/user_dictionary.cc:275-296`); azooKey: fixed value `-10` (`ConverterAPI/Session/AncoSession.swift:131`) |
| **E. Whole-input match only, no sentence-making** | librime `custom_phrase` (`table_translator` over a read-only stabledb, `src/rime/dict/table_db.cc:18-38`), rime-khi-taigi (`hanlo.schema.yaml:268-274`, `initial_quality: 99`), rime-phah-taibun (`schema/phah_taibun.schema.yaml:151-157`, user weight column) |
| **TaigiKeyboard** | Between B and C: never-picked custom words lead never-picked words; picked words lead both (`preference_class`); the walker prices a custom edge as a word seen 2,000 times |

### Dimensions

| Dimension | Who does it | TaigiKeyboard |
|---|---|---|
| Picked / learned words beat manual words | rakukan (`lib.rs:2056` test), karukan (`push_force`), rittoku / setsuna (learned rerank after `apply`), McBopomofo (UOM override after the walk, `KeyHandler.mm:540-549`); model-D engines by construction | Yes (`preference_class`) |
| Manual word is a lattice / DAG node | McBopomofo, vChewing, ChiaKey, QBopomofo, mozc, akaza, azooKey | Yes (walker edge) |
| Single-syllable damping | McBopomofo / vChewing (`topScore + ε` only for one syllable) | `WALKER_SINGLE_SYLLABLE_USER_DELTA_SCALE = 0` |
| Exclusion / suppression list | McBopomofo `exclude-phrases.txt` (`McBopomofoLM.cpp:153-174`), vChewing `exclude-phrases-*.txt`, mozc `SUPPRESSION_WORD` (`user_dictionary.cc:359-375`), librime `dictionary_exclude` (static dict only), QBopomofo `chewing-deleted.dat` (`base/engine/src/dictionary/layered.rs:149-156`), rittoku / setsuna 抑制単語 + `hidden.jsonl` | None |
| Bulk-import penalty | mozc only (`500·ln(N+1)`) | None — a mistaken import is fixed by one pick |
| User-settable weight | vChewing, librime / rime-phah-taibun (weight column), florisboard (1–255; suggestion path not wired, `ime/dictionary/DictionaryManager.kt:58`), karukan (binary format) | None |
| Duplicate of a system word | Manual copy survives: McBopomofo, vChewing (`#Override`), rakukan, karukan, rittoku, ohmybias, QBopomofo (max freq). System copy survives: khiin. Rejected on add: ChiaKey (`LanguageModel.h:1807-1819`). Merged: librime (`Uniquifier`), mozc (`(value, lid, rid)`). None: azooKey | Custom copy survives |
| Syllable validation on add | QBopomofo (syllables == chars, `editor/mod.rs:674-687`), macos-chewing-imk import (`engine.rs:886-889`) | Structural only (`UNSEARCHABLE`), by decision (2026-10-16) |
| Manual vs learned stores separate | All except QBopomofo (one store, no origin flag) | Yes (`custom_dictionary.db` vs learning records) |
| Cross-romanization lookup, typed tone narrows | None | Yes (§26) |

Unconfirmed code-read anomalies (not reproduced): vChewing's single-kanji factory omission compares `Gram.hashValue` with `String.hashValue` (`lxCoreEX.swift:375-416`); khiin `UserDictionary::SearchExact` is a stub (`engine/data/UserDictionary.cpp:47-52`); QBopomofo `update_phrase` does not clear an exclusion entry (`layered.rs:217-245`).

---

## Per-repo cards

### 1. azooKey (iOS) — `references/azooKey/`

- **What**: Japanese iOS keyboard, SwiftUI-based, ships own kana→kanji engine (`zenz-v3` neural LM in latest versions). MIT.
- **Why we care**: Best open-source iOS keyboard reference. Dual-track layout — CustardKit (Flick, integer `gridFit(x, y)` grid) + UnifiedKey (QWERTY, float positions + width); one `ActionType` enum for every key action (`.input`, `.delete`, `.moveCursor`, `.moveTab`, `.setBoolState`, …); main app = `TabView` (Tips / Theme / Customize / Settings) + enum-`Path` `NavigationStack` routing, `@StateObject` + `@EnvironmentObject` state.
- **Where to look**:
  - `AzooKeyCore/Sources/KeyboardViews/View/UnifiedKey/` — unified key system; `UnifiedKeyModelProtocol.swift` (`pressActions` / `longPressActions` / `variationSpace`), `UnifiedVariation.swift` (flick four-way vs long-press linear variations)
  - `AzooKeyCore/Sources/KeyboardViews/Action.swift` — `ActionType`
  - `AzooKeyCore/Sources/KeyboardViews/Custard/` — built-in Flick layouts
  - `MainApp/ContentView.swift` (tab shell), `MainApp/Setting/` — settings UI
- **Inspiration takeaways for us**:
  - Flick five-way input → Taigi tone variations (`a → á/à/â/ā/a̍`)
  - `UnifiedKeyModelProtocol` → one key interface returning press / long-press / variation behaviour
- **Not adopted**: CustardKit user-defined layouts and a layout editor (Taigi layouts are fixed; high cost).

### 2. azooKey-Desktop (macOS) — `references/azooKey-Desktop/`

- **What**: macOS port using Input Method Kit; shares the engine `Core/` package with iOS azooKey.
- **Why we care**: Reference for IMK integration if Taigi ever ships on macOS. Also shows how to package the same Swift engine as both iOS keyboard extension and macOS IMK plugin.
- **Where to look**:
  - `azooKeyMac/` — IMK entry, `InputController.swift`
  - `Core/Sources/` — shared engine
- **Inspiration takeaways**: shared-core packaging pattern — one engine package, thin per-platform wrappers (the shape of our Rust engine under every shell).

### 3. CustardKit — `references/CustardKit/`

- **What**: Swift package + JSON schema for declaring custom keyboard tabs that azooKey can load. Companion tool, not an IME itself.
- **Why we care**: If we ever ship a "share your keyboard layout" feature, this is the existing data format to mirror.
- **Where to look**:
  - `json/howToMake.md` — schema spec (Japanese)
  - `swift/howToMake.md` — Swift API docs
  - `resource/structure.png` — keyboard structure diagram azooKey assumes
- **Status for us**: not planned (YAGNI), keep as reference only.

### 4 & 5. KeyboardKit / KeyboardKit-Documentation — `references/keyboardkit9.9.0/`, `references/KeyboardKit-Documentation/`

- **What**: The iOS keyboard SDK Taigi runs on. Open core + commercial Pro tiers.
- **Why we care**: When a bug looks like KK behaviour, *always* check the local docs clone before WebSearching. Versions drift; the doc folder is pinned to the version we use.
- **Where to look**:
  - `keyboardkit9.9.0/Sources/KeyboardKit/` — open-source modules
  - `KeyboardKit-Documentation/` — full API docs (markdown)
- **Inspiration takeaways**: framework-level patterns (autocomplete provider protocol, layout provider chain). Not "things to copy" — things to know our wrapper sits on top of.

### 6. FlorisBoard — `references/florisboard/`

- **What**: Open-source Android keyboard framework, Apache 2.0. v0.6 milestone aims to ship word suggestions; current `libnative/dummy` confirms the NLP/suggestion native code is **not yet in the OSS repo**.
- **Why we care**: Best open Android keyboard *framework* to mirror for IME service skeleton, Compose-based IME UI, snygg theming DSL, gradle multi-module setup.
- **Where to look**:
  - `app/src/main/kotlin/dev/patrickgold/florisboard/` — IME service + Compose UI
  - `lib/snygg/` — theming DSL
  - `lib/native/` — JNI bindings layout (we use a similar pattern for Rust engine)
  - `ROADMAP.md` — what they're prioritising
- **Inspiration takeaways**: Compose-based IME UI patterns (we use Compose too); subclassing `InputMethodService`; clipboard manager UX; addons store concept.
- **Caveat**: do NOT look here for **suggestion engine** logic — it isn't shipped. Use librime / khiin-rs / McBopomofo instead.

### 7. Hamster — `references/Hamster/`

- **What**: iOS keyboard that embeds librime as a framework. Originally GPL-3.0, switched to MIT at v2.1.0; subsequent "Cang" rebrand went closed-source.
- **Why we care**: Practical reference for **how to ship librime on iOS**: `librimeFramework.sh`, `LibrimeKit` GitHub Actions build, KeyboardKit integration.
- **Where to look**:
  - `librimeFramework.sh` + `InputSchemaBuild.sh` — build pipeline
  - `HamsterKeyboard/` — KeyboardKit-based extension target
  - `Hamster/` — main app
- **Inspiration takeaways**: prior art for *embedding* librime instead of building our own engine — a "we considered but rejected" cite (we ship our own Rust engine).

### 8. librime — `references/librime/`

- **What**: The canonical RIME engine. C++. Powers Squirrel (macOS), Weasel (Windows), ibus-rime (Linux), fcitx5-rime, Hamster, RIME 鼠鬚管 (iOS), and dozens of derivatives.
- **Why we care**: This is the **architectural reference** every other modular IME is measured against. Modular Pipeline (Processor → Segmentor → Translator → Filter), DAG segmentation, Spelling Algebra, dynamic-weight + time-decay user dict.
- **Where to look**:
  - `src/rime/algo/` — `dynamics.cc`, `syllabifier.cc`, `algebra.cc`
  - `src/rime/dict/` — `user_dictionary.cc`, `prism.cc`, `table.cc`
  - `src/rime/gear/` — processors, translators, filters
  - `src/rime/config/` — `config_compiler.cc`, `config_types.cc`
- **Inspiration takeaways**:
  - **Time-decay weight formula** (`formula_d(d, t, da, ta) = d + da * exp((ta - t)/200)`) informed our user-weight decay (`decayed_user_weight_delta`, `engine/ranking/src/score.rs`).
  - **Penalty values** as design vocabulary: -0.693 (= log 0.5) for fuzzy / abbreviation, -2.996 (= log 0.05) for completion and ambiguous syllables, -4.605 (= log 0.01) for error correction (table with cites in `rime-reference.md` § Penalty Values).
- **Deep-dive**: [`rime-reference.md`](./rime-reference.md)

### 9. librime-predict — `references/librime-predict/`

- **What**: Tiny librime plugin (~7 source files) that adds next-word prediction via a separate `predict.db` table.
- **Why we care**: Smallest readable reference for "add a predictor without rewriting the engine". Demonstrates a clean plugin interface.
- **Where to look**:
  - `src/predict_db.{h,cc}` — schema
  - `src/predict_engine.cc` — prediction logic
  - `src/predict_translator.cc` — RIME translator integration
  - `README.md` — full config + integration example
- **Inspiration takeaways**: Config knobs (`max_candidates`, `max_iterations`) for predictor budget. We may want similar guards if next-word ever becomes user-tunable.

### 10. rime-moetaigi — `references/rime-moetaigi/`

- **What**: A mainstream Taigi schema for RIME (see also #22 `rime-phah-taibun`). Built on the MOE 《臺灣閩南語常用詞辭典》 corpus (~20k entries) by Whyjay Zheng. CC0.
- **Why we care**: Reference data for **TPS tone-mark placement**, **中文反查** (Mandarin reverse-lookup) mode, **注音顯示** (TPS-next-to-candidate) mode, and **shift-modified Bopomofo keys** for Taigi-only phonemes (ㄫ, etc.).
- **Where to look**:
  - `moetaigi-tsuim.schema.yaml` — main schema
  - `moetaigi.dict.yaml` + `moetaigi.extended.dict.yaml` — dict entries
  - `moetaigi.unspaced.schema.yaml` — version that allows continuous input without spaces
  - `doc/images/Keyboard_layout_Tsuim.png` — TPS keyboard layout reference
- **Inspiration takeaways**:
  - Keyboard layout for TPS (already in our `keyboard/tps/*`)
  - Mandarin reverse-lookup mode UX (we have this as a roadmap consideration)
  - Auto user-phrase via librime — *not* our path (we ship custom Rust engine), but good "how the other side does it" reference.

### 11. McBopomofo — `references/McBopomofo/`

- **What**: Open-source macOS Mandarin IME, IMK-based, Bopomofo. Has the **best algorithm documentation** of any IME we've examined (`algorithm.md`).
- **Why we care**:
  - **Gramambular DAG** (`Source/Engine/gramambular2/reading_grid.{h,cpp}`) is the cleanest reference implementation of unigram + topological-sort + relaxation walker. Maps almost 1:1 onto our lattice walker (`engine/composing/src/lattice/walker.rs`).
  - **Heterophone handling** (`Source/Data/curation/compilers/main_compiler.py:158`): first reading = original freq, second reading × 0.5, third × 0.25, others = floor `-6.8`. Directly applicable to TL heterophones.
  - **User-phrase epsilon boost** (`McBopomofoLM.cpp:120`): single-syllable user phrases get `topScore + 1e-9` — solves the "user word always wins over multi-syllable phrase" problem; our walker damps single-syllable user weight the same way (`WALKER_SINGLE_SYLLABLE_USER_DELTA_SCALE`, `cost.rs`).
  - **`fscale = 2.7`** length weighting in `frequency_builder.py` — empirical multiplier for "long words deserve a boost". Reference for any future Taigi DP cost-function tuning.
- **Where to look**:
  - `algorithm.md` — MANDATORY READ before touching `engine/composing/src/lattice/walker.rs`
  - `Source/Engine/gramambular2/reading_grid.cpp:51 (insertReading), :134 (Relax), :166 (TopologicalSort), :216 (walk), :417 (update)`
  - `Source/Engine/McBopomofoLM.cpp:81 (getUnigrams), :120 (epsilon boost), :234 (filterAndTransformUnigrams)`
  - `Source/Engine/ParselessLM.{h,cc}` + `ParselessPhraseDB.{h,cc}` — memory-mapped binary-search dict (alternative to MARISA-trie)
  - `Source/Data/curation/` — Python pipeline for building dict from raw corpora
- **Inspiration takeaways for us**: **the** reference for our lattice work — `walker.rs` cites `reading_grid.cpp` for its single-pass relaxation.

### 12. khiin-rs — `references/khiin-rs/`

- **What**: Rust-based Taigi IME for desktop (Win/Linux). Closest open-source architectural cousin to TaigiKeyboard.
- **Why we care**: Three input modes (Continuous / Classic / Manual), POJ/TL syllable validation, Telex tone input (`s/f/l/j`), unigram + bigram DB, word-level DP segmentation.
- **Where to look**:
  - `ji/src/lomaji.rs` + `tone.rs` — tone conversion, syllable validation
  - `khiin/src/data/segmenter.rs` — DP segmentation cost function
  - `khiin/src/input/converter.rs` — candidate generation
  - `khiin/src/buffer/buffer_mgr.rs` — buffer state machine
- **Inspiration takeaways**:
  - **Cost function** `ln(1/p^FREQ_BIAS) / word_len^LET_BIAS * n_syls^SYL_BIAS` — our lattice walker is a port of it (`engine/composing/src/lattice/cost.rs`, same `LETTER_COUNT_BIAS` = 0.2, no syllable term since `bigram-lm-roadmap.md` D8; `walker.rs` cites `segment_min_cost`).
  - **Commit-and-resegment** in `khiin/src/buffer/buffer_mgr.rs`.
  - Three input modes (Continuous / Classic / Manual, `khiin/src/config/conf.rs`) — not mirrored; we have one continuous path.
- **Deep-dive**: [`khiin-reference.md`](./khiin-reference.md)

### 15. lexical-models (Keyman) — `references/lexical-models/`

- **What**: Keyman Foundation's open-source predictive-model registry. TypeScript build pipeline that compiles wordlists into `.model.kmp` packages keyed by BCP-47 language tags.
- **Why we care**: **Folder convention** for shipping pluggable predictive dictionaries: `release/<author>/<bcp47>[.<uniq>]/`. If Taigi ever externalises dictionary distribution (so users can add custom wordlists per-locale), this is the existing format to consider mirroring.
- **Where to look**:
  - `release/` — actual shipped models (varied: `en.*`, `km.*`, …)
  - `experimental/` — work-in-progress models
  - `tools/` — compiler scripts
  - `docs/externally-hosted-models.md` — how third parties publish their own
- **Inspiration takeaways**: out-of-tree dictionary distribution pattern. YAGNI for us today.

### 16. Trime (Android) — `references/trime/`

- **What**: `osfans/trime` — "Trime / 同文输入法", the **RIME IME for Android**. Kotlin/Java front-end + JNI bridge over `librime` (vendored as a submodule, alongside OpenCC / librime-predict / librime-octagram / librime-lua). ~25k LOC Kotlin/Java + ~1.3k LOC JNI C++. Nightly checkout `277b8ea2` (2026-05-17 clone). License **GPL-3.0-or-later** — the most restrictive among our refs; read for **architecture only**, never copy code.
- **Why we care**: This is the **Android counterpart to Hamster** (which embeds librime on iOS). Hamster + Trime together are the two source-available references for "wrap a native engine in a mobile IME". Trime fills a gap in our corpus: `florisboard` (our Android architecture mirror) has its NLP module **gutted** — Trime is a full, readable Android IME *with a real engine wired in via a clean async daemon*. Directly relevant to how our Android side calls the **Rust** engine over FFI.
- **Where to look**:
  - `app/src/main/java/com/osfans/trime/core/` — JNI surface as Kotlin: `RimeApi` (suspend interface), `RimeDispatcher` (single-threaded executor exposed as a `CoroutineDispatcher`), `RimeLifecycle` (ready-gating), `RimeMessage`/`messageFlow: SharedFlow` (engine→UI events). `RimeDispatcher`/`RimeDaemon` are explicitly *adapted from fcitx5-android* (see External pointers → fcitx5).
  - `app/src/main/java/com/osfans/trime/daemon/` — `RimeDaemon` (singleton engine, ref-counted `RimeSession`s, `Rime.finalize()` when no clients) + `RimeSession` (`run` / `runOnReady` / `runIfReady` ready-state contract).
  - `app/src/main/java/com/osfans/trime/ime/candidates/` — three render modes: `popup/`, `compact/`, `unrolled/` (the last paged via AndroidX **Paging3** `CandidatesPagingSource` over `getCandidates(offset, limit)`).
  - `app/src/main/jni/librime_jni/` — the FFI marshalling layer (`rime_jni.cc`, `session.h`, `frontend.cc`, `levers.cc`; ~1.3k LOC).
  - `app/src/main/java/com/osfans/trime/provider/RimeDataProvider.kt` — `DocumentsProvider` exposing the on-device RIME user dir; schema data vendored via git submodules under `app/data/rime/`.
- **Inspiration takeaways for us**:
  - **Async engine-daemon pattern**: marshal every FFI call onto one dedicated engine thread; expose a `suspend` API + a `SharedFlow` of engine events; gate calls behind a lifecycle "ready" state; ref-count sessions so the engine finalizes when no IME/host is attached. This is the model for our Android↔Rust FFI threading.
  - **Paged candidate UI**: `CandidatesPagingSource` shows how to lazily page a large candidate list out of the engine instead of materialising it all — useful if our Android candidate bar ever needs an "unrolled" full-list view.
  - **Engine data deployment on Android**: submodule-vendored schema/dict + a `DocumentsProvider` for user access — reference if we ever let users inspect/edit on-device dictionary files.
- **Caveat**: librime engine internals (segmentation / Spelling Algebra / user-dict math) are **already covered** by `librime` (#8) + `rime-reference.md`; do not re-derive them from Trime. Trime's value is the **Android integration layer**, not the engine.

### 17. mozc (Google Japanese Input) — `references/mozc/`

- **What**: Google's OSS Japanese IME, C++ / Bazel. Multi-platform (Android lib, macOS, Windows, Linux, ChromeOS). Origin of Google Japanese Input. BSD-3-Clause. Clone `afbf1d089` (2026-05-27).
- **Why we care**: The **canonical n-gram + lattice + Viterbi** Japanese converter. Most modern Japanese IMEs (azooKey included) trace their converter design to Mozc. Read it when comparing **full Viterbi** (Mozc) vs the **topological-sort relaxation** McBopomofo uses (#11) vs our walker — i.e. when deciding whether a Taigi lattice slice needs a real connection-cost matrix or the cheaper relaxation is sufficient.
- **Where to look**:
  - `src/converter/lattice.{h,cc}` — the lattice node structure
  - `src/converter/immutable_converter.{h,cc}` — Viterbi over the lattice with connection costs
  - `src/converter/nbest_generator.{h,cc}` — N-best extraction (A* over the back-pointers)
  - `src/converter/segments.{h,cc}` — segment / candidate container
  - `src/prediction/dictionary_predictor.cc` + `dictionary_prediction_aggregator.cc` — prediction / suggestion
  - `src/dictionary/user_dictionary.cc` + `user_dictionary_storage.cc` — user dict + import + suppression dictionary
  - `src/rewriter/` — post-conversion candidate rerankers (date/number/symbol/usage)
  - `src/composer/` — kana composition (romaji→kana table-driven)
- **Inspiration takeaways for us**:
  - **Connection-cost matrix + Viterbi** is the "do it properly" end of the lattice spectrum; our walker + McBopomofo's relaxation sit at the cheaper end. Cite Mozc when justifying why we *don't* need a full bigram connection matrix on mobile.
  - **Suppression dictionary** (`user_dictionary` storage) — a clean "never surface this entry" layer separate from frequency. Reference if we ever add a user-level blocklist.
  - **Rewriter pipeline** — post-Viterbi candidate transforms (number formatting, date) as composable passes; structurally similar to where our display-dedupe / orthography passes could live.
- **Caveat**: Japanese-specific (kana, bunsetsu segmentation). Transfer the **algorithm shape**, not the linguistic rules — same rule as McBopomofo.

### 18. rakukan — `references/rakukan/`

- **What**: `rakukan` v0.9.3 — experimental **Rust** Windows Japanese IME. Core conversion = small local **LLM** (llama.cpp `jinen` model) + **mozc / SKK dictionaries** merged. TSF integration; GPU (CUDA / Vulkan) backends. MIT. Clone `ea8e151` (2026-05-29). Builds on `karukan`'s LLM converter + `azooKey-Windows` TSF layer.
- **Why we care**: Architecturally the **closest non-Taigi cousin to our own engine** on two axes:
  1. **Rust engine behind a thin platform shell** — exactly our Rust-engine + iOS/Android-wrapper split, here as `rakukan-tsf` (DLL shell) ↔ `rakukan-engine` (conversion DLL).
  2. **Out-of-process engine isolation** — the engine runs in a separate **`rakukan-engine-host.exe`** process, reached over **Named-Pipe + `postcard` RPC** (`rakukan-engine-rpc`), with an ABI loader (`rakukan-engine-abi`) swapping CPU/Vulkan/CUDA engine DLLs. The IME shell stays light + stable while heavy LLM/GPU work is sandboxed. Reference for "isolate the heavy engine from the keyboard surface".
  3. **Live conversion** (ライブ変換) — auto-show top candidate after a short pause; range-select (`Shift+←/→` → `Space` → `Enter`); punctuation-block splitting; **literal protection** (LLM must not mutate digits/alphanumerics: `2024ねん → 2024年`). Directly comparable to our continuous-input candidate flow.
- **Where to look**:
  - `docs/DESIGN.md` — full crate-by-crate design (Japanese); crate map at §2
  - `crates/rakukan-engine/src/` — `backend.rs`, `segments.rs`, `conv_cache.rs`, `ffi.rs`, `kana.rs`, `romaji/`, `kanji/`, `dict/`
  - `crates/rakukan-engine-host/` + `rakukan-engine-rpc/` + `rakukan-engine-abi/` — the out-of-process host + RPC + DLL-loader split
  - `crates/rakukan-tsf/` — the TSF (Windows IME) shell
  - `crates/rakukan-dict/` + `rakukan-dict-builder/` — mozc/SKK/user dict library + build tool
  - `docs/LIVE_CONV_REDESIGN_REVISED.md`, `docs/CONVERTER_REDESIGN.md` — live-conversion + converter design notes
- **Inspiration takeaways for us**:
  - **Out-of-process engine** is the desktop answer to the same isolation problem our mobile FFI solves in-process; cite as prior art if engine crashes/GPU memory ever push us toward a sandboxed engine process.
  - **Literal protection** (don't let the converter rewrite digits/alpha) is a concrete invariant worth mirroring for our continuous path.
  - **LLM-based conversion** is explicitly *not* our path (on-device dict + lattice), but rakukan is the cleanest "we considered LLM conversion" cite.
- **Caveat**: Windows/TSF + GPU/LLM specifics don't transfer to a mobile keyboard extension; read the **crate boundaries + RPC/host split + live-conv invariants**, not the Win32/CUDA glue.

### 19. PIME — `references/PIME/`

- **What**: `EasyIME/PIME` — a Windows **IME framework** that lets you implement input methods over Text Services Framework (TSF) without writing TSF C++. A C++ TSF shell (`PIMETextService` + `libIME2`) talks to a **backend server** (python / node / go) over a JSON protocol. Ships libchewing + McBopomofoWeb (node) backends. License mixed (core `libIME` LGPL-2.1). Clone `571759f` (2026-05-16).
- **Why we care**: The **multi-backend out-of-process host** pattern: one IME shell registered with the OS, N pluggable engines behind a stable JSON IPC (`backends.json` maps `name → command/workingDir/params`). It is the Windows analogue of "host a foreign engine behind one keyboard surface" — e.g. it runs **McBopomofoWeb** (a JS port of McBopomofo) as a node backend. Reference when reasoning about engine-as-separate-process + a thin protocol boundary (compare: Trime's in-process JNI daemon #16, rakukan's Named-Pipe host #18).
- **Where to look**:
  - `backends.json` — the backend registry (the whole pattern in ~20 lines)
  - `PIMETextService/` — the C++ TSF shell that dispatches to backends
  - `libIME2/` — the reusable TSF wrapper (LGPL-2.1)
  - `python/server.py` + `node/server.js` — backend server skeletons
  - `McBopomofoWeb/` — a real engine (JS McBopomofo) wired in as a backend
  - `PIMELauncher/` — process manager that spawns/monitors backend servers
- **Inspiration takeaways for us**:
  - **Stable IPC boundary between OS-facing shell and engine** — same idea as our FFI boundary, expressed as JSON-over-IPC instead of a C ABI. Useful framing when arguing where the engine/platform line should sit.
  - **One shell, many engines** — if Taigi ever hosts multiple input engines behind one keyboard, this is the registry shape.
- **Caveat**: Windows-only, IPC-not-FFI. Mobile keyboard extensions can't fork backend processes (sandbox), so the *transport* doesn't transfer — only the **shell/engine separation** concept does.

### 20. MacishType — `references/MacishType/`

- **What**: `MacishType` — a macOS Input Method Kit (IMK) IME that replicates the system candidate-window look and is **extensible via external JavaScript engines**. Swift host + JS engine sandbox. MIT. Clone `8a6cb3a` (2026-05-27).
- **Why we care**: Two clean, directly-relevant references:
  1. **Native candidate-window layouts** — horizontal / vertical / **expandable** panels, paging vs expand-to-reveal, app-accent-color matching, configurable `pageSize` / `fontSize` / index labels. The `Engines/README.md` `candidateWindow` table is a tidy spec of candidate-UI knobs.
  2. **Config-driven engine plugin** — a `manifest.json` declares the entry module, candidate-window overrides, and a **Settings UI auto-generated from the manifest** (declare a field → it's fixed; omit it → the host exposes a user control). Hot-reloaded via FSEvents + security-scoped bookmark.
- **Where to look**:
  - `MacishType/CandidateWindow.swift` + `MacishCandidateWindow/` — the candidate window rendering
  - `MacishType/InputController.swift` + `InputEngine.swift` — IMK entry + engine interface
  - `MacishType/JavaScriptEngine/` — the JS host/sandbox
  - `Engines/README.md` — the engine contract (`manifest.json` schema + candidate-window field table + Settings-UI generation rules)
  - `Engines/ExampleEngine/` — a minimal working JS engine
- **Inspiration takeaways for us**:
  - **Candidate-window knob vocabulary** (layout direction, page size, expandable rows, index labels) — a checklist when we revisit our candidate bar / overlay options.
  - **Manifest-declares-or-exposes** pattern — a clean rule for "config sets it OR user controls it"; reusable framing for our settings-vs-defaults seams.
- **Caveat**: macOS IMK + a JS plugin runtime; we ship neither. Mine the **candidate-window UX spec** and the **config/settings model**, not the IMK or JS-host code.

### 21. PhahTaigi_iOS — `references/PhahTaigi_iOS/`

- **What**: iOS Taigi keyboard by the PhahTaigi team. Swift, KeyboardKit-era keyboard extension; Realm-backed dictionary, RxSwift, Firebase. GPL-3.0. Stale checkout (`bd91e46`, 2022-03-03).
- **Why we care**: The closest **iOS Taigi-IME prior art** — the only open iOS keyboard built specifically for Taiwanese before ours. Its "type romanization, commit Hanji or roman in one tap" flow is what our §34/S22 literal-roman candidate is checked against ("PhahTaigi parity").
- **Where to look**:
  - `PhahTaigi/PhahTaigiKeyboard/` — keyboard-extension target (`Extension/`, `KeyboardUI/`, `ViewController/`)
  - `PhahTaigi/PhahTaigiKeyboard/DictDatabase/` — Realm dict store + prefix lookup
- **Inspiration takeaways**: keyboard-extension layout for a Taigi-specific keyboard; Han-lo mixed candidate presentation; Realm as a bundled read-only dict store (we use a Rust-engine `.bin` instead).
- **Caveat**: pre-dates our architecture by years; UX reference, not code-to-copy. No lattice / no on-device learning.

### 22. rime-phah-taibun — `references/rime-phah-taibun/`

- **What**: 拍台文 Phah Tai-bun — an open RIME input method for Taiwanese Hokkien by soanseng. YAML schema + 16 Lua modules + Python build pipeline; ~220K dict entries merged from 7 public corpora. MIT. Active (`d569c0e`, 2026-06-10). Ships for Weasel / Squirrel / fcitx5-rime / ibus-rime.
- **Why we care**: The **second mainstream RIME Taigi schema** (sibling of #10 `rime-moetaigi`), and the more actively-developed / larger-corpus one. POJ and TL are unified so users don't choose a romanization; tone-optional typing; Han/Roman mixed output; Mandarin reverse lookup.
- **Where to look**:
  - `schema/` — RIME schema YAML (segmentation, spelling algebra, candidate ordering)
  - `lua/` — 16 Lua filter/translator modules (tone handling, Han-lo mixing, reverse lookup)
  - `scripts/` + `main.py` + `pyproject.toml` — corpus-merge build pipeline (7 sources → dict)
  - `roadmap.md` / `PLAN.md` — design intent + priorities
- **Inspiration takeaways**: POJ/TL-unified spelling (no mode switch) + tone-optional input — directly comparable to our TL/POJ handling; public-corpus merge pipeline as a reference for dictionary sourcing; Mandarin reverse-lookup design.
- **Caveat**: RIME/librime engine semantics, not our Rust engine — mine the **schema/UX decisions + corpus pipeline**, not the engine code (that lives in #8 `librime`).

### 23. vChewing (macOS) — `references/vChewing-macOS/`

- **What**: 唯音 vChewing — actively-maintained macOS IMK Mandarin IME by Shiki Suen. Swift 6, split into ~25 SPM packages under `Packages/`. MIT-NTL (MIT + one extra requirement, see `COPYING`). `a4cccea6` (2026-08-16).
- **Why we care**: Ships a **Chinese-language `algorithm.md`** documenting the whole pipeline — phonabet composition, input FSM, DAG dynamic-programming assembler, language-model convergence. That is the same document class as McBopomofo's `algorithm.md` (#11), written by a different author about a different implementation of the same problem. Good second opinion when justifying a lattice/ranking decision.
- **Where to look**:
  - `algorithm.md` — start here; it has its own table of contents
  - `Packages/vChewing_Homa/` — DAG assembler (the sentence walker)
  - `Packages/vChewing_Tekkon/` — vendored phonabet composer (upstream = #25)
  - `Packages/vChewing_LangModelAssembly/` — LM convergence / multiple dictionary sources
  - `Packages/vChewing_CandidateWindow/` — IMK candidate window (compare #20 MacishType)
- **Caveat**: macOS IMK, Mandarin. Phonetic rules do **not** transfer to Taigi (AGENTS.md Core Principle #3). Mine the **architecture + algorithm doc**, not the tables.

### 24. LibVanguard — `references/vChewing-LibVanguard/`

- **What**: vChewing's engine being extracted into a **cross-platform, UI-free Swift package** (iOS 18 / macOS 15 / Catalyst / visionOS). Modules: `Homa` (sentence assembler), `Tekkon` (phonabet composer), `TrieKit`, `LexiconKit`, `CandidateKit`, `SharedCore`, `BrailleSputnik`. Early stage, `68b63f2` (2026-05-23, "Phase 144").
- **Why we care**: The README states the motivation explicitly — the original IME was "overcoupled with macOS-specific frameworks and APIs", so the engine is being lifted out into a portable core. That is **the same architectural move our Rust engine represents**, done in Swift. Useful as a comparison point for engine/platform seam decisions (what belongs in the engine vs. the platform shell).
- **Where to look**:
  - `Sources/_Modules/Homa/` — sentence assembler (our `engine/composing` walker)
  - `Sources/_Modules/Tekkon/` — vendored copy of #25; prefer reading the upstream
  - `Sources/_Modules/LexiconKit/` + `TrieKit/` — dictionary + trie (we use FST instead)
  - `Sources/_Modules/CandidateKit/` — candidate management
  - `EVOLUTION_MEMO.md` / `DevPlans/` — design intent (Traditional Chinese)
- ⚠ **License — read-only**: **LGPL-3.0-or-later**, and the README states the author may license it commercially and is not accepting outside contributions. **Do not vendor or copy code.** Read the algorithms only.

### 25. Tekkon — `references/Tekkon/`

- **What**: Standalone Swift package — a **phonabet (注音) syllable composer**: feed it keystrokes one at a time, it maintains a partially-composed syllable and tells you when it is complete. 5 source files, ~2,700 LOC. Upstream of the copies vendored in #23 and #24. `13c4e7a` (2026-08-09).
- 🔑 **Why we care**: The **closest structural analogue anywhere in `references/` to our TPS composing layer**. Bopomofo and TPS share the shape of the hard problem: a single keystroke can be either the current syllable's coda or the next syllable's onset, and the composer must decide incrementally without lookahead. That is exactly §32 (stop coda, PR #392), §33 (nasal coda, PR #394) and S23 (one-key-many-glyphs ambiguity, PR #553). Read this before opening another TPS composing round.
- **Where to look**:
  - `Sources/Tekkon/Tekkon_SyllableComposer.swift` — the incremental state machine (the main event)
  - `Sources/Tekkon/Tekkon_Phonabets.swift` — phonabet model + validity
  - `Sources/Tekkon/Tekkon_Constants.swift` — keyboard-layout → phonabet tables (multiple layouts)
  - `Sources/Tekkon/Tekkon_PinyinTrie.swift` — romanization → phonabet path
  - `Tests/` — the composer's own edge cases, worth reading as a spec
- ⚠ **License — read-only**: LGPL-3.0-or-later. `CUSTOM_LGPLv3_EXCEPTION.md` grants a Section-7 additional permission covering **Apple code-signing only** (no paid Developer ID needed to sign the resulting dylib) — it does **not** relax the LGPL's other terms, and in particular does not bless static linking into our app. **Algorithm reference only; do not copy code.** Phonetic tables are Mandarin and do not transfer (Core Principle #3).

### 26. ChiaKey (千秋輸入法) — `references/ChiaKey/`

- **What**: macOS-only Bopomofo IME reviving Yahoo! KeyKey / OpenVanilla; Obj-C++ InputMethodKit host over a C++ engine (`OVIMMandarin` + `Manjusri` SQLite bigram LM), ~60k LOC, plus Preferences app, Phrase Editor, Updater, `.cin` generic tables (Cangjie / Simplex / user tables). Dictionary lives in a separate repo (`chiakich/ChiaKey-Lexicon`) and is distributed as a verified GitHub Release asset. `89aebc8c` (2026-09-18), actively maintained.
- **Why we care**: not the engine (Mandarin, Bopomofo, Yahoo-era walker — McBopomofo / vChewing / khiin-rs cover that better). The **operational layer around the engine** is the most complete open example we have of desktop-IME concerns we own on macOS / Windows: versioned lexicon release contract with runtime-settled prune / rollback, host-neutral `Runtime` / `Engine` facade with commit acknowledgement, bounded learning store with a stated eviction policy, XPC-free IME ↔ helper coordination, updater team-pin + notarization checks, `beta / stable` release workflow, gold-set eval harness that separates label noise from ranking error.
- **Where to look**:
  - `Docs/LexiconContract.md` + `Scripts/install-lexicon-release.sh` — lexicon contract + installer (rollback / prune / cross-origin checksum)
  - `ChiaKey-Source/Frameworks/ChiaKeyCore/Headers/ChiaKeyCore/ChiaKeyCore.h` — `Runtime` / `Engine` / `EngineState` facade
  - `ChiaKey-Source/Frameworks/Manjusri/Headers/LanguageModel.h` — `LearningStore`, capacities, `LearnedBigramScore`
  - `ChiaKey-Source/Loaders/OSX-IMK/ChiaKeyUserPhraseCoordination.h` + `ChiaKeyServiceCoordination.h` — lock / dirty / notification protocol
  - `ChiaKey-Source/Utilities/Updater/OSX/ChiaKeyUpdateService.m` — updater trust chain
  - `.github/workflows/release.yml`, `Docs/ReleasePackaging.md` — release flow
  - `Frameworks/Manjusri/Tools/WalkerGoldSet.cpp` — `--dominance` strict / loose gold sets, `replay` selections-per-pass
- **Inspiration takeaways**: (1) dictionary-as-release-artifact checklist if a desktop dictionary channel is ever opened; (2) `acknowledgeCommit()` + `contextPicks` API ideas; (3) context-keyed → generalized override + "pick equals lexicon default clears the override"; (4) lock + dirty + notify + poll for any future desktop custom-dictionary editor; (5) provenance-xattr clean payload + `Legal/` notices folder in the `.pkg`; (6) two desktop input gestures we lack — in-buffer word capture (`Shift+←` mark / `Ctrl+1…9`, `OVIMSmartMandarin.cpp` ~213/~370) and `Tab` forced phrase break with toggle-off (`Graph::toggleForcedBreakAt`). Full table with our counterparts in the deep-dive §9.
- **Deliberately not adopted**: Obj-C++ IMK host + OpenVanilla module loader, SQLite-resident LM at keystroke time, Bopomofo reading buffer, separate dictionary repo / OTA lexicon, in-app auto-update (each USER-gated or superseded by our Rust engine; reasons in the deep-dive).
- **License**: BSD-style (Yahoo! Inc. 2012 + Chiaki.C 2026) with a no-endorsement clause on the Yahoo! name and contributor names. Read and cite freely; vendoring would need the notice carried.
- **Deep-dive**: [`chiakey-reference.md`](./chiakey-reference.md)

### 27. Yahoo! KeyKey 1.1.2528 source drop — `references/KeyKey/`

- **What**: the 2012 open-sourcing of Yahoo! 奇摩輸入法 (KeyKey), the OpenVanilla-based Bopomofo IME that #26 ChiaKey revives. Two top-level trees: `YahooKeyKey-Source-1.1.2528/` (~120k LOC across C++ frameworks, Obj-C++ macOS loaders, C++-CLI Windows loader, 24 OpenVanilla module packages, Ruby/Perl utilities) and `DataSource-1.1.2528/` (README pointers only — the SinicaCorpus / BPMFMappings / YahooSearchTerms data is **not** included). Frozen: `81e05f0` (2012-12-04), no upstream activity; org fork `taigikeyboard/KeyKey`.
- **Why we care**: two things #26 no longer carries. (1) **The Windows loader** — `Loaders/Windows-IMM/` is a thin IMM32 `BaseIME` DLL per host process talking MS-RPC to one `BaseIMEServer.exe` that owns the engine, every database and every UI window; the IDL is the cleanest statement we have of "what a keystroke round trip must return" for an out-of-process desktop IME. (2) **The distribution pipeline** — `Distributions/Takao/` + `Frameworks/Manjusri/Tools/` show the full corpus → LM → SQLite → per-platform installer graph that #26 inherits but has since trimmed. Everything else (Manjusri walker, `Formosa` Bopomofo, `PlainVanilla` loader, learning) is the ancestor of #26 and better read there.
- **Where to look**:
  - `Loaders/Windows-IMM/BaseIMERPC/BIServerRPCInterface.idl` — `BISHandleKey` (one call → committed / composition / reading / candidate page / `actionVerb`), `BISActivate` / `BISDeactivate` residue hand-back, DB-update restart verbs, phrase-DB CRUD as string-dispatched function names
  - `Loaders/Windows-IMM/BaseIME/` — `IMEClient.cpp` (RPC client + reconnect), `BaseIME.cpp` (the IMM32 export surface, listed at the top of `BaseIME.h`), `IMEInputBuffer` / `IMECandidatePanel` / `IMEStatusBar` (client-side fallback UI)
  - `Loaders/Windows-IMM/BaseIMEServer/` — `IMEServer` singleton, `RPCService.cpp`, `YKSignedModuleLoadingSystem.h` (signed module packages), `RemoteDataFetcher.h` (online hot-keyword / canned-message feeds)
  - `Loaders/Windows-IMM/ServerShooter/ServerShooter.cpp` — kill server, swap `Supplement.db`, relaunch from `HKLM` `ServerLocation`
  - `Studies/Win32RPCStudy/` — the minimal RPC client/server spike the loader grew from
  - `Distributions/Takao/README.markdown` + `DatabaseCooker/` + `Frameworks/Manjusri/Tools/*.rb` — build graph
  - `ModulePackages/` — `OVAFHomophoneLookup`, `OVAFReverseLookup`, `OVOFHanConvert` (Simplified/Traditional), `YKAFOneKey`, `YKAFPhraseAware`, `OVAFBopomofoCorrection` — the "around-filter" / "output-filter" plugin taxonomy
  - `Loaders/OSX-IMK/CV*.mm` — 2012 Cocoa candidate / symbol / smiley / notify windows (superseded by #26 and our `macos/`)
- **Inspiration takeaways**: (1) `BISHandleKey`'s one-round-trip result shape (commit + composition + reading + candidate page + cursor + verb) as a checklist for our TSF `Runtime` response; (2) `actionVerb` / `actionParameter` as an escape hatch for "engine asks host to do X" (open preferences, send fake key) instead of growing the RPC surface; (3) around-filter / output-filter plugin split (`OVAF*` / `OVOF*`) as a naming model for post-processing stages (Simplified/Traditional, full-width, anti-Zhuyinwen); (4) Takao `DatabaseCooker` as the reference shape for a corpus → LM → installer Makefile graph.
- **Deliberately not adopted**: IMM32 (dead API; we are TSF), MS-RPC out-of-process server (our engine is in-process Rust, see #18/#19 for the modern variants of this argument), C++-CLI preference UI, OpenVanilla module loader, `sqlite-cerod-see` encrypted read-only DB (commercial), online hot-keyword feed, Bopomofo reading buffer. Mandarin phonetic tables do not transfer (Core Principle #3).
- **License**: New BSD (Yahoo! Inc. 2012) at the root; OpenVanilla-derived files carry the MIT header; `CTGradient` CC-BY-2.5; `sqlite-cerod-see` is commercial and must not be copied. Read and cite freely; vendoring would need the notices carried.
- **Deep-dive**: none — #26 [`chiakey-reference.md`](./chiakey-reference.md) covers the shared engine; open a `keykey-reference.md` only if a Windows slice needs >500 LOC of the RPC loader read through.

### 28. KeyKey 41 — Eten Tribute Edition — `references/KeyKey41-Eten-Tribute/`

- **What**: `whyren0324/KeyKey41-Eten-Tribute`, a Windows 11 Bopomofo IME that recreates the Yahoo! KeyKey workflow (#27) on TSF, built on the McBopomofo engine (#11, sources still named `McBopomofo*` / "Win-McBopomofo"). C++ / CMake, ~44k LOC under `src/` (`Client` TIP DLL, `Server` exe, `Common` IPC, `ConfigApp`), vendored OpenCC, WiX MSI (`installer/installer.wxs`, `build_msi.ps1`). `0.9.4-beta.1`, `82a721e` (2026-08-28), 6 commits, unsigned MSI.
- **Why we care**: the only **current TSF** IME in our set besides PIME (#19), and the one with the best-written architecture docs (`docs/*.md`). It is the 2026 answer to #27's IMM32 split: thin TIP DLL per host process, one server exe owning engine, settings, user-phrase hot reload and the candidate / tooltip HWNDs. Its candidate-UI routing (TSF UIElement for hosts that draw their own list vs server popup) and x64 + x86/WOW64 dual-TIP packaging are both Windows problems we own.
- **Where to look**:
  - `docs/system-architecture.md`, `docs/server-client-state-mapping.md`, `docs/input-state-transitions.md` — component split + state machine
  - `docs/candidate-ui-routing.md` + `src/Client/TsfUiElement.cpp` + `src/Server/CandidateWindow.cpp` — UIElement vs popup decision, caret anchor from the client
  - `docs/ipc-protocol.md` + `src/Common/Ipc.h` / `NamedPipe.cpp` — `KeyEventPayload` / `SelectCandidatePayload` / `StateUpdatePayload`
  - `src/Client/McBopomofoTIP.cpp`, `StateEditSession.cpp`, `DisplayAttributeInfo.cpp`, `LangBarButton.cpp` — TSF surface
  - `src/Server/InputController.cpp` + `KeyHandler.cpp` — candidate paging / selection vs input logic layers
  - `docs/windows-compatibility-release-checklist.md`, `docs/installer.md`, `installer/installer.wxs` — per-app compatibility checklist, MSI with both TIP architectures
- **Inspiration takeaways**: (1) `windows-compatibility-release-checklist.md` as a template for our Windows host dogfood matrix; (2) UIElement-vs-popup routing when a host (full-screen games, UWP) wants to draw candidates itself; (3) client-side caret / range geometry probe sent with each key; (4) one MSI registering x64 and x86 TIPs.
- **Deliberately not adopted**: out-of-process server + Named Pipe (our engine is in-process Rust; same argument as #18/#19/#27), INI settings file + ConfigApp reload notify, Bopomofo tables (Core Principle #3).
- **License**: MIT ("The McBopomofo Authors"); vendored OpenCC is Apache-2.0. The README disclaims any Yahoo! affiliation.
- **Deep-dive**: none.

### 29. Fcitx5 — `references/fcitx5/`

- **What**: the Linux input-method framework our primary Linux shell plugs into (`linux/fcitx5/`, `docs/architecture/linux-roadmap.md` PR4). Shallow clone detached at tag **5.1.7** (`8274ece`, 2024-01-16) — the version Ubuntu 24.04 ships, so its headers match what CI and the dogfood VMs build against. Frontends for XIM, Wayland `text-input`, DBus and the IBus protocol (`src/frontend/`).
- **Why we care**: the API contract, not an engine. `make -C linux check-cpp` syntax-checks our addon against `src/lib` on the Mac host (`linux/Makefile` `check-cpp`). The 5.1.7 pin is why the addon uses `add_library(MODULE)` + `FCITX_ADDON_FACTORY` rather than `add_fcitx5_addon` / `FCITX_ADDON_FACTORY_V2` (5.1.12+).
- **Where to look**:
  - `src/lib/fcitx/inputmethodengine.h` — `InputMethodEngine` → `V2` (sub-mode icon/label) → `V3` (invoke action) → `V4`
  - `src/lib/fcitx/candidatelist.h` — `CommonCandidateList`, paging, cursor, layout hint
  - `src/lib/fcitx/inputpanel.h` + `inputcontext.h` + `surroundingtext.h` — preedit, client preedit, commit, delete-surrounding
  - `src/lib/fcitx/addonfactory.h` — addon entry point
  - `src/im/keyboard/` — the built-in keyboard engine, smallest complete engine example
- **Deliberately not adopted**: bumping the pin past 5.1.7 (would break the Ubuntu 24.04 package build), Fcitx5 config UI for engine settings (we ship our own GTK 4 settings window).
- **License**: LGPL-2.1-or-later. Headers are linked against, never vendored.
- **Deep-dive**: none — `docs/architecture/linux-roadmap.md` records the integration facts.

### 30. hazkey — `references/hazkey/`

- **What**: `7ka-Hiira/hazkey` (fcitx5-hazkey), a Japanese Fcitx5 IME that runs azooKey's `KanaKanjiConverterModule` (#1) on Linux. Four parts: `fcitx5-hazkey/` (C++ addon, `InputMethodEngineV2`), `hazkey-server/` (Swift 6.1 executable, optional Zenzai neural LM over llama.cpp), `protocol/` (proto3 LITE), `hazkey-settings/` (Qt). ~3.7k LOC addon + server. `23c78b1` (2026-02-28), active; AUR + `.deb` releases.
- **Why we care**: the only open Fcitx5 IME in our set, and an out-of-process design with a portable engine written for another OS — the same position as our Rust engine behind `taigi-linux-ffi`. The addon is thin (preedit / candidate / state), the server owns conversion and learning, the settings app talks to the server rather than to a config file.
- **Where to look**:
  - `protocol/base.proto` + `commands.proto` + `config.proto` — `RequestEnvelope` / `ResponseEnvelope` command surface
  - `fcitx5-hazkey/src/hazkey_engine.cpp`, `hazkey_state.cpp`, `hazkey_preedit.cpp`, `hazkey_candidate.cpp` — Fcitx5 engine side
  - `fcitx5-hazkey/src/hazkey_server_connector.cpp` — `AF_UNIX` socket, lazy reconnect
  - `hazkey-server/Sources/hazkey-server/processManager.swift` — `flock` + PID / version lock file, kill stale older server
  - `hazkey-server/Sources/hazkey-server/state.swift` + `composingTextWrapper.swift` — composing / conversion state on the server side
  - `.github/workflows/build.yml` — CMake + SwiftPM build on Linux CI
- **Inspiration takeaways**: (1) addon file split (engine / state / preedit / candidate) as a sanity check on `linux/fcitx5/`; (2) versioned lock file so an upgraded package replaces a still-running old engine; (3) settings app ↔ running engine live reload path.
- **Deliberately not adopted**: out-of-process server (our addon links the engine in-process, `linux-roadmap.md` PR4), Qt settings (we use GTK 4 / libadwaita), neural LM.
- **License**: MIT (Nanaka Hiira 2024).
- **Deep-dive**: none.

### Cloned but out-of-engine-scope (not IME engines)

Four repos under `references/` are **not IME engines** and are intentionally absent from the matrix/cards above. Listed here so a future session does not re-explore them looking for engine patterns:

- **`ISEmojiView/`** (`fec2d03`, 2025-11-27, MIT) — an iOS **emoji-keyboard UI component** (categories, skin-tone variants, recently-used, system-style bottom bar). Not an IME. Relevance: **UI-only** reference for our emoji palette (`EmojiPaletteView`), if we revisit emoji-picker layout. `Sources/ISEmojiView/`.
- **`KeSi/`** (`826e787`, 2025-12-16, MIT) — `i3thuan5/KeSi`, a **Tâi-bûn NLP toolkit** (Python) by 意傳科技: word segmentation, neutral-tone marking, Unicode NFC + MOE custom-character-code normalisation, Hanji-with-romanization ↔ full romanization. Not an IME. Relevance: **phonetics / dictionary** tooling, not the engine comparison — read `docs/phonetics/taigi-phonetics-reference.md` + `taigi-converter/` first per AGENTS.md Core Principle #3.
- **`azooKey_emoji_dictionary_storage/`** (`467c33a`, 2026-04-25) — azooKey's **emoji dictionary data** repo (Python generators + `EmojiDictionary` tables, per-Unicode-version regeneration). Data, not an engine. Relevance: emoji-palette entry sourcing, sibling of card #1.
- **`Taigi-Input-method-dictionary-supplement/`** (`ada348a`, 2026-01-14) — 建中's CSV supplement tables for the MOE 教育部臺灣台語輸入法 (一府五院 / 行政區 / 數字·時間·日期 / 台·臺 / 菜市仔名 / …). **Dictionary data, not an engine** — the dev-supplement source behind PR #368/#369. Relevance: **dictionary entries** to fold into our build, gated by AGENTS.md Core Principle #3 + #6 `(Hanji, romanization)` identity — not an algorithm reference.

---

## External pointers (NOT cloned under `references/`)

Worth knowing about; clone on demand when a specific question arises.

### libchewing — https://github.com/chewing/libchewing

- Mature OSS Bopomofo engine (Hakka/Mandarin), C. The IBM/Linux Bopomofo IME most distros ship with. SQLite-backed user dict, smart-phrase autocomplete.
- Read when: comparing alternative storage layouts for user freq (libchewing's SQLite schema is simpler than RIME's LevelDB).

### Gboard (Google) — proprietary, but see research papers

- "Federated Learning of Out-Of-Vocabulary Words" (Hard et al. 2018) and "Federated Learning for Mobile Keyboard Prediction" (McMahan et al. 2018) are the canonical references for on-device personalisation without server uploads.
- Read when: considering privacy-preserving user-freq sharing across devices.

### OpenVanilla — https://github.com/openvanilla/

- Umbrella project, McBopomofo's home. Hosts McBopomofo, OpenVanilla framework (older), and several utility IMEs.
- McBopomofo (already covered above) is the most-maintained module.

### ibus — https://github.com/ibus/ibus

- Not cloned. Our IBus engine (`taigi-linux-core`, zbus) talks to the IBus D-Bus interface directly; clone ibus only if that protocol needs reading beyond its published docs. (fcitx5 is cloned — card #29.)

---

## Cross-cutting insights (Taigi-specific reading order)

When designing a new engine slice, read in this order:

1. **`docs/phonetics/taigi-phonetics-reference.md`** — what TL/POJ/TPS *should* do.
2. **`docs/engine/*.md`** — what our current engine does.
3. **`khiin-reference.md`** (deep-dive) — closest OSS cousin; what they tried and what they tuned.
4. **`McBopomofo/algorithm.md`** — best documented lattice algorithm; transfer the algorithm shape, not the phonetic rules.
5. **`rime-reference.md`** (deep-dive) — pipeline modularity + user-dict math; treat as design vocabulary, not as code-to-copy.
6. **This file** (mainstream-ime-comparison.md) — back-pointer when you forget which repo covers which dimension.

For cross-platform alignment, read:

1. **Card #1 azooKey** — iOS UI patterns.
2. **`florisboard/app/src/main/kotlin/dev/patrickgold/florisboard/`** — Android IME service skeleton + Compose IME UI (engine *not* wired in).
3. **`trime/app/src/main/java/com/osfans/trime/core/` + `daemon/`** — Android IME *with* a native engine wired in via an async daemon; the FFI-threading model for our Android↔Rust boundary.
4. **`docs/contributing/cross-platform-alignment.md`** — refactor-freeze, parity-correction tier, invariant labels.

### 31. McBopomofoWeb — `references/McBopomofoWeb/`

- **What**: McBopomofo's engine rewritten in TypeScript, behind several hosts: a web page (`output/example/`), a Chrome OS input method (`src/chromeos_ime.ts`), a PIME backend (`src/pime.ts`), a CLI and an MCP server. `60ad99ef0` (2026-10-27), active.
- **Why we care**: the working reference for an input method in a page. It is why our page calls the engine synchronously from `keydown`, on the main thread.
- **Where to look**:
  - `README.COMPONENTS.md`, `src/McBopomofo/InputUI.ts` — key event → `InputController` → `KeyHandler` → `InputUI`, the interface a host implements
  - `output/example/index.js:1245-1303` — key rules: `isComposing`, `keyCode` 229, Shift tap on `keyup`, the synchronous call and `preventDefault`
  - `output/example/index.js:369-412` — caret position by a mirror element
  - `output/example/index.js:235-245` — commit by assigning `textArea.value`, which wipes the undo history
  - `e2e/feature_input.spec.js:13-16` — Playwright by real keystrokes
- **Inspiration takeaways**: (1) `InputUI` as a host interface, our `Emit` list; (2) mirror-element caret anchoring; (3) keystroke tests in real browsers.
- **Deliberately not adopted**: a TypeScript port of the engine, because ours compiles to WASM (`web-roadmap.md` § Best practices alignment); `textArea.value` commits; Google Analytics and CDN scripts; `simple-keyboard`, outside the first scope (D2).
- **License**: MIT.
- **Deep-dive**: none — `docs/architecture/web-roadmap.md` records the integration facts.

---

### 32. Asteria-Japanese-IME — `references/Asteria-Japanese-IME/`

- **What**: Windows Japanese IME on a 53,868-line Mozc patch; a small conversion model (genmai-310M / zenz-v2.5-small) generates whole sentences from the reading plus the preceding text, the lattice verifies them, TinySwallow-1.5B scores context. llama.cpp on Vulkan / CUDA. `f7a581c` (2026-12-07).
- **Why we care**: the clearest measured case for **generation over re-ranking** — Mozc 51 %, LM re-rank of lattice candidates 62 %, generation + LLM score 91.5 % (AJIMEE-Bench with previous sentence).
- **Where to look**: `docs/adr/0013-lm-rerank-in-mozc.md` (re-rank ceiling), `0016-generation-and-llm.md` (pipeline + numbers), `0076` / `0089` (noisy-channel typo correction), `0082` (exact-sentence memory), `docs/SPEC.md` §7 (training triples), `mozc/patches/0002-kotori-lm-rerank.patch`.
- **Inspiration takeaways**: (1) verify every generated sentence against the reading; (2) exact-sentence memory; (3) lattice-cost typo posterior without a model; (4) task-specific small models beat general LLMs.
- **Deliberately not adopted**: the GPU-resident 1.6 GB model stack (keyboard-extension and CPU-only targets).
- **License**: AGPL-3.0-only code since 2026-12-02 — read, do not copy; weights CC BY-SA 4.0.
- **Deep-dive**: [`auto-conversion-reference.md`](./auto-conversion-reference.md) §1.

### 33. BopoMola (善解輸入法) — `references/BopoMola/`

- **What**: Rust Bopomofo IME for macOS 26+ and Windows; per-keystroke beam decoder with an interpolated bigram / trigram / class / KN language model, plus a 31M-parameter character model (會意) that re-ranks the top 8 off the main thread. `c82d102` (2026-12-07).
- **Why we care**: shows how far a **CPU n-gram whole-sentence decoder** goes (dev302 ≈ 96 %, per-key p95 3.3 ms) and how to fold a small model in without surprising the user (generation check, no switch while the candidate window is open).
- **Where to look**: `docs/spec/decoder.md` (beam, LM formula, context bonus, sandhi), `semantic-rerank.md` (job, fusion, anti-flicker), `learning.md` (context-keyed learning, decay, privacy), `models.md` (sizes, pruning), `evaluation.md` (holdout guard, McNemar gate), `core/src/lm.rs`, `core/src/tinylm.rs`.
- **Inspiration takeaways**: (1) beam over the walker keyed on the last words; (2) λ-interpolated lexicon prior + smoothed n-gram; (3) learning keyed on (preceding Hanji, reading) with a half-life; (4) evaluation discipline with a guarded holdout.
- **Deliberately not adopted (yet)**: the neural re-ranker — needs ~10⁸ tokens of running text; its training code is not in the repo.
- **License**: Apache-2.0 code; LM and weights CC BY-SA 4.0.
- **Deep-dive**: [`auto-conversion-reference.md`](./auto-conversion-reference.md) §2.

---

## Maintenance

When adding a new repo under `references/`, append a card here, a row in the TL;DR matrix and a roster line in `tools/sync-references.sh`; if the repo is deep enough to warrant its own deep-dive (>500 LOC of read-through), create `docs/references/<repo>-reference.md` and link both ways.
