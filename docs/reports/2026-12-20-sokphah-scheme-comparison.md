# Sok-phah (速拍) Input-Scheme Comparison

> **Date**: 2026-12-20 · **Design doc**: [`../architecture/shorthand-input-roadmap.md`](../architecture/shorthand-input-roadmap.md) (D1, D5) · **Implementation**: `engine/phonetics/src/shorthand.rs`

## Summary

- **Headline keystroke savings vs. Simple Number Tone (`TL`)**:
  - **Continuous typing** (`15,889` clauses): **`−25.5%`** toneless body keystrokes (`3.094 → 2.306` keystrokes per syllable) and **`−19.2%`** with all tones `1–9` specified (`4.094 → 3.306`).
  - **End-to-end word-by-word Hanji typing** (`83,834` corpus word tokens ranked by `assets/dictionaries/dictionary.bin` `walker_cost`: type tonelessly → `Space` if 1st candidate, else type tone → `Space`, `;` / `'`, `Tab + 4..9`, or `PageDown`): **`−20.1%`** actual total keystrokes — saving **`1.12` physical keys on every word** (`5.60 → 4.47` keystrokes per word; `3.91 → 3.13` keystrokes per syllable), within **`+0.12` keystrokes per syllable** of the **Ideal Top-1 ceiling** (`3.00` keystrokes per syllable / `4.30` keystrokes per word, **`−20.8%`**).
- **Comparison vs. Telex (`c → ts`, `f → -`)**:
  - Continuous `Telex + c→ts` saves **`−4.7%`** toneless body keystrokes (`−3.7%` end-to-end) and keeps number-row reach lowest (`1.61%` end-to-end, `0%` when all-toned) because its tone keys (`x, v, y, d, z, w, q`) sit on letter rows.
  - Under normal toneless-first word typing, Sok-phah beats both Simple Number Tone and Telex on **total keystrokes** (`3.13` vs. `3.91` and `3.77` keystrokes per syllable) and **end-to-end same-finger bigrams** (`9.67%` vs. `11.10%` and `12.32%`), while committing **`99.4%`** of all words with a single commit/selection key (`Space`, `;`, or `'`) and nearly matching Simple Number Tone's physical number-row presses per word (`0.174` vs. `0.169` per word; `4.91%` vs. `3.62%` of non-`Space` keys).

---

## 1. Locked Sok-phah Keymap (`D5`, `14v`)

```text
+--------+--------+--------+--------+--------+--------+--------+--------+--------+--------+
| Q      | W      | E      | R      | T      | Y      | U      | I      | O      | P      |
|  V:iu  | tsh/au |  V:e   | r*mod  |  t/-t  | ng/-ng |  V:u   |  V:i   |  V:o   |  p/-p  |
+--------+--------+--------+--------+--------+--------+--------+--------+--------+--------+
  +--------+--------+--------+--------+--------+--------+--------+--------+--------+
  | A      | S      | D      | F      | G      | H      | J      | K      | L      |
  |  V:a   |  I:s   | kh/ai  | ph/oo  |  g/io  |  h/-h  | j/-nn  |  k/-k  |  I:l   |
  +--------+--------+--------+--------+--------+--------+--------+--------+--------+
    +--------+--------+--------+--------+--------+--------+--------+
    | Z      | X      | C      | V      | B      | N      | M      |
    |  V:ia  |  V:ua  |  I:ts  | th/ui  |  b/ue  |  n/-n  |  m/-m  |
    +--------+--------+--------+--------+--------+--------+--------+
```

