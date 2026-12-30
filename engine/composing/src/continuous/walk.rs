//! The whole-sentence walk and the slot-0 candidate it synthesizes.

use super::edge::{
    custom_edge_keys, edge_key_map, edge_lookup, learned_edge_keys, rows_for_edge, EdgeLookup,
};
use super::recase::{
    recase_hanji, recase_roman, recase_sh_roman, recase_tl_as_poj_display, shows_poj_roman_in_hanji,
};

use crate::shadow::{
    greedy_longest_syllabification, span_min_syllable_count, strip_tones_for_mode,
};
use lexicon::dictionary_reader::{DEV_BIT, NO_ROWID};
use lexicon::{
    edge_words_for_key_with_barriers, ConsumedSpan, ContinuousFetchCtx, CustomEntry, EdgePlace,
    EdgeUserRows, LearnedEntry, SyllableInventory, COVERAGE_KIND_FULL,
};
use ranking::WALKER_COST_UNPRICED;

/// The slot-0 walker's native result. The seam in [`assemble_candidates`]
/// converts it to a `RawCandidate`; slot 0 is an explicit prepend, never
/// sort-compared, so the rank facts a fetched row carries (`score`,
/// `frequency`, `bitmask`) are stamped `0` there.
///
/// [`assemble_candidates`]: super::assemble::assemble_candidates
pub(super) struct WalkerSlot0 {
    pub consumed_span: ConsumedSpan,
    pub syllable_count: u8,
    pub display_text: String,
    pub roman: String,
    pub hanji: Option<String>,
    /// v3.6.1 R2 — canonical TL identity (`RawCandidate.canonical_tl`),
    /// computed ONCE here from the synth `roman` (the single point that
    /// knows the fold rule) so the seam reads it instead of re-folding.
    pub canonical_tl: String,
    pub user_weight: f64,
    pub coverage_kind: u8,
    pub is_custom: bool,
    /// How many lattice edges — words — the path takes. A list of one word
    /// (a Hanji conversion's `FetchAtPos`) lists a
    /// one-edge path only.
    pub edge_count: usize,
}

/// v3.5.8 S2 (Codex post-impl P1, 2026-05-16) — `consumed_span` for
/// the synthesized slot-0 candidate, or `None` to suppress the synth.
///
/// The walker spans the **shadow** (`0..shadow_len`); its slot-0
/// candidate commits in **raw** byte space under forward-only Model B.
/// They line up only when the shadow's end maps back to the full raw
/// buffer. A **trailing** hyphen (`tai-`, `tai-bak-`) is stripped from
/// the shadow and the S1 `build_hyphen_shadow` contract keeps it in
/// the pending raw buffer, so `shadow_to_raw_end[shadow_len] <
/// raw_len`. Emitting a `(0, raw_len)` full-buffer synth there would
/// wrongly consume / drop that pending `-`, violating the S1
/// trailing-hyphen contract — so suppress the synth and leave the
/// span-local list untouched (pre-S2 behavior). Leading / internal
/// hyphens fold INTO the consumed prefix
/// (`shadow_to_raw_end[shadow_len] == raw_len`) and still synth.
pub(crate) fn synth_consumed_span(
    shadow_to_raw_end: &[usize],
    shadow_len: usize,
    raw_len: u32,
) -> Option<(u32, u32)> {
    // `shadow_to_raw_end` always has length `shadow_len + 1`
    // (`build_hyphen_shadow` / `canonicalize_poj_shadow` contract),
    // so indexing `[shadow_len]` is in bounds.
    (shadow_to_raw_end[shadow_len] as u32 == raw_len).then_some((0, raw_len))
}

/// The walker bigram over the loaded `dictionary.bin` pair counts
/// (`docs/architecture/bigram-lm-roadmap.md` D6).
struct DictionaryBigram<'a> {
    dict: &'a lexicon::dictionary_reader::DictionaryReader,
    discount: f64,
}

impl crate::lattice::WalkerBigram for DictionaryBigram<'_> {
    type Continuations = lexicon::dictionary_reader::BigramContinuations;

    fn continuations(&self, previous_rowid: u32) -> Option<Self::Continuations> {
        self.dict.bigram_continuations(previous_rowid)
    }

    fn evidence(
        &self,
        continuations: &Self::Continuations,
        next_rowid: u32,
    ) -> crate::lattice::BigramEvidence {
        crate::lattice::BigramEvidence {
            total: continuations.total,
            distinct: continuations.distinct,
            pair_count: self.dict.bigram_pair_count(continuations, next_rowid),
            discount: self.discount,
        }
    }
}

/// The whole-sentence walk over `continuous_keys`' lattice: the minimum-cost
/// path spanning the shadow, each edge resolved to its custom, dictionary
/// (with the learned rows competing) or OOV content. `None` when no edge
/// chain spans the buffer. Shared by the slot-0 synthesis
/// ([`synth_cut`]) and the preedit conversion
/// (`crate::conversion`), which present the same path differently.
pub(crate) fn walk_buffer(
    continuous_keys: &crate::shadow::ContinuousKeys,
    inv: &SyllableInventory,
    ctx: &ContinuousFetchCtx<'_>,
) -> Option<crate::lattice::BestPath> {
    let crate::shadow::ContinuousKeys {
        shadow,
        lattice,
        barriers,
        hyphen_runs,
        ..
    } = continuous_keys;
    let ContinuousFetchCtx {
        custom,
        learned,
        mode,
        ..
    } = *ctx;
    // v3.5.8 S6 (Codex pre-impl S6 Q2/Q6, 2026-05-17) — per-fetch
    // map from a custom entry's normalized toneless key to the
    // entry. `custom_toneless_key` reuses the SAME shadow pipeline
    // the edge keys use, so a hit here is byte-identical to a
    // lattice edge's `tl:{toneless}` (Q2 BLOCK: a plain
    // tone-digit-strip would not fold a POJ/diacritic custom roman
    // like `tâi-uân`). Entries under one key keep `custom` order — the
    // dedupe's insertion order in the edge pick (Codex Q6: explicit, not
    // `HashMap` overwrite/iteration).
    //
    // S6 byte-identity invariant: the SAME `mode` (`ctx.mode`) feeds the
    // caller's `build_shadow_lattice_with_barriers` and
    // `custom_toneless_key` here — a split-brain (POJ-aware edges,
    // mode-blind custom keys) would silently drop custom matches in
    // POJ mode.
    let custom_map = edge_key_map(custom, |entry| custom_edge_keys(&entry.roman, mode));
    // Learned phrases (§50) — keyed through [`learned_edge_keys`] so the
    // canonical-TL row lands on the mode's own key family. Consumed by the
    // edge pick below as a COMPETITOR of the dictionary rows, as the custom
    // map is (Codex 2026-09-20 F5).
    let learned_map = edge_key_map(learned, |entry| {
        learned_edge_keys(&entry.canonical_tl, mode)
    });

    let custom_word_cost = ctx
        .dict
        .walker_model()
        .cost_of_count(crate::lattice::USER_ENTRY_EFFECTIVE_COUNT);
    let bigram = DictionaryBigram {
        dict: ctx.dict,
        discount: ctx.dict.walker_model().bigram_discount(),
    };
    // The previous word stands next to the first word only; what follows is
    // read by its own neighbours (§56).
    let later_words = ContinuousFetchCtx {
        context: ranking::ContextRanks::empty(),
        tone_pin: ctx.tone_pin.clone(),
        whole_buffer_key: ctx.whole_buffer_key.clone(),
        ..*ctx
    };
    let path = crate::lattice::walk_best(
        lattice,
        shadow.len(),
        custom_word_cost,
        &bigram,
        |start, end| {
            // The tone pin is computed BEFORE the custom rows are gathered so
            // every edge source answers to the same pin: a custom entry
            // synthesized past the guard would land at slot 0, where no
            // downstream lexicon filter can reach it (Codex post-impl BLOCK,
            // 2026-08-20).
            let Some(EdgeLookup {
                toneless,
                raw_span,
                span_key:
                    crate::shadow::SpanKey {
                        key: dict_key,
                        final_only: edge_final_only,
                        tone_pin: edge_tone_pin,
                    },
            }) = edge_lookup(continuous_keys, start, end, mode)
            else {
                return Vec::new();
            };
            // v3.5.9 B-2 — walker edge key is mode-aware: the same `mode`
            // feeding the shadow + lattice (`build_shadow_lattice_with_barriers`) above
            // also feeds the key prefix here, so the lookup family is
            // consistent with the inventory family that produced the edge.
            let key_prefix = phonetics::KeyFamily::for_input_mode(mode).prefix();
            // Custom row matching stays tone-INSENSITIVE: `custom_map` is
            // keyed by `custom_toneless_key` (toneless), so it is queried with
            // the toneless key — a custom word is a specific user entry, matched
            // per the legacy toneless rule. What the tone pin adds is not a
            // different match key but an eligibility gate on the ENTRY's own
            // reading: with the edge typed with a digit (§17) or closed by the
            // keyboard's space (§41), an entry whose reading disagrees there is
            // not the word the user asked for. Every eligible entry under the
            // key enters the pick, so an entry that carries the typed tone is
            // never hidden behind one that does not.
            //
            // Both pins fire in every mode: a TL / POJ stored custom roman keys
            // under TPS by its Bopomofo face (`custom_toneless_key`), and a
            // custom entry synthesized past the pin becomes slot 0, where no
            // downstream lexicon filter can reach it (Codex post-impl
            // 2026-08-20).
            let custom_key = format!("{key_prefix}{toneless}");
            // Custom rows and learned phrases (§50) under this edge's key join
            // the dictionary's own edge pick
            // (`lexicon::best_candidate_for_key_with_barriers`) as competitors,
            // ordered by the list's own `CandidateSortKey` — no longer a
            // first-wins custom override (USER 2026-10-16: a never-selected
            // custom 屢 `lí` took the `li2` edge from 你, and from a custom 李
            // picked 7×). The dictionary rows honour
            // `ctx.enabled_sources_bitmask` (PR-9.6; for the switched-off
            // ones that join, `lexicon::SENTENCE_SOURCES`); user rows are not a
            // toggleable source. When any user row matched, the pick is priced
            // at most at the loaded model's custom-word cost so the span the user
            // filed or once composed as one word keeps winning the segmentation (the #69
            // span-vs-word decoupling: "is this span a word" is the cap, "which
            // word" is the pick).
            let custom_for_edge = rows_for_edge(&custom_map, &custom_key, |entry: &CustomEntry| {
                edge_tone_pin.admits_custom(&entry.roman, mode)
            });
            let learned_for_edge =
                rows_for_edge(&learned_map, &custom_key, |entry: &LearnedEntry| {
                    edge_tone_pin.admits_learned(&entry.canonical_tl, mode)
                });
            // A word that is the whole buffer has no neighbours, so it is the
            // list's own pick. After a typed `--` comes a neutral-tone word,
            // which the pair counts do not tell from its full-tone homophone (食矣 / 食鴨 for `tsiah--ah`).
            let after_khinsiann = hyphen_runs
                .iter()
                .any(|&(offset, run)| offset == start && run >= 2);
            let whole_input = (start, end) == (0, shadow.len());
            let place = EdgePlace {
                in_sentence: !after_khinsiann && !whole_input,
                meets_khinsiann: hyphen_runs
                    .iter()
                    .any(|&(offset, run)| (start..end).contains(&offset) && run >= 2),
            };
            // A typed tone closes a syllable, so an input that spells one syllable
            // with its tone is that syllable: `ue5` is 鞋, never 有的. Without a tone
            // it stays open (`mau` can be 嘛有) and the prices decide. The tone is a
            // digit or a TPS mark, which the toneless key drops, or the space that
            // closes a TPS syllable; a leading `-` pins the edge without one.
            let tone_typed = toneless.len() < shadow.len() || barriers.contains(&shadow.len());
            let one_toned_syllable = whole_input
                && tone_typed
                && edge_tone_pin != lexicon::TonePin::None
                && span_min_syllable_count(shadow, inv, mode, barriers) == Some(1);
            let ctx = if start == 0 { ctx } else { &later_words };
            let words = edge_words_for_key_with_barriers(
                &dict_key,
                &edge_final_only,
                &edge_tone_pin,
                raw_span,
                EdgeUserRows {
                    custom: &custom_for_edge,
                    learned: &learned_for_edge,
                },
                ctx,
                place,
            );
            if !words.is_empty() {
                let has_user_row = !custom_for_edge.is_empty() || !learned_for_edge.is_empty();
                let toneless_len = toneless.chars().count();
                return words
                    .into_iter()
                    .enumerate()
                    .map(|(index, word)| {
                        let lexicon::EdgeBest {
                            candidate: c,
                            span_walker_cost,
                            bigram_rowid,
                            span_user_weight,
                        } = word;
                        // Word = the edge pick (user weight, context, corpus cost). Cost =
                        // `span_walker_cost` (key min) so a rarer preferred
                        // homophone does not lose the segmentation; the S3
                        // path discount reads the pick's own `user_weight`.
                        crate::lattice::EdgeChoice {
                            rowid: bigram_rowid,
                            roman: c.roman,
                            hanji: c.hanji,
                            canonical_tl: c.canonical_tl,
                            display_text: c.display_text,
                            // S5 (Codex pre-impl Q2 BLOCK): explicit
                            // dict-hit flag — the `Some(c)` branch IS a
                            // dictionary record. The no-dict carve-out must
                            // key off this, never `hanji.is_none()` /
                            // `frequency == 0`.
                            dict_hit: true,
                            is_custom: c.is_custom,
                            walker_cost: if one_toned_syllable {
                                0
                            } else if whole_input && c.syllable_count > 1 {
                                span_walker_cost
                                    .min(crate::lattice::whole_input_cost_cap(custom_word_cost))
                            } else {
                                span_walker_cost
                            },
                            // The pick alone: capping its homophones too would
                            // erase the corpus order among them (§50).
                            user_row: has_user_row && index == 0,
                            syllable_count: c.syllable_count,
                            // khiin `word_len` for the S5 length
                            // normalization (Codex pre-impl Q1 BLOCK).
                            toneless_len,
                            user_weight_delta: span_user_weight,
                        }
                    })
                    .collect();
            }
            // No dict hit: the edge's own toneless roman, SAME code
            // path as a dict edge (no redundant fallback, `AGENTS.md`)
            // but flagged `dict_hit: false`. A synthesized roman
            // edge has no `user_frequency.db` history key so its
            // walker user weight stays neutral
            // (`user_weight_delta = 0.0`). The user-facing
            // per-syllable romanization for a wholly no-dict buffer
            // is produced by the explicit no-dict carve-out below
            // (keyed off `dict_hit`), NOT by an edge-cost tie lever.
            //
            // v3.5.8 RC0: what stops a multi-syllable OOV blob
            // from undercutting a dict-covering path is now
            // `edge_cost`'s char-keyed per-char `BIG` penalty
            // (`OOV_PER_CHAR_PENALTY * toneless_len`), NOT the
            // syllable count. `syllable_count` here is metadata
            // only — it flows into the synthesized slot-0
            // candidate's syllable sum, so it is still kept honest
            // (not a hardcoded `1`) via a **guaranteed-reachable**
            // min-syllable-hop walk over the lattice's own
            // single-syllable step primitive
            // ([`span_min_syllable_count`]) — NOT
            // `greedy_longest_syllabification(...).unwrap_or(1)`,
            // which can dead-end on a span still lattice-
            // syllabifiable via a non-greedy split and then
            // under-count the synth syllable sum (Codex pre-impl
            // RC0 Q3; PR #290 P1 r3255035136). `None` is
            // unreachable for a real lattice edge (Codex pre-impl
            // Q1/Q2 OK); if the edge/provider invariant is ever
            // broken, fail-closed by dropping the edge — the buffer
            // is still spanned via finer edges.
            // §52: an OOV reading is the span's letters as one blob,
            // so an edge crossing a typed `-` would render `a-i` as
            // `ai`. Drop it — the single-syllable edges either side
            // still span the buffer and take the typed join.
            let oov_barriers = crate::shadow::oov_reading_barriers(barriers, start, end, mode);
            if oov_barriers.iter().any(|&b| b < end - start) {
                return Vec::new();
            }
            let toneless_len = toneless.chars().count();
            let Some(syllables) =
                span_min_syllable_count(&shadow[start..end], inv, mode, &oov_barriers)
            else {
                return Vec::new();
            };
            let syllable_count = syllables.clamp(1, u8::MAX as usize) as u8;
            vec![crate::lattice::EdgeChoice {
                rowid: NO_ROWID,
                roman: toneless,
                hanji: None,
                canonical_tl: String::new(),
                display_text: String::new(),
                dict_hit: false,
                // S6: a synthesized OOV roman edge is not custom.
                is_custom: false,
                walker_cost: WALKER_COST_UNPRICED,
                user_row: false,
                syllable_count,
                toneless_len,
                user_weight_delta: 0.0,
            }]
        },
    );

    path.filter(|path| !path.choices.is_empty())
}