- **Vowel-only keys (8)**: `a = a`, `e = e`, `i = i`, `o = o`, `u = u`, `q = iu`, `z = ia`, `x = ua`.
- **Initial + Vowel keys (6)**: `b = b / ue`, `d = kh / ai`, `f = ph / oo`, `g = g / io`, `v = th / ui`, `w = tsh / au`.
- **Initial + Coda keys (8)**: `h = h / -h`, `j = j / -nn`, `k = k / -k`, `m = m / -m`, `n = n / -n`, `p = p / -p`, `t = t / -t`, `y = ng / -ng`.
- **Initial-only keys (3)**: `c = ts`, `l = l`, `s = s`.
- **Dialectal modifier (1)**: `r` (`ir=ir`, `er=er`, `or=or`, `ior=gr`, `ioo=fr`, `ere=br`, `ee=ar`, `iri=ur`, `ie=zr`, `iai=dr`, `oi=vr`).
- **2-key core triphthongs (2)**: `iau = zu`, `uai = xi`.
- **Nasalization & syllabic nasals**: `-nnh = jh` (primary) with per-syllable short alias `j` (`hoj` / `hojh` → `honnh`; `hxjhi` → `huann-hi`); standalone `m = mm`, `mh = mmh`, `ng = yy`, `ngh = yyh`; post-initial `hm = hm`, `tng = ty`, `mng = my`.
- **Bijection verification**: `2,226` legal `(initial, final)` pairs encode with **0 single-syllable collisions** and **0 toned multi-syllable dictionary collisions** (`6` impossible nasal pairs excluded: `(m, m/mh)`, `(ng, ng/ngh)`, `(g, ng/ngh)` because `gy` encodes `iong`).

**Common syllable examples**: `台語 tâi-gí` → `tdgi` / `td5gi2` · `台灣 tâi-uân` → `tdxn` / `td5xn5` · `食飯 tsia̍h-pn̄g` → `czhpy` / `czh8py7` · `酒 tsiú` → `cq` · `水 tsuí` → `cv` · `我 guá` → `gx` · `山 suann` → `sxj` · `聲 siann` → `szj` · `人 lâng` → `lay` · `用 iōng` → `gy` · `乎 honnh` → `hoj` / `hojh` / `hoj4`.

---

## 2. How to Read Each Metric (Plain-English Guide)

- **Keystrokes per Syllable / Keystrokes per Word** *(lower is better)*: Total physical keys pressed divided by the number of Taiwanese syllables (or words) produced. Every explicit tone digit (`1–9`) or Telex tone letter (`x, v, y, d, z, w, q`) counts as 1 key **including tones `1` and `4` (`x`)**: omitting a tone leaves a syllable **tone-wildcarded** (matching tones `1–9`), whereas typing `1`, `4`, or `x` pins the exact tone and closes the syllable boundary.
- **Total Same-Finger Bigram % = Non-Repeat Jump % + Same-Key Repeat %** *(lower is better)*: Out of every consecutive pair of keys pressed (`keyᵢ → keyᵢ₊₁`), the percentage handled by the **exact same finger**.
  - *Non-Repeat Jump %*: Same finger jumping to a *different* key (e.g., Left Ring `S → X` in `suann = sxj`, or Left Index `T → F → T` when typing `f` word-hyphens). This is the main driver of typing strain and mistypes.
  - *Same-Key Repeat %*: Tapping the *same* key twice in a row (e.g., `nn` in full TL, `yy` for standalone `ng`, or cross-syllable `k + k` in `kok-ka`).
- **Number-Row Reach %** *(lower is better)*: Share of all keystrokes landing on the top number row (`1–9` and `-`), which requires stretching farthest from the home row.
- **Hand Alternation %** *(higher is better)*: Percentage of consecutive keystrokes that switch hands (`Left → Right` or `Right → Left`, e.g., `lâng = l [Right] → a [Left] → y [Right]`). Higher alternation enables smoother rhythm because the opposite hand can pre-position.
- **Home-Row %** *(higher is better)*: Percentage of keystrokes landing on the resting middle row (`A S D F G H J K L`, plus `;` and `'` in the end-to-end simulation).
- **Hand Balance & Finger-Load %** *(closer to 50/50 hands and lower peak single-finger share are better)*: Share of keystrokes handled by each hand and each of the 8 touch-typing fingers on ANSI QWERTY (`1 q a z`, `2 w s x`, `3 e d c`, `4 5 r t f g v b` on Left; `6 7 y u h j n m`, `8 i k`, `9 o l`, `0 - p` on Right).
- **Multi-Syllable Dictionary Collisions (Toneless / Toned)** *(lower is better; Toned must be `0.00%`)*: Percentage of multi-syllable entries in `dictionary/output/dictionary.csv` whose fused string decodes to two or more distinct TL readings (layout-caused phonetic ambiguity, excluding natural Hanji homophones).
- **Syllable-DAG Paths per Clause** *(lower is better)*: Average number of legal ways the syllabifier can slice a continuous toneless, hyphenless clause into valid syllables. Fewer paths mean cleaner continuous conversion.
- **Exact Clause Boundary Accuracy %** *(higher is better)*: Percentage of corpus clauses where, given only the raw toneless, hyphenless key stream, the top-1 Viterbi path recovers **every** syllable boundary in the clause without a single error.