/// The sentence cut the slot-0 synth reads: the walker's path over the whole
/// buffer, and which spans of it are the words. One decision for every
/// reader — the candidate list's slot 0 ([`walker_slot0`]) and the developer
/// explain view (`continuous::segmentation`).
pub(crate) struct SynthCut {
    /// The lowest-cost path. Under [`SynthWords::Syllables`] its edges are
    /// not the cut shown — only its edge count and custom flags are read.
    pub path: crate::lattice::BestPath,
    pub words: SynthWords,
}

/// Which spans of a [`SynthCut`] are its words.
pub(crate) enum SynthWords {
    /// A dictionary word lies on the path: each path edge is one word.
    Edges,
    /// No dictionary word anywhere on the path: the greedy-longest syllable
    /// reading (or exact backward-reachability reading under Sok-phah), as
    /// shadow spans.
    Syllables(Vec<(usize, usize)>),
}

/// The slot-0 synth's cut for the buffer, or `None` when the synth is
/// suppressed: a trailing hyphen leaves the shadow short of raw, the walker
/// cannot span the buffer, the path is all OOV with the Supplementary Word
/// List (dev) switched off (§57), the all-OOV reading cannot be syllabified,
/// or it is one syllable in TL/POJ, which would repeat the §34 literal (#1030).
/// The caller then leaves the span-local list untouched (pre-S2 behavior).
///
/// `continuous_keys` is the seam's single `build_continuous_keys` result
/// (shadow / lattice / barriers — the per-key vectors are the span-local
/// fetch's, unused here); `ctx` is the same [`ContinuousFetchCtx`] the
/// span-local fetch reads (`mode` / `custom` / `freq_map` / `now_ms` /
/// `enabled_sources_bitmask` + the dictionary readers).
pub(super) fn synth_cut(
    raw_len: u32,
    continuous_keys: &crate::shadow::ContinuousKeys,
    inv: &SyllableInventory,
    ctx: &ContinuousFetchCtx<'_>,
) -> Option<SynthCut> {
    let crate::shadow::ContinuousKeys {
        shadow,
        shadow_to_raw_end,
        barriers,
        ..
    } = continuous_keys;
    let mode = ctx.mode;
    // Codex post-impl S2 P1: suppress the synth when a trailing
    // hyphen leaves the shadow short of the raw buffer (a
    // `(0, raw_len)` synth would mis-commit the pending `-`).
    // Cheap early-out before walking.
    synth_consumed_span(shadow_to_raw_end, shadow.len(), raw_len)?;
    let path = walk_buffer(continuous_keys, inv, ctx)?;

    // v3.5.8 S5 (Codex pre-impl Q2, 2026-05-17) — no-dict carve-out.
    // "No dictionary hit anywhere" is detected via the explicit
    // `dict_hit` flag, NOT `hanji.is_none()` / `frequency == 0` (a
    // dict record may be roman-only; zero frequency is
    // representable — Codex BLOCK). Under the S5 min-cost objective
    // an all-OOV buffer collapses to the fewest-edge blob
    // (`taiuantai`), wrong for a romanization the user wants to
    // read. Re-derive the user-facing roman as the greedy
    // longest-syllable syllabification (`tai uan tai`) — an
    // explicit rule OUTSIDE `edge_cost`, not an OOV cost tuned to
    // fight the corpus normalization. Greedy-longest (the canonical
    // romanization reading) is used rather than literal
    // max-syllable-count: the latter would over-split into
    // sub-syllables (`ta i u an …`), reproducing the very
    // over-segmentation S5 removes, and contradicts the documented
    // `taiuantai → tai uan tai` expectation.
    if path.choices.iter().any(|c| c.dict_hit) {
        return Some(SynthCut {
            path,
            words: SynthWords::Edges,
        });
    }
    if ctx.enabled_sources_bitmask & u32::from(DEV_BIT) == 0 {
        return None;
    }
    match greedy_longest_syllabification(
        shadow,
        inv,
        mode,
        &crate::shadow::oov_reading_barriers(barriers, 0, shadow.len(), mode),
    ) {
        // #1030: a one-syllable synth (`huh`) only re-reads the typed text,
        // which the §34 literal owns in TL/POJ (TPS has no literal).
        Some(segs)
            if segs.len() == 1
                && matches!(
                    mode,
                    phonetics::InputMode::Tl | phonetics::InputMode::Poj | phonetics::InputMode::Sh
                ) =>
        {
            None
        }
        Some(segs) if !segs.is_empty() => Some(SynthCut {
            path,
            words: SynthWords::Syllables(segs),
        }),
        // Cannot cleanly syllabify the buffer → leave the
        // span-local list untouched (pre-S2 behavior, mirrors
        // the synth_consumed_span trailing-hyphen suppression).
        _ => None,
    }
}