---

## 3. Benchmark 1 — Continuous Scheme Comparison

Evaluated over **`15,889` clauses** in `corpus/taigi-typing/exampleSentences.js` and **`169,696` parsed entries** in `dictionary/output/dictionary.csv`. Telex uses TaigiKeyboard's implemented keys (`x=1/4, v=2/8, y=3, d=5, z=6, w=7, q=9`, `c → ts`, `f → -`).

### 3.1 Keystrokes per Syllable & Savings (vs. Continuous Simple Number Tone)

| Input Scheme | Toneless Keystrokes / Syllable *(vs. TL)* | All-Tones (`1–9`) Keystrokes / Syllable *(vs. TL)* | Dictionary Frequency-Weighted Toneless |
|---|---:|---:|---:|
| **Simple Number Tone (`TL`, continuous)** | `3.094` *(baseline)* | `4.094` *(baseline)* | `3.218` *(baseline)* |
| **Telex (`c→ts, f→-`) — Continuous** | `2.950` (**−4.7%**) | `3.950` (**−3.5%**) | `3.073` (**−4.5%**) |
| **Telex (`c→ts, f→-`) — With `f` Word Hyphens**\* | `3.317` (+7.2%)\* | `4.317` (+5.4%)\* | `3.309` (+2.8%)\* |
| **Sok-phah (`D5`, `14v`)** | **`2.306` (−25.5%)** | **`3.306` (−19.2%)** | **`2.384` (−25.9%)** |

*\*Versus **hyphenated** Simple Number Tone (pressing physical `-` between syllables inside words: `3.462` toneless / `4.462` all-tones), `Telex + c→ts + f` saves `−4.2%` / `−3.2%` via `c → ts`.*

### 3.2 Ergonomics & Disambiguation

| Metric *(better direction)* | Simple Number Tone (`TL`, continuous) | Telex (`c→ts, f→-`) Continuous | Telex (`c→ts, f→-`) w/ `f` Word Hyphens | Sok-phah (`D5`, `14v`) |
|---|---:|---:|---:|---:|
| **Toneless Same-Finger Bigrams** *(↓)*<br>*(Non-Repeat Jump + Same-Key Repeat)* | `11.63%`<br>*(7.09% + 4.55%)* | `12.14%`<br>*(7.55% + 4.59%)* | `14.18%`<br>*(9.61% + 4.56%)* | **`10.32%`**<br>*(8.32% + 2.00%)* |
| **All-Tones (`1–9`) Same-Finger Bigrams** *(↓)*<br>*(Non-Repeat Jump + Same-Key Repeat)* | `12.71%`<br>*(10.30% + 2.41%)* | **`11.70%`**<br>*(9.19% + 2.50%)* | `14.25%`<br>*(11.20% + 3.04%)* | `12.57%`<br>*(12.10% + 0.47%)* |
| **Number-Row Reach % (Toneless / All-Tones)** *(↓)* | `0.00% / 24.42%` | **`0.00% / 0.00%`** | **`0.00% / 0.00%`** | `0.00% / 30.25%` |
| **Hand Alternation % (Toneless / All-Tones)** *(↑)* | `54.50% / 54.94%` | **`57.29% / 56.45%`** | `57.24% / 52.47%` | `55.55% / 54.21%` |
| **Home-Row % (Toneless / All-Tones)** *(↑)* | `43.02% / 32.51%` | `40.22% / 33.76%` | **`46.84% / 39.39%`** | `38.98% / 27.19%` |
| **Dictionary Collisions (Toneless / Toned)** *(↓)* | `1.23% / 0.00%` | `1.23% / 0.00%`\* | **`0.00% / 0.00%`** *(intra-word)* | **`0.64% / 0.00%`** |
| **Syllable-DAG Paths per Clause (raw harness)** *(↓)* | `3,690.7` *(engine: `530.6`)* | `3,690.7` *(engine: `530.6`)*\* | *Not applicable (explicit `f`)* | **`40.9`** |
| **Exact Clause Boundary Accuracy (unigram)** *(↑)* | `85.93%` *(engine: `88.41%`)* | `85.93%` *(engine: `88.41%`)*\* | *Not applicable (explicit `f`)* | **`92.75%`** |