/// v3.5.9 A2 — the slot-0 whole-sentence candidate for a [`SynthCut`].
/// Returns [`WalkerSlot0`]; the seam converts it to a `RawCandidate`.
///
/// v3.5.9 B-0c — `mode` comes from `ctx`, the same value that fed
/// `build_shadow_lattice_with_barriers` (seam) and `custom_toneless_key`
/// ([`walk_buffer`]), so the single-source-of-truth invariant cannot be
/// silently broken by a future seam refactor.
#[allow(clippy::too_many_arguments)]
pub(super) fn walker_slot0(
    raw: &str,
    continuous_keys: &crate::shadow::ContinuousKeys,
    ctx: &ContinuousFetchCtx<'_>,
    cut: &SynthCut,
    renders_poj: bool,
    prev_in_neutral: bool,
    at_buffer_start: bool,
    han_lo_auto_space: bool,
    allow_roman_digit: bool,
) -> WalkerSlot0 {
    let crate::shadow::ContinuousKeys {
        shadow,
        shadow_to_raw_end,
        ..
    } = continuous_keys;
    let ContinuousFetchCtx {
        freq_map,
        now_ms,
        mode,
        han_lo_in_word_joiner,
        ..
    } = *ctx;
    let SynthCut { path, words } = cut;
    // `synth_cut` passed `synth_consumed_span`, so the synth spans the whole buffer.
    let consumed_span = (0, raw.len() as u32);
    // v3.5.8 #288 (per-segment case-from-raw) composes with the
    // dict-hit branch: each chosen edge's canonical roman is recased
    // to mirror the user's raw input for that edge's own byte span
    // (per-edge, NOT whole buffer: `hitTUI` keeps segment 2 upper).
    // `path.edges` are shadow offsets; `shadow_to_raw_end` maps them
    // back to the raw buffer. The all-OOV carve-out stays unrecased — it
    // is a synthesized reading, not an edge the user typed a case intent
    // for; greedy-longest segments are independent of `path.edges`.
    let (parts, syllable_count) = match words {
        SynthWords::Edges => {
            let parts = edge_romans(raw, shadow_to_raw_end, path, mode);
            let s = path
                .choices
                .iter()
                .map(|c| u32::from(c.syllable_count))
                .sum::<u32>()
                .min(u32::from(u8::MAX)) as u8;
            (parts, s)
        }
        SynthWords::Syllables(segs) => {
            // v3.5.9 D / C-3b — mode-aware tone strip. TPS no-dict
            // synth strips Bopomofo tone marks per syllable; Sok-phah
            // decodes each shorthand syllable to canonical TL; TL/POJ
            // keep the byte-identical ASCII-digit drop.
            let parts = segs
                .iter()
                .map(|&(s, e)| {
                    if mode == phonetics::InputMode::Sh {
                        phonetics::decode_sh_buffer(
                            &shadow[s..e],
                            false,
                            phonetics::case_transform::NasalMarkerCaseMode::FollowPreviousLetter,
                        )
                    } else {
                        strip_tones_for_mode(&shadow[s..e], mode)
                    }
                })
                .collect::<Vec<_>>();
            let s = segs.len().min(u8::MAX as usize) as u8;
            (parts, s)
        }
    };
    // §10.2 slot-0 word space. The separators the user typed are rendered
    // onto it by Step 5 (§55) like on every other row, so `canonical_tl`
    // (folded from a space join too) never forks on a typed separator.
    //
    // A piece opening with the neutral-tone mark (`--ah`, `·ah`) is written
    // against the syllable before it (`tsia̍h--ah`), as a typed `--` renders
    // it and as the nailed commit writes it; the identity below stays folded
    // from the plain space join, so it does not fork on the mark either.
    let space_joined = parts.join(" ");
    let roman = join_attaching_neutral_pieces(&parts);
    let edges = matches!(words, SynthWords::Edges);
    let hanji_spelled = spells_hanji(path, edges);
    let hanji = sentence_hanji(
        path,
        &parts,
        raw,
        continuous_keys,
        mode,
        renders_poj,
        ctx.khinsiann_in_hanji,
        edges,
        prev_in_neutral,
        at_buffer_start,
        han_lo_auto_space,
        allow_roman_digit,
        han_lo_in_word_joiner,
    );
    // v3.5.9 B-4 (Codex pre-impl BLOCK #2 close): the walker
    // greedy-longest OOV synth builds `roman` from the
    // mode-aware shadow — POJ mode preserves POJ ASCII per B-2,
    // so a hanji-absent synth candidate would otherwise key
    // `user_frequency.db` as POJ ASCII (`chiah goa`) and split
    // from the same word's TL-mode commit key (`tsiah gua`).
    // `canonical_tl_form` folds POJ-mode synth roman to TL so
    // the freq key is mode-invariant; `roman` itself stays in
    // its native form so the downstream `recase_tl_as_poj_display`
    // pass renders correctly (POJ-mode roundtrip via
    // `tl_display_to_poj_display`). §9 #2 user-history contract
    // is now satisfied across all three candidate paths:
    // `dict.bin` (record.tl is canonical TL), custom dict (this
    // change to `custom_entry_to_candidate`), and walker synth
    // (this site).
    // R2: fold the synth roman to canonical TL ONCE here — this is the
    // single point that knows the synth's fold rule. Reused for the
    // hanji-absent `display_text` fallback AND carried on `WalkerSlot0`
    // as the `(hanji, canonical-TL)` identity sidechannel, so the seam
    // (`assemble_candidates`) reads it instead of re-folding `slot0.roman`.
    // The fold drops the per-edge recase: a pick counted under `Kóng` would
    // rank nothing typed `kong`.
    // Under TPS that fold is the identity, so the words bring their own reading:
    // a custom word saved in POJ counts as its TL, and a dictionary word keeps
    // the TL its own row counts under (`hùi`, which the fold would move).
    let canonical_tl = if mode == phonetics::InputMode::Tps {
        path.choices
            .iter()
            .zip(&parts)
            .map(|(choice, part)| {
                if choice.canonical_tl.is_empty() {
                    phonetics::api::canonical_tl_form(part, mode)
                } else {
                    choice.canonical_tl.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        phonetics::api::canonical_tl_form(
            &space_joined,
            phonetics::api::stored_roman_mode(&space_joined, mode),
        )
    };
    // The identity, joined from each edge's own (`EdgeChoice::display_text`):
    // the stored Hanji, the canonical TL of a romanization word — so a
    // sentence holding one is the same word under TL and POJ input. A
    // synthesized OOV edge falls back to its folded roman.
    let display_text = if hanji_spelled {
        let mut out = String::new();
        for (choice, part) in path.choices.iter().zip(&parts) {
            let piece = match (&choice.hanji, choice.display_text.is_empty()) {
                (_, false) => choice.display_text.clone(),
                (Some(hanji), true) => hanji.clone(),
                (None, true) if !choice.canonical_tl.is_empty() => choice.canonical_tl.clone(),
                (None, true) => phonetics::api::canonical_tl_form(
                    part,
                    phonetics::api::stored_roman_mode(part, mode),
                ),
            };
            push_sentence_piece(&mut out, &piece);
        }
        out
    } else {
        canonical_tl.clone()
    };
    // R5 pair-key (#7): walker synth keyed by (display_text,
    // canonical_tl); `get` returns the neutral default on a miss.
    // Normalize `--` on pure-Hanji words so custom `--` entries share
    // frequency counts with plain Hanji rows.
    let lookup_key = phonetics::api::learning_hanji_key(&display_text);
    let user_weight = freq_map.get(&lookup_key, &canonical_tl).user_weight(now_ms);
    WalkerSlot0 {
        consumed_span,
        syllable_count,
        display_text,
        roman,
        hanji,
        canonical_tl,
        user_weight,
        coverage_kind: COVERAGE_KIND_FULL,
        // v3.5.8 S6 (Codex pre-impl S6 Q4): provenance truth — a
        // synthesized full-buffer path containing ≥1 custom edge is
        // custom-influenced. Informational at slot 0 (explicit
        // prepend, not sorted; the seam dedupe keys on
        // `(roman,hanji,consumed_span)` not `is_custom`), but a
        // truthful flag keeps future ranking/dedupe changes sound.
        is_custom: path.choices.iter().any(|c| c.is_custom),
        edge_count: path.edges.len(),
    }
}

/// Two words in romanization meeting in the sentence's Hanji keep a word
/// space between them (`我kap i食`), as the nailed commit spaces them
/// (`nailed::has_word_space_boundary_with_han_lo`); a romanized word beside Hanji, or
/// one opening with the neutral-tone mark (`tsia̍h--ah`), is written against
/// it (`我kap`).
fn push_romanized_word_space(out: &mut String, piece: &str) {
    if crate::commit_text::spaces_romanized_words(out, piece) {
        out.push(' ');
    }
}

/// Each path edge's romanization recased to what was typed for its own byte
/// span (#288: per edge, so `hitTUI` keeps segment 2 upper) — the pieces
/// slot 0 and the explain view read.
pub(crate) fn edge_romans(
    raw: &str,
    shadow_to_raw_end: &[usize],
    path: &crate::lattice::BestPath,
    mode: phonetics::InputMode,
) -> Vec<String> {
    path.edges
        .iter()
        .zip(path.choices.iter())
        .map(|(&(s, e), c)| {
            match shadow_to_raw_end
                .get(s)
                .zip(shadow_to_raw_end.get(e))
                .and_then(|(&start, &end)| raw.get(start..end))
            {
                Some(seg) if mode == phonetics::InputMode::Sh => {
                    if c.dict_hit {
                        recase_sh_roman(&c.roman, &c.canonical_tl, seg)
                    } else {
                        phonetics::decode_sh_buffer(
                            seg,
                            false,
                            phonetics::case_transform::NasalMarkerCaseMode::FollowPreviousLetter,
                        )
                    }
                }
                Some(seg) => recase_roman(&c.roman, seg),
                None => c.roman.clone(),
            }
        })
        .collect()
}

/// Whether the walker path spells Hanji: a dictionary word on it (its edges
/// are the words, [`SynthWords::Edges`]), one Hanji
/// word at least, and every hanji-less edge a dictionary word — a roman-only
/// dictionary word stands in romanization (Han-Lo mixed); an
/// OOV edge leaves the whole path to the romanization.
fn spells_hanji(path: &crate::lattice::BestPath, edges: bool) -> bool {
    edges
        && path.choices.iter().any(|c| c.hanji.is_some())
        && path.choices.iter().all(|c| c.hanji.is_some() || c.dict_hit)
}

/// The whole-sentence row's shown Hanji for a walker `path` whose edges
/// read `parts` (each edge's recased romanization), or `None` when the path
/// does not spell Hanji ([`spells_hanji`]). The single builder the slot-0 row
/// and the Ranking Engine Lab's segmentation share, so the inspector finds
/// the row by the very string it shows.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sentence_hanji(
    path: &crate::lattice::BestPath,
    parts: &[String],
    raw: &str,
    continuous_keys: &crate::shadow::ContinuousKeys,
    mode: phonetics::InputMode,
    renders_poj: bool,
    khinsiann_in_hanji: bool,
    edges: bool,
    prev_in_neutral: bool,
    at_buffer_start: bool,
    han_lo_auto_space: bool,
    allow_roman_digit: bool,
    han_lo_in_word_joiner: Option<&str>,
) -> Option<String> {
    let shadow_to_raw_end = &continuous_keys.shadow_to_raw_end;
    let raw_leading_run = if at_buffer_start {
        crate::nailed::typed_separator_run(raw)
    } else {
        ""
    };
    let edge_piece =
        |s: usize, e: usize, choice: &crate::lattice::EdgeChoice, part: &str| -> String {
            match (&choice.hanji, mode) {
                (Some(hanji), _) => hanji.clone(),
                // The typed Bopomofo, what the layout's roman-only cell shows.
                (None, phonetics::InputMode::Tps) => raw
                    .get(shadow_to_raw_end[s]..shadow_to_raw_end[e])
                    .unwrap_or(part)
                    .to_owned(),
                (None, _) if renders_poj => recase_tl_as_poj_display(part),
                (None, _) => part.to_owned(),
            }
        };
    // The shown Hanji (`render_hanji_display_with_leading`); the row's
    // `display_text` keeps the stored spellings. A custom edge's Hanji stays
    // as the user saved it.
    spells_hanji(path, edges).then(|| {
        let mut out = String::new();
        let mut in_neutral = khinsiann_in_hanji && prev_in_neutral;
        for (edge_idx, ((&(s, e), choice), part)) in
            path.edges.iter().zip(&path.choices).zip(parts).enumerate()
        {
            // The `-` run typed in front of this edge (including edge 0 so a
            // pending tail opening with `--` / `-` matches `apply_hanji_display`).
            let (typed_run, roman_leading) = edge_typed_run_and_leading(
                continuous_keys,
                s,
                edge_idx,
                in_neutral,
                at_buffer_start,
            );
            let leading = if khinsiann_in_hanji {
                roman_leading
            } else {
                phonetics::api::LeadingKhinsiann::None
            };
            let options = phonetics::api::HanjiDisplayOptions {
                khinsiann: khinsiann_in_hanji,
                poj_roman: shows_poj_roman_in_hanji(renders_poj, choice.is_custom),
                han_lo_in_word_joiner,
            };
            let piece = match &choice.hanji {
                Some(h) if options.is_active() => {
                    phonetics::api::render_hanji_display_with_leading(
                        h,
                        &choice.canonical_tl,
                        leading,
                        options,
                    )
                }
                Some(h) => std::borrow::Cow::Borrowed(h.as_str()),
                None => std::borrow::Cow::Owned(edge_piece(s, e, choice, part)),
            };
            let piece = if edge_idx == 0
                && !raw_leading_run.is_empty()
                && typed_run > 0
                && choice.hanji.is_some()
            {
                match phonetics::api::apply_leading_literal_hyphens(&piece, raw_leading_run) {
                    std::borrow::Cow::Owned(prefixed) => std::borrow::Cow::Owned(prefixed),
                    std::borrow::Cow::Borrowed(_) => piece,
                }
            } else {
                piece
            };
            // A Han-Lo edge's Taigi romanized words (a learned Hàn-Lô lām
            // phrase, `啥mih`) in the case typed for the edge, as a
            // romanization edge's `part` already is; a custom edge's Hanji
            // stays as saved.
            let piece = match (
                &choice.hanji,
                shadow_to_raw_end.get(s).zip(shadow_to_raw_end.get(e)),
            ) {
                (Some(_), Some((&start, &end))) => {
                    let seg = raw.get(start..end).unwrap_or("");
                    match recase_hanji(&piece, seg, choice.is_custom) {
                        std::borrow::Cow::Owned(raised) => std::borrow::Cow::Owned(raised),
                        std::borrow::Cow::Borrowed(_) => piece,
                    }
                }
                _ => piece,
            };
            let is_alnum_word_boundary = !out.is_empty()
                && !out.ends_with('-')
                && !piece.starts_with(['-', '·'])
                && ((han_lo_auto_space
                    && phonetics::api::is_han_lo_alphanumeric_boundary(&out, &piece))
                    || (allow_roman_digit
                        && crate::commit_text::is_roman_digit_word_boundary(&out, &piece)));
            if choice.hanji.is_some() && leading != phonetics::api::LeadingKhinsiann::None {
                if out.ends_with('-') && piece.starts_with('-') {
                    out.push_str(piece.trim_start_matches('-'));
                } else {
                    out.push_str(&piece);
                }
            } else if edge_idx > 0 && khinsiann_in_hanji && typed_run >= 2 {
                phonetics::api::push_hanji_with_interword_khinsiann(&mut out, &piece, true);
            } else if edge_idx > 0
                && typed_run > 0
                && (crate::commit_text::starts_with_romanization(&piece)
                    || (phonetics::api::starts_with_ascii_digit(&piece) && is_alnum_word_boundary))
                && !piece.starts_with('-')
                && !out.ends_with('-')
            {
                // A `-` / `--` the user typed in front of a romanized word (or a
                // digit word on a spaced boundary) stays, as the nailed commit
                // keeps it (`我tsia̍h--lâi`, `打-110`, `phah-110`).
                out.extend(std::iter::repeat_n('-', typed_run));
                out.push_str(&piece);
            } else if edge_idx == 0
                && !raw_leading_run.is_empty()
                && typed_run > 0
                && choice.hanji.is_none()
                && !piece.starts_with('-')
            {
                out.push_str(raw_leading_run);
                out.push_str(&piece);
            } else if is_alnum_word_boundary {
                // D7 Rule 2: cross-word Hanji↔Alnum (when Han-Lo ON) and
                // non-TPS Roman↔Digit edge joins always use ' '.
                out.push(' ');
                out.push_str(&piece);
            } else {
                push_sentence_piece(&mut out, &piece);
            }
            in_neutral = khinsiann_in_hanji
                && phonetics::api::ends_in_khinsiann(&choice.canonical_tl, leading);
        }
        out
    })
}

/// The typed hyphen run in front of `edge_start` and the neutral-tone
/// entry context it induces given `in_neutral` from preceding words.
pub(crate) fn edge_typed_run_and_leading(
    continuous_keys: &crate::shadow::ContinuousKeys,
    edge_start: usize,
    edge_idx: usize,
    in_neutral: bool,
    at_buffer_start: bool,
) -> (usize, phonetics::api::LeadingKhinsiann) {
    let typed_run = continuous_keys
        .hyphen_runs
        .iter()
        .find(|&&(b, _)| b == edge_start)
        .map_or(0, |&(_, run)| run);
    let leading = if typed_run >= 2 {
        phonetics::api::LeadingKhinsiann::DoubleDash
    } else if typed_run == 1 && in_neutral && (!at_buffer_start || edge_idx > 0) {
        phonetics::api::LeadingKhinsiann::ContinueHyphen
    } else {
        phonetics::api::LeadingKhinsiann::None
    };
    (typed_run, leading)
}

/// Multi-edge walker romanization with internal dictionary word spaces replaced
/// by `-` on each edge entered in neutral tone (`--` or a continuing `-`),
/// regardless of `khinsiann_in_hanji`. Untyped boundaries between words remain
/// spaced; `canonical_tl` stays untouched. Returns `None` when nothing changed
/// or when `cut` does not use dictionary edges.
pub(super) fn sentence_roman_with_khinsiann_spaces(
    raw: &str,
    continuous_keys: &crate::shadow::ContinuousKeys,
    cut: &SynthCut,
    mode: phonetics::InputMode,
    prev_in_neutral: bool,
    at_buffer_start: bool,
) -> Option<String> {
    if !matches!(cut.words, SynthWords::Edges) {
        return None;
    }
    let mut parts = edge_romans(raw, &continuous_keys.shadow_to_raw_end, &cut.path, mode);
    let mut in_neutral = prev_in_neutral;
    let mut changed = false;
    for (edge_idx, ((&(start, _), choice), part)) in cut
        .path
        .edges
        .iter()
        .zip(&cut.path.choices)
        .zip(&mut parts)
        .enumerate()
    {
        let (_, leading) = edge_typed_run_and_leading(
            continuous_keys,
            start,
            edge_idx,
            in_neutral,
            at_buffer_start,
        );
        if leading != phonetics::api::LeadingKhinsiann::None
            && !choice.canonical_tl.starts_with("--")
            && !part.starts_with("--")
        {
            if let std::borrow::Cow::Owned(hyphenated) =
                phonetics::api::hyphenate_roman_spaces(part)
            {
                *part = hyphenated;
                changed = true;
            }
        }
        in_neutral = phonetics::api::ends_in_khinsiann(&choice.canonical_tl, leading);
    }
    changed.then(|| join_attaching_neutral_pieces(&parts))
}

/// The sentence's romanization: its pieces joined by the §10.2 word space,
/// except in front of a piece opening with the neutral-tone mark (`--ah`,
/// `·ah`), which is written against the syllable before it.
fn join_attaching_neutral_pieces(parts: &[String]) -> String {
    let mut out = String::new();
    for part in parts {
        if !out.is_empty() && !part.starts_with(['-', '·']) {
            out.push(' ');
        }
        out.push_str(part);
    }
    out
}

/// Appends one edge's piece to the sentence's Hanji, spaced by
/// [`push_romanized_word_space`].
fn push_sentence_piece(out: &mut String, piece: &str) {
    push_romanized_word_space(out, piece);
    out.push_str(piece);
}

#[cfg(test)]
mod tests {
    use super::*;

    // (Codex post-impl S2 P1 regression). Production runs
    // `canonicalize_poj_shadow` then `build_hyphen_shadow`; for the
    // pure-ASCII inputs here canonicalize is identity (see the
    // matching `canonicalize_poj_shadow_pure_ascii_is_identity_fast_path`
    // case in `composing::shadow`'s test module), so
    // `crate::shadow::build_hyphen_shadow(raw)` yields the same
    // `shadow_to_raw_end` the walker path computes.

    #[test]
    fn synth_consumed_span_trailing_hyphen_suppresses_synth() {
        use crate::shadow::build_hyphen_shadow;
        // `tai-` / `tai-bak-`: the trailing `-` stays in the pending
        // raw buffer (S1 contract) so the shadow is short of raw_len —
        // the full-buffer synth MUST be suppressed (returns None)
        // rather than mis-commit / drop the pending `-`.
        for raw in ["tai-", "tai-bak-"] {
            let (shadow, map) = build_hyphen_shadow(raw);
            assert!(
                synth_consumed_span(&map, shadow.len(), raw.len() as u32).is_none(),
                "trailing-hyphen {raw:?} must suppress slot-0 synth"
            );
        }
    }

    #[test]
    fn synth_consumed_span_full_coverage_emits_zero_to_raw_len() {
        use crate::shadow::build_hyphen_shadow;
        // No trailing hyphen → shadow maps to the whole raw buffer.
        // Leading (`-tai`) and internal (`tai-bak`) hyphens fold INTO
        // the consumed prefix, so those still get a `(0, raw_len)`
        // full-buffer synth.
        for raw in ["taibak", "tai-bak", "-tai"] {
            let (shadow, map) = build_hyphen_shadow(raw);
            assert_eq!(
                synth_consumed_span(&map, shadow.len(), raw.len() as u32),
                Some((0, raw.len() as u32)),
                "{raw:?} fully covered → (0, raw_len) synth"
            );
        }
    }
}