*\*In `engine/composing/src/transition.rs`, `affricate::expand` expands typed `c` into `"ts"` in the raw buffer before the syllabifier runs, so continuous `Telex + c→ts` shares the exact same internal buffer, collision rate, DAG branching, and boundary accuracy as Simple Number Tone.*

**Why typing `f` word hyphens costs more**: Adding `f` at every intra-word boundary adds `+0.31` extra keys per syllable while saving only `0.001` tone-fallback keys per syllable (toneless Top-1 accuracy rises just `+0.17` percentage points, `83.12% → 83.29%`), and `f` sits on the crowded Left Index (`r, t, f, g, v, b`), creating repeated Left-Index jumps (`it-tīng` → `itfting`, `tsóng-thóng` → `congfthong`). Treating `f → -` as an occasional escape hatch (e.g., `ff` for `--` khinsiann) avoids both penalties.

### 3.3 Hand Balance & Finger-Load Distribution (Toneless / All-Tones)

Standard ANSI QWERTY touch-typing finger assignment over the same continuous corpus stream:

| Hand / Finger | Simple Number Tone (`TL`, continuous) | Telex (`c→ts, f→-`) Continuous | Telex (`c→ts, f→-`) w/ `f` Word Hyphens | Sok-phah (`D5`, `14v`) |
|---|---:|---:|---:|---:|
| **Left Pinky** (`1 q a z`) | `12.44% / 13.51%` | `13.05% / 9.74%` | `11.60% / 8.92%` | `11.65% / 13.21%` |
| **Left Ring** (`2 w s x`) | `7.56% / 10.38%` | `3.03% / 14.29%` | `2.70% / 13.07%` | `9.24% / 12.22%` |
| **Left Middle** (`3 e d c`) | `4.09% / 6.10%` | `9.19% / 10.58%` | `8.17% / 9.68%` | `13.65% / 13.25%` |
| **Left Index** (`4 5 r t f g v b`) | `16.62% / 18.89%` | `12.54% / 15.83%` | `22.23% / 22.99%` | `15.63% / 18.73%` |
| **Right Index** (`6 7 y u h j n m`) | `28.90% / 26.60%` | `30.32% / 25.76%` | `26.96% / 23.57%` | **`24.67% / 23.10%`** |
| **Right Middle** (`8 i k`) | `19.90% / 16.61%` | `20.88% / 15.59%` | `18.56% / 14.26%` | `15.46% / 12.72%` |
| **Right Ring** (`9 o l`) | `8.85% / 6.69%` | `9.28% / 6.93%` | `8.26% / 6.34%` | `8.00% / 5.58%` |
| **Right Pinky** (`0 - p`)\* | `1.63% / 1.23%` | `1.71% / 1.28%` | `1.52% / 1.17%` | `1.70% / 1.18%` |
| **Left Hand Total** | `40.71% / 48.87%` | `37.81% / 50.43%` | `44.70% / 54.65%` | **`50.17%`** `/ 57.42%` |
| **Right Hand Total** | `59.29% / 51.13%` | `62.19% / 49.57%` | `55.30% / 45.35%` | **`49.83%`** `/ 42.58%` |

*\*In end-to-end typing, Right Pinky also carries `;`, `'`, `-`, `Enter`, and `Backspace`.*

- **Best toneless balance & lowest hotspot**: Sok-phah reaches a dead-even **`50.17% / 49.83%`** hand split (vs. TL `40.71% / 59.29%` and continuous Telex `37.81% / 62.19%`, where `c → ts` drops left-hand `t`/`s`), cuts the Right-Index peak from `28.90%–30.32%` down to **`24.67%`**, and avoids the `22.23%` Left-Index spike of `f`-hyphenated Telex while spreading work onto Left Middle (`13.65%` vs. TL `4.09%`) and Left Ring (`9.24%` vs. Telex `2.70%–3.03%`).
- **All-tone trade-off**: Because tones `1–5` (`74.2%` of corpus syllables) sit on the left half of the number row and represent `30.3%` of Sok-phah's shorter all-tone stream, all-tone typing tilts left (`57.42% / 42.58%`), whereas continuous Telex stays balanced (`50.43% / 49.57%`) with lower Left Pinky (`9.74%` vs. `13.21%`) at the expense of Left Ring (`14.29%`). In actual toneless-first typing (~17% of words take a tone digit), Sok-phah stays near `~51% L / 49% R`.

---

## 4. Benchmark 2 — End-to-End Word-by-Word Hanji Commit Simulation

Simulated across **`83,834` real corpus word tokens (`119,937` syllables, `1.431` syllables/word)** aligned from `corpus/taigi-typing/exampleSentences.js` against production `assets/dictionaries/dictionary.bin` `walker_cost` ranking, modeling a normal user's decision flow alongside an **Ideal Top-1** lower bound:

- **Ideal Top-1 (`Body + Space`)**: Theoretical lower bound if every word were already the 1st candidate (`slot 0`) regardless of engine ranking (`0` tone keys + `1` `Space` commit key per word).
- **Actual Human Flow**:
  1. Type the word **tonelessly**.
  2. If the target Hanji is the **1st candidate (slot 0)** → press **`Space`** (1 key).
  3. Otherwise, **type the tone** (final syllable's tone digit `1–9` in Simple Number Tone / Sok-phah, or Telex tone letter `x, v, y, d, z, w, q`, **including tones `1` and `4` / `x`** to pin the exact tone).
  4. Commit or select from the toned candidate list:
     - Now **1st candidate (slot 0)** → **`Space`** (1 key).
     - **Page 1 (slots 1–8, 2nd–9th candidate)**:
       - **Simple Number Tone**: 1 bare letter (`w, d, f, z, x, v, y, ;`).
       - **Telex (`c → ts`, `f → -`)**: 1 bare digit (`2–9`).
       - **Sok-phah `D5`**: **`;`** (2nd, 1 key), **`'`** (3rd, 1 key), or **`Tab` + `4–9`** (4th–9th, 2 keys).
     - **Page 2+ (rank ≥ 9)** → `PageDown` (`1` key per extra page) + slot key.

### 4.1 Total Keystrokes & Word Outcomes

| Input Scheme | Ideal Top-1 / Syllable *(vs. TL)* | Ideal Top-1 / Word | Actual Keystrokes / Syllable *(vs. TL)* | Actual Keystrokes / Word | Actual Breakdown (`Body + Tone + Selection`) | Toneless Top-1 (`Space`) | Toned → Top-1 (`Space`) | Toned → Page 1 (1-key) | Toned → Page 1 (`Tab+4..9`) | Toned → Page 2+ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **Simple Number Tone (`TL`, `w..;`)** | `3.793` *(baseline)* | `5.427` | `3.911` *(baseline)* | `5.595` | `3.094 + 0.118 + 0.699` | `83.12%` | `9.69%` | `7.17%` | `0.00%` | `0.02%` |
| **Telex (`c→ts, f→-`) — Continuous (`2..9`)** | `3.649` (**−3.8%**) | `5.220` | `3.767` (**−3.7%**) | `5.389` | `2.950 + 0.118 + 0.699` | `83.12%` | `9.69%` | `7.17%` | `0.00%` | `0.02%` |
| **Telex (`c→ts, f→-`) — w/ `f` Word Hyphens** | `3.958` (+4.4%) | `5.663` | `4.075` (+4.2%) | `5.830` | `3.259 + 0.117 + 0.699` | `83.29%` | `9.56%` | `7.13%` | `0.00%` | `0.02%` |
| **Sok-phah (`D5`, `14v`)** | **`3.004` (−20.8%)** | **`4.298`** | **`3.126` (−20.1%)** | **`4.472`** | **`2.306 + 0.117 + 0.703`** | **`83.23%`** | **`9.60%`** | **`6.54%`** | **`0.61%`** | **`0.02%`** |

### 4.2 End-to-End Ergonomics (Full Non-`Space` Stream Including Tone, `Tab`, and Selection Keys)

| Metric *(better direction)* | Simple Number Tone (`TL`) | Telex (`c→ts, f→-`) Continuous | Telex (`c→ts, f→-`) w/ `f` Word Hyphens | Sok-phah (`D5`, `14v`) |
|---|---:|---:|---:|---:|
| **End-to-End Same-Finger Bigrams** *(↓)*<br>*(Non-Repeat Jump + Same-Key Repeat)* | `11.10%`<br>*(6.71% + 4.40%)* | `12.32%`<br>*(7.77% + 4.55%)* | `13.82%`<br>*(10.00% + 3.82%)* | **`9.67%`**<br>*(8.14% + 1.53%)* |
| **Number-Row Reach %** *(↓)* | `3.62%` | `1.61%` | **`1.46%`** | `4.91%` |
| **Hand Alternation %** *(↑)* | `54.80%` | `57.43%` | **`57.94%`** | `56.59%` |
| **Home-Row %** *(↑)* | `41.19%` | `38.68%` | **`44.24%`** | `38.12%` |

### Key takeaways
1. **Actual flow lands within `+0.12` keystrokes/syllable (`+0.17` keys/word) of the Ideal Top-1 ceiling**: Because `83.23%` of corpus words are already Top-1 tonelessly and another `9.60%` rise to Top-1 once their tone is typed (`92.83%` committed with `Space`), actual typing (`3.126` keystrokes/syllable, **`−20.1%`**) sits right above the `100%` Top-1 theoretical floor (`3.004` keystrokes/syllable, **`−20.8%`**).
2. **`99.37%` of words commit with a single commit/selection key (`Space`, `;`, or `'`)**: Once a non-Top-1 word is toned, passive `;` (2nd) and `'` (3rd) cover **`91.5%`** (`6.54% / 7.15%`) of remaining Page-1 selections, so two-key `Tab + 4..9` fires on only **`0.61%`** of words (`~1` in `164` words).
3. **Why Number-Row Reach % is `1.61%` (Telex) vs. `3.62%` (Simple Number Tone) vs. `4.91%` (Sok-phah)**:
   - **Telex (`1.61%`)** uses letter tone keys (`x, v, y, d, z, w, q`), reaching the number row only when selecting toned slots 2–9 with `2..9` (`7.17%` of words).
   - **Simple Number Tone (`3.62%`)** uses letter-row `BareKeys` (`w, d, f, z, x, v, y, ;`) for Page-1 selection, so its number-row presses come solely from typing tone digits `1–9` on the `16.88%` of words that miss toneless Top-1 (`0.169` number-row presses/word).
   - **Sok-phah (`4.91%`)** makes almost the exact same physical number of number-row presses per word (`0.174` per word: `16.77%` tone digits + `0.61%` `Tab + 4..9`); its percentage share is `1.29` pp higher primarily because its shorthand letter stream is **`25.5%` shorter** (`2.306` vs. `3.094` body keystrokes/syllable).
