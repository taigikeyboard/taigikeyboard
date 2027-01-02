//! Nailed segments and the Model B composing-buffer join: the nailed prefix,
//! the learned reading and the combined preedit display.

use lexicon::dictionary_reader::Filter;
use lexicon::{
    compound_hanji_exists, reading_is_dictionary_word as dictionary_reads,
    EngineHandle as LexiconHandle,
};
use protos::engine::AppConfig;

/// One **nailed** segment inside `Phase::Continuous`. "Nailed" means the
/// user accepted a candidate for this part of the buffer, but — under
/// Model B (`docs/engine/continuous-commit-and-display.md` §10) — it is **NOT**
/// yet written to the host document; it lives inside the active marked /
/// composing region until a hard finalize. `raw_span` records the byte
/// offsets in the original raw input the user typed (start = end of the
/// previous segment, end = start + raw_text.len()). `syllable_count` lets
/// span-local fetch distinguish e.g. `tsua` → 紙(1) vs 珠仔(2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NailedSegment {
    /// Formatted for the current display mode (swap / TPS / both-scripts); a hard finalize writes
    /// the whole region at once.
    pub display_text: String,
    /// Canonical dictionary key (`hanji.unwrap_or(roman)`). The backspace-pop NextWord
    /// last-selected fix reads this so association learning stays display-mode independent
    /// (v3.5.8 Phase 9 Bug 1, Option A). Equals `display_text` when not swapped.
    pub canonical_text: String,
    /// Raw input slice typed for this nailed segment.
    pub raw_text: String,
    /// v3.6.1 R2 — canonical TL romanization of the committed candidate
    /// (the chosen `CandidateMessage.canonical_tl`). The NextWord
    /// `WordSelected` `roman` (terminal or `preceding`) is built from
    /// this (so the learned `prev_tl` / `next_tl` matches a normal
    /// candidate commit), falling back to `raw_text` when empty (a picked
    /// candidate with no canonical TL: TPS-OOV, hanji-absent). Kept SEPARATE from `raw_text`,
    /// which stays the authority for span / unnail mechanics (Codex
    /// pre-impl 2026-06-03 SHOULD).
    pub association_tl: String,
    /// Learned phrases (§50) — the chosen `CandidateMessage.hanji`, present
    /// only when the platform picked a hanji-bearing candidate (any output
    /// script). `None` for a hanji-less pick; the final
    /// commit learns the composition only when every nailed segment has one.
    pub hanji: Option<String>,
    /// Byte offsets `(start, end)` in the original raw buffer for this segment.
    pub raw_span: (usize, usize),
    /// Number of syllables represented by this nailed segment.
    pub syllable_count: u8,
    /// Whether the user picked this segment from the list. A Hanji conversion's
    /// pick nails the words before it as shown (`roadmap` H4), not picked: such
    /// a segment records no usage, keeps the composition from teaching a §50
    /// phrase, and is never one end of a next-word pair (B4, H7).
    pub is_picked: bool,
    /// Whether this segment was picked while `AppConfig.learning_paused` was
    /// true (§66). Keeps a composition that finishes after resuming from
    /// teaching a §50 phrase or linking this segment into any next-word pair.
    pub picked_while_paused: bool,
}

impl NailedSegment {
    /// The segment as a context word — `(canonical text, association roman)`,
    /// the identity a final commit's `preceding` carries — or `None` for one
    /// with no word identity: nailed as shown without a canonical TL (glyphs,
    /// a reading the dictionary has no word for).
    pub(crate) fn context_word(&self) -> Option<(String, String)> {
        (self.is_picked || !self.association_tl.is_empty()).then(|| {
            (
                self.canonical_text.clone(),
                crate::transition::association_roman(&self.association_tl, &self.raw_text),
            )
        })
    }
}

use crate::commit_text::{ends_in_romanization, is_pure_romanization, starts_with_romanization};

/// Word-boundary separator policy for the Model B continuous composing buffer
/// (`docs/engine/continuous-commit-and-display.md` §10.2).
///
/// Adjacent rendered pieces take one ASCII space when both sides carry
/// romanization at their meeting edge (`iáu` + `leh` → `iáu leh`, `啥mih` +
/// `tāi-tsì` → `啥mih tāi-tsì`, `iáu` + `m̄好` → `iáu m̄好`), when
/// `output_both_scripts` annotates every pick in brackets (`hit (彼)` +
/// `tui (隻)`, `彼 (hit)` + `隻 (tui)`), when `allow_roman_digit` is true
/// (non-TPS) across a Latin↔ASCII-digit word boundary (`phah` + `110`,
/// `110` + `tiān-uē`, `角1` + `tsînn`), or when `han_lo_auto_space` is on
/// across a Hanji↔alphanumeric boundary (`打` + `110`, `110` + `電話`,
/// `角1` + `錢`). Pure Hanji and Bopomofo join with no automatic space.
pub(crate) fn has_word_space_boundary_with_han_lo(
    left: &str,
    right: &str,
    output_both_scripts: bool,
    han_lo_auto_space: bool,
    allow_roman_digit: bool,
) -> bool {
    output_both_scripts
        || (ends_in_romanization(left) && starts_with_romanization(right))
        || (allow_roman_digit && crate::commit_text::is_roman_digit_word_boundary(left, right))
        || (han_lo_auto_space && phonetics::api::is_han_lo_alphanumeric_boundary(left, right))
}

/// Pure `Σ text.of(nailed[i])` join (the display, or the learned TL),
/// parameterized by `output_both_scripts` and an `is_compound` oracle.
/// **Single source of truth** for the nailed-prefix concatenation; do not
/// re-inline this loop.
///
/// Inter-segment boundary policy:
/// - boundary after a hyphen-continuation segment (`tai-`, `s` ends
///   with `-`): emit **nothing** and skip the compound check for the
///   segment that follows (the same trailing-`-` rule as the
///   engine's `commit_text::should_append_space`);
/// - else, find the **longest run** `[j, j+n)` (`n >= 2`) starting at
///   the current position such that every member is an eligible single-syllable
///   romanization segment AND `is_compound(Σ canonical_text, Σ association_tl, n)`
///   is true (#772: the same Hanji and reading, from a source the user has on).
///   If found, emit `joiner` (`-`, or the Syllable Separator's `""` / `" "`)
///   between run members;
/// - otherwise advance one segment and emit a single space when the neighboring
///   rendered pieces form a roman word boundary ([`has_word_space_boundary_with_han_lo`]),
///   or preserve an explicit user-typed `-` / `--` continuation before a
///   romanized segment (`講` + `--leh` → `講--leh`), or emit nothing across
///   Hanji / Bopomofo / script-transition boundaries.
///
/// Anti-overgluing (overlapping bigrams `AB` + `BC` without trigram
/// `ABC` → `A-B C`, not `A-B-C`) is a natural consequence of
/// leftmost longest-match; the unit tests below pin the matrix.
///
/// A `-` run the user typed before a romanized segment (it folds into that
/// segment's `raw_text`) overrides either boundary's output — the word
/// space and the compound joiner alike — while the compound grouping stays
/// (`tng--lai` → 轉 + 來 → `tńg--lâi`). Full contract:
/// `docs/architecture/behavioral-invariants.md` §51.
///
/// The compound hyphen and boundary space are never stored in
/// `NailedSegment.display_text` — they are derived fresh on every render from
/// the segments' own fields and the request's `AppConfig`; `raw_text` keeps
/// the user's typed characters as the authority for backspace-pop.
#[cfg(test)]
fn nailed_prefix_with_oracle(
    nailed: &[NailedSegment],
    text: SegmentText,
    output_both_scripts: bool,
    syllable_joiner: Option<&str>,
    is_compound: impl Fn(&str, &str, u8) -> bool,
) -> String {
    nailed_join_with_oracle(
        nailed,
        text,
        output_both_scripts,
        false,
        false,
        true,
        syllable_joiner,
        is_compound,
    )
}

#[allow(clippy::too_many_arguments)]
fn nailed_join_with_oracle(
    nailed: &[NailedSegment],
    text: SegmentText,
    output_both_scripts: bool,
    khinsiann_in_hanji: bool,
    han_lo_auto_space: bool,
    allow_roman_digit: bool,
    syllable_joiner: Option<&str>,
    is_compound: impl Fn(&str, &str, u8) -> bool,
) -> String {
    // Syllable Separator: the engine-synthesised compound joiner is the one
    // hyphen in this render that no user typed and no platform committed, so
    // it is the one the setting owns here. Segment text arrives already
    // rendered.
    let joiner = syllable_joiner.unwrap_or("-");
    let mut s = String::new();
    let mut j = 0;
    let mut in_neutral = false;
    while j < nailed.len() {
        let prev_hyphen = s.ends_with('-');
        let run_len = if prev_hyphen {
            1
        } else {
            longest_compound_run(&nailed[j..], text, &is_compound)
        };

        let leading_khinsiann = if j > 0 && !prev_hyphen {
            push_inter_segment_boundary(
                &mut s,
                text.of(&nailed[j - 1]),
                &nailed[j],
                text,
                output_both_scripts,
                khinsiann_in_hanji,
                han_lo_auto_space,
                allow_roman_digit,
                in_neutral,
                syllable_joiner,
            )
        } else {
            phonetics::api::LeadingKhinsiann::None
        };
        for k in 0..run_len {
            let seg = &nailed[j + k];
            let seg_leading = typed_leading_khinsiann(&seg.raw_text, in_neutral, j + k > 0);
            let piece = if text == SegmentText::AssociationTl
                && seg_leading != phonetics::api::LeadingKhinsiann::None
                && !seg.association_tl.starts_with("--")
            {
                phonetics::api::hyphenate_roman_spaces(&seg.association_tl)
            } else {
                std::borrow::Cow::Borrowed(text.of(seg))
            };
            if k > 0 {
                push_boundary(&mut s, seg, text, joiner, syllable_joiner);
                s.push_str(&piece);
            } else if leading_khinsiann != phonetics::api::LeadingKhinsiann::None {
                let rendered = phonetics::api::render_hanji_khinsiann_with_leading(
                    text.of(seg),
                    &seg.association_tl,
                    true,
                    leading_khinsiann,
                );
                s.push_str(&rendered);
            } else {
                if j == 0
                    && text == SegmentText::AssociationTl
                    && typed_separator_run(&seg.raw_text).len() >= 2
                    && !seg.association_tl.starts_with('-')
                {
                    s.push_str("--");
                }
                s.push_str(&piece);
            }
            in_neutral = phonetics::api::ends_in_khinsiann(&seg.association_tl, seg_leading);
        }
        j += run_len;
    }
    s
}

/// Emit the word-level separator between `prev_rendered` and `next`, returning
/// the [`phonetics::api::LeadingKhinsiann`] context when the caller should
/// render an inter-word Hanji `--` / `-` before `next`. `prev_rendered` is the
/// previous segment itself (the last compound member), rather than the tail of
/// the accumulated string.
#[allow(clippy::too_many_arguments)]
fn push_inter_segment_boundary(
    s: &mut String,
    prev_rendered: &str,
    next: &NailedSegment,
    text: SegmentText,
    output_both_scripts: bool,
    khinsiann_in_hanji: bool,
    han_lo_auto_space: bool,
    allow_roman_digit: bool,
    prev_in_neutral: bool,
    syllable_joiner: Option<&str>,
) -> phonetics::api::LeadingKhinsiann {
    let next_rendered = text.of(next);
    let word_space = match text {
        SegmentText::Display => {
            let han_lo_boundary = han_lo_auto_space
                && (typed_separator_run(&next.raw_text).is_empty()
                    || phonetics::api::leading_script(next_rendered)
                        != phonetics::api::BoundaryScript::Hanji);
            has_word_space_boundary_with_han_lo(
                prev_rendered,
                next_rendered,
                output_both_scripts,
                han_lo_boundary,
                allow_roman_digit,
            )
        }
        SegmentText::AssociationTl => true,
    };
    if word_space {
        push_boundary(s, next, text, " ", syllable_joiner);
        return phonetics::api::LeadingKhinsiann::None;
    }
    let run = typed_separator_run(&next.raw_text);
    if !run.is_empty() && starts_with_romanization(next_rendered) {
        // An explicit `-` / `--` continuation before romanization after Hanji
        // (`講` + `--leh` → `講--leh`, `講·leh` under None, `講 ·leh` under
        // Space with Han-Lo auto-space per D11).
        let joiner = if han_lo_auto_space {
            syllable_joiner
        } else {
            syllable_joiner.map(|_| "")
        };
        push_boundary(s, next, text, "", joiner);
        phonetics::api::LeadingKhinsiann::None
    } else if han_lo_auto_space
        && syllable_joiner == Some(" ")
        && phonetics::api::opens_with_neutral_mark(next_rendered)
        && phonetics::api::trailing_script(prev_rendered) == phonetics::api::BoundaryScript::Hanji
    {
        s.push(' ');
        phonetics::api::LeadingKhinsiann::None
    } else if khinsiann_in_hanji && text == SegmentText::Display {
        typed_leading_khinsiann(&next.raw_text, prev_in_neutral, true)
    } else {
        phonetics::api::LeadingKhinsiann::None
    }
}

/// The boundary in front of `next` (§51). A rendering that opens with
/// `-` / `·` (or, under TPS, `˙`) is a dictionary khinsiann piece or a §34
/// literal carrying its own separator, typed or not (`hoah` → hó + `--ah` →
/// `hó--ah`), so neither the default boundary nor a typed run adds to it —
/// except the Space joiner in front of a rendered `·`, which separates
/// syllables, not marks the neutral tone (`hōo ·guá`).
fn push_boundary(
    s: &mut String,
    next: &NailedSegment,
    text: SegmentText,
    default: &str,
    syllable_joiner: Option<&str>,
) {
    let run = typed_separator_run(&next.raw_text);
    let rendered = text.of(next);
    let opens_with_dot = phonetics::api::opens_with_neutral_mark(rendered);
    // An untyped self-separated piece attaches only to a romanization syllable
    // (`hó--ah`); after anything else — the `)` of a bracketed pair
    // (`hó (好) --ah (矣)`) — the default boundary stays.
    let attaches = (rendered.starts_with('-') || opens_with_dot) && ends_in_romanization(s);
    if run.is_empty() && !attaches {
        s.push_str(default);
        return;
    }
    if rendered.starts_with('-') {
        return;
    }
    // `syllable_joiner`: `None` = the Hyphen setting (write the run as typed);
    // `Some` = the Space / None joiner (`AppConfig::rendered_syllable_joiner`).
    // A rendered `·guá` piece (or, under TPS, `˙ㄚㆷ`) already carries its
    // neutral-tone dot, so it takes the joiner alone — the half of
    // `phonetics::api::syllable_joiner_display`'s rule that a piece rendered
    // on its own cannot see.
    match syllable_joiner {
        None if opens_with_dot => {}
        None => s.push_str(run),
        Some(joiner) => {
            let run_len = if opens_with_dot { 0 } else { run.len() };
            phonetics::api::push_syllable_joiner_run(s, run_len, joiner);
        }
    }
}

/// The ASCII `-` run a raw segment opens with (`--lai` → `--`).
pub(crate) fn typed_separator_run(raw_text: &str) -> &str {
    let n = raw_text.bytes().take_while(|&b| b == b'-').count();
    &raw_text[..n]
}

/// Neutral-tone continuation context entering a segment whose raw slice is
/// `raw_text`, given whether the preceding segment ended inside an open
/// neutral-tone span (`prev_in_neutral`).
pub(crate) fn typed_leading_khinsiann(
    raw_text: &str,
    prev_in_neutral: bool,
    allow_continue_hyphen: bool,
) -> phonetics::api::LeadingKhinsiann {
    let run = typed_separator_run(raw_text).len();
    if run >= 2 {
        phonetics::api::LeadingKhinsiann::DoubleDash
    } else if allow_continue_hyphen && run == 1 && prev_in_neutral {
        phonetics::api::LeadingKhinsiann::ContinueHyphen
    } else {
        phonetics::api::LeadingKhinsiann::None
    }
}

/// Whether the last segment of `nailed` ended inside an open neutral-tone
/// span (prepended words stay open; non-prepended words reset on a word space
/// after their last `--`).
pub(crate) fn nailed_ends_in_khinsiann(nailed: &[NailedSegment]) -> bool {
    let mut in_neutral = false;
    for (idx, seg) in nailed.iter().enumerate() {
        let leading = typed_leading_khinsiann(&seg.raw_text, in_neutral, idx > 0);
        in_neutral = phonetics::api::ends_in_khinsiann(&seg.association_tl, leading);
    }
    in_neutral
}

/// Upper bound on the longest-match compound scan. Matches the
/// dictionary builder cap `MAX_SYLLABLES = 4` at
/// `dictionary/build/dictionary_records.py:43` — records with more
/// syllables are dropped at build time, so probing the FST for `n > 4`
/// is wasted work. The cap also keeps the `n as u8` proto cast safely
/// inside `u8` for any nail-history length (the dispatch-layer
/// `clamp_syllable_count` already saturates platform input at `u8`).
const MAX_COMPOUND_RUN: usize = 4;

/// Whether `seg` can participate in an automatic dictionary compound run:
/// single-syllable, no user-typed trailing `-` continuation (`tai-`), and
/// pure romanization when rendering display text (so roman picks like `tsa` +
/// `bóo` compound under Hanji-first too, while Hanji `查` + `某`, mixed
/// `查` + `bóo`, and bracketed `查 (tsa)` never get hyphenated).
fn is_compound_member(seg: &NailedSegment, text: SegmentText) -> bool {
    let rendered = text.of(seg);
    seg.syllable_count == 1
        && !rendered.ends_with('-')
        && match text {
            SegmentText::Display => is_pure_romanization(rendered),
            SegmentText::AssociationTl => true,
        }
}

/// Largest `n` in `2..=MAX_COMPOUND_RUN` such that `segs[..n]` are all
/// eligible single-syllable romanization segments ([`is_compound_member`]) AND
/// `is_compound(Σ canonical_text, Σ association_tl, n)` is true — the
/// run's Hanji and its picked reading (a segment without a reading leaves
/// the run's reading short, so it matches no record). Returns `1` when no
/// run qualifies (caller treats it as "advance one segment, normal
/// boundary").
///
/// Builds the full eligible-segment concatenations once, then truncates
/// from the right per iteration — O(max_n) string ops instead of
/// rebuilding each attempt.
fn longest_compound_run<F: Fn(&str, &str, u8) -> bool>(
    segs: &[NailedSegment],
    text: SegmentText,
    is_compound: &F,
) -> usize {
    let max_n = segs
        .iter()
        .take(MAX_COMPOUND_RUN)
        .take_while(|s| is_compound_member(s, text))
        .count();
    if max_n < 2 {
        return 1;
    }
    let mut hanji = String::new();
    let mut reading = String::new();
    for s in &segs[..max_n] {
        hanji.push_str(&s.canonical_text);
        reading.push_str(&s.association_tl);
    }
    for n in (2..=max_n).rev() {
        if is_compound(&hanji, &reading, n as u8) {
            return n;
        }
        if n > 2 {
            let last = &segs[n - 1];
            hanji.truncate(hanji.len() - last.canonical_text.len());
            reading.truncate(reading.len() - last.association_tl.len());
        }
    }
    1
}

/// `Σ nailed[i].display_text` joined with the §10.2 word-boundary
/// separator (see [`has_word_space_boundary_with_han_lo`]), with a contiguous run of
/// single-syllable romanization segments that reconstructs a **known
/// n-syllable dictionary compound** joined by internal hyphens instead
/// (紅尾冬 → `Âng-bóe-tang`, 查某 → `tsa-bóo`). v3.5.9 extends the
/// v3.5.8 §10.2 Option A bigram-only oracle to longest-match `n >= 2`.
///
/// One lexicon lock for the whole join (Codex pre-impl R2 2026-05-18).
/// Cheap pre-gate first: a compound hyphen can only fire when there is at
/// least one adjacent eligible single-syllable romanization pair — pure Hanji
/// and TPS compositions never touch the lexicon. When no dictionary is
/// installed (`with_state` → `Err`, e.g. unit tests) the join degrades to the
/// pure boundary-space join.
pub(crate) fn nailed_prefix(nailed: &[NailedSegment], config: &AppConfig) -> String {
    nailed_join(nailed, SegmentText::Display, config)
}

/// Learned phrases (§50) — the canonical TL a composition of nailed
/// picks learns: the segments' `association_tl` under the same word
/// boundaries the roman commit renders ([`nailed_prefix_with_oracle`]),
/// whatever the display settings — a dictionary compound run joins with
/// `-`, other words with a space, a typed `-` run overrides. 做 + 進 +
/// 出 + 口 learns `tsò tsìn-tshut-kháu`, never `tsò-tsìn-tshut-kháu`
/// (USER 2026-09-23: 做 and 進出口 are two words). The compound runs come
/// from the same source-filtered oracle as the render (#772), so a phrase
/// learns the separators the preedit showed.
pub(crate) fn learned_reading(nailed: &[NailedSegment], config: &AppConfig) -> String {
    nailed_join(nailed, SegmentText::AssociationTl, config)
}

/// Whether `reading` (a picked romanization's canonical TL) is the reading of
/// a dictionary word under the user's source switches — what a Hàn-Lô lām
/// learned phrase (§50) asks of each of its romanized pieces. `false` without
/// an installed dictionary.
pub(crate) fn reading_is_dictionary_word(reading: &str, config: &AppConfig) -> bool {
    let Some(key) = crate::shadow::custom_toneless_key(reading, phonetics::InputMode::Tl) else {
        return false;
    };
    let filter = Filter::from_enabled_bitmask(crate::requests::source_filter_bitmask(config));
    LexiconHandle::with_state(|state| {
        Ok(
            match (state.prefix_index.as_ref(), state.dictionary.as_ref()) {
                (Some(prefix), Some(dict)) => {
                    dictionary_reads(&key, reading, &filter, prefix, dict)
                }
                _ => false,
            },
        )
    })
    .unwrap_or(false)
}

/// Which per-segment text a nailed join renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SegmentText {
    /// `display_text` — the marked region and the commit.
    Display,
    /// `association_tl` — the canonical TL a learned phrase stores.
    AssociationTl,
}

impl SegmentText {
    fn of(self, seg: &NailedSegment) -> &str {
        match self {
            Self::Display => &seg.display_text,
            Self::AssociationTl => &seg.association_tl,
        }
    }
}

/// The compound oracle reads the user's dictionary switches from
/// `config.dictionary_sources` (absent = every source, an un-wired sender).
fn nailed_join(nailed: &[NailedSegment], text: SegmentText, config: &AppConfig) -> String {
    let (
        output_both_scripts,
        khinsiann_in_hanji,
        han_lo_auto_space,
        allow_roman_digit,
        syllable_joiner,
    ) = match text {
        SegmentText::Display => (
            config.output_both_scripts,
            config.khinsiann_in_hanji,
            config.effective_han_lo_auto_space(),
            !config.is_tps_layout(),
            config.rendered_syllable_joiner(),
        ),
        SegmentText::AssociationTl => (false, false, false, false, None),
    };
    let eligible = nailed.len() >= 2
        && nailed
            .windows(2)
            .any(|w| is_compound_member(&w[0], text) && is_compound_member(&w[1], text));
    if !eligible {
        return nailed_join_with_oracle(
            nailed,
            text,
            output_both_scripts,
            khinsiann_in_hanji,
            han_lo_auto_space,
            allow_roman_digit,
            syllable_joiner,
            |_, _, _| false,
        );
    }
    let filter = Filter::from_enabled_bitmask(crate::requests::source_filter_bitmask(config));
    LexiconHandle::with_state(|state| {
        let (Some(prefix), Some(dict)) = (state.prefix_index.as_ref(), state.dictionary.as_ref())
        else {
            return Ok(nailed_join_with_oracle(
                nailed,
                text,
                output_both_scripts,
                khinsiann_in_hanji,
                han_lo_auto_space,
                allow_roman_digit,
                syllable_joiner,
                |_, _, _| false,
            ));
        };
        Ok(nailed_join_with_oracle(
            nailed,
            text,
            output_both_scripts,
            khinsiann_in_hanji,
            han_lo_auto_space,
            allow_roman_digit,
            syllable_joiner,
            |hanji, reading, n| compound_hanji_exists(hanji, reading, n, &filter, prefix, dict),
        ))
    })
    .unwrap_or_else(|_| {
        nailed_join_with_oracle(
            nailed,
            text,
            output_both_scripts,
            khinsiann_in_hanji,
            han_lo_auto_space,
            allow_roman_digit,
            syllable_joiner,
            |_, _, _| false,
        )
    })
}

/// The Model B composing-buffer surface for a `(nailed, raw)` pair:
/// `Σ nailed[i].display_text` followed by the derived display of the
/// pending `raw` tail. **Single source of truth** — for non-`sh` modes, both
/// [`Phase::composing_display`] and the `transition.rs` Continuous paths
/// route through this so the rendered preedit and the hard-finalize commit
/// stay identical (except a shown TPS Hanji conversion from
/// `transition::phase_preedit`, which `CommitAsShown` and
/// `CommitPreeditThenInsertExternal` write). Under `InputMode::Sh`, commits
/// route through [`combined_commit_display`] instead so shorthand decoding
/// (D7b Design X) and opt-in visual preedit spaces
/// (`AppConfig.sh_preedit_syllable_spaces`, behavioral-invariants §67) never
/// leak into committed text.
///
/// [`Phase::composing_display`]: crate::api::Phase::composing_display
pub(crate) fn combined_display(nailed: &[NailedSegment], raw: &str, config: &AppConfig) -> String {
    combined_display_with_tail(nailed, raw, config).0
}

/// [`combined_display`] for commits that decode a pending Sok-phah tail (D7b Design X).
pub(crate) fn combined_commit_display(
    nailed: &[NailedSegment],
    raw: &str,
    config: &AppConfig,
) -> String {
    join_nailed_prefix_and_tail(
        nailed,
        &crate::derived::commit_tail_display(raw, config),
        config,
    )
    .0
}

/// [`combined_display`] plus the byte offset where the pending tail's derived
/// form starts inside it — what a caret inside the tail is projected from.
pub(crate) fn combined_display_with_tail(
    nailed: &[NailedSegment],
    raw: &str,
    config: &AppConfig,
) -> (String, usize) {
    join_nailed_prefix_and_tail(
        nailed,
        &crate::derived::derived_display(raw, config),
        config,
    )
}

/// The nailed prefix followed by `derived`, the pending tail as displayed,
/// plus the byte offset where the tail starts.
pub(crate) fn join_nailed_prefix_and_tail(
    nailed: &[NailedSegment],
    derived: &str,
    config: &AppConfig,
) -> (String, usize) {
    let mut s = nailed_prefix(nailed, config);
    // §10.2 word boundary between the nailed prefix and the pending
    // tail (the tail is the next word). Same edge-script predicate +
    // trailing-`-` suppression as the inter-segment join; a tail that opens
    // with a typed `-` run carries its own boundary (`tńg--lai`, not
    // `tńg --lai`).
    let han_lo_auto_space = config.effective_han_lo_auto_space();
    if !s.is_empty() && !derived.is_empty() && !s.ends_with('-') {
        let word_space = has_word_space_boundary_with_han_lo(
            &s,
            derived,
            config.output_both_scripts,
            han_lo_auto_space,
            !config.is_tps_layout(),
        ) && !derived.starts_with(['-', '·']);
        let han_lo_space_dot = han_lo_auto_space
            && config.rendered_syllable_joiner() == Some(" ")
            && phonetics::api::opens_with_neutral_mark(derived)
            && phonetics::api::trailing_script(&s) == phonetics::api::BoundaryScript::Hanji;
        if word_space || han_lo_space_dot {
            s.push(' ');
        }
    }
    let tail_start = s.len();
    s.push_str(derived);
    (s, tail_start)
}

#[cfg(test)]
mod tests {
    //! v3.5.8 §10.2 segmented-spacing contract pins for the Model B
    //! composing-buffer join (`nailed_prefix` / `combined_display`).
    //! Behavioral mid/final-commit coverage lives in
    //! `tests/continuous_phase.rs` + `tests/raw_input_pending_tail.rs`;
    //! these unit-pin the predicate matrix directly.

    use super::{
        combined_display, combined_display_with_tail, nailed_ends_in_khinsiann, nailed_prefix,
        nailed_prefix_with_oracle, AppConfig, NailedSegment, SegmentText,
    };

    fn seg(display: &str) -> NailedSegment {
        NailedSegment {
            display_text: display.to_owned(),
            canonical_text: display.to_owned(),
            raw_text: display.to_owned(),
            association_tl: display.to_owned(),
            hanji: None,
            raw_span: (0, display.len()),
            syllable_count: 1,
            is_picked: true,
            picked_while_paused: false,
        }
    }

    /// Distinct `display_text` vs `canonical_text` (roman-display,
    /// hanji-canonical) + explicit syllable count — the §10.2 Option A
    /// compound-hyphen tests key the oracle off `canonical_text`.
    fn seg_dc(display: &str, canonical: &str, syllable_count: u8) -> NailedSegment {
        NailedSegment {
            display_text: display.to_owned(),
            canonical_text: canonical.to_owned(),
            raw_text: display.to_owned(),
            association_tl: canonical.to_owned(),
            hanji: None,
            raw_span: (0, display.len()),
            syllable_count,
            is_picked: true,
            picked_while_paused: false,
        }
    }

    /// `input_mode` + the two swap flags are the only fields the
    /// separator predicate reads; the rest stay at proto defaults.
    fn cfg(input_mode: &str, swapped: bool, both: bool) -> AppConfig {
        AppConfig {
            input_mode: input_mode.to_owned(),
            oo_doubletap_enabled: false,
            nn_doubletap_enabled: false,
            is_hanji_first: swapped,
            output_both_scripts: both,
            candidate_display_mode: 0,
            syllable_separator: 0,
            force_lowercase_nasal_marker: false,
            tps_or_maps_to_er: false,
            hanji_conversion: None,
            dictionary_sources: None,
            custom_dictionary_disabled: false,
            c_types_affricate: false,
            f_types_hyphen: false,
            khinsiann_in_hanji: false,
            han_lo_mixed: false,
            tps_auto_correct_disabled: false,
            tps_auto_correct_rules: None,
            auto_space_enabled: false,
            han_lo_auto_space_enabled: false,
            han_lo_in_word_hyphen_enabled: false,
            nasal_marker_case_mode: 0,
            learning_paused: false,
            prefer_poj_output: false,
            sh_preedit_syllable_spaces: false,
        }
    }

    #[test]
    fn roman_first_inserts_word_boundary_space_between_segments() {
        let n = [seg("hit"), seg("tui")];
        assert_eq!(nailed_prefix(&n, &cfg("tl", false, false)), "hit tui");
    }

    #[test]
    fn hanji_first_has_no_inter_segment_space() {
        let n = [seg("彼"), seg("隻")];
        // is_hanji_first without output_both_scripts → hanji-first.
        assert_eq!(nailed_prefix(&n, &cfg("tl", true, false)), "彼隻");
    }

    #[test]
    fn both_scripts_is_roman_ish_and_spaced_even_when_swapped() {
        let n = [seg("hit (彼)"), seg("tui (隻)")];
        assert_eq!(
            nailed_prefix(&n, &cfg("tl", true, true)),
            "hit (彼) tui (隻)"
        );
        let hanji_led = [seg("彼 (hit)"), seg("隻 (tui)")];
        assert_eq!(
            nailed_prefix(&hanji_led, &cfg("tl", true, true)),
            "彼 (hit) 隻 (tui)"
        );
    }

    #[test]
    fn tps_renders_as_is_no_space() {
        let n = [seg("ㄏㄧㆵ"), seg("ㄉㄨㄧ")];
        assert_eq!(nailed_prefix(&n, &cfg("tps", false, false)), "ㄏㄧㆵㄉㄨㄧ");
    }

    #[test]
    fn trailing_hyphen_segment_suppresses_the_following_space() {
        // A hyphen-continuation segment (`tai-`) is mid-word; no space
        // after it even between romanization segments (the trailing-`-` rule
        // of `commit_text::should_append_space`).
        let n = [seg("tai-"), seg("uan")];
        assert_eq!(nailed_prefix(&n, &cfg("tl", false, false)), "tai-uan");
    }

    #[test]
    fn empty_and_single_segment_have_no_leading_or_trailing_space() {
        assert_eq!(nailed_prefix(&[], &cfg("tl", false, false)), "");
        assert_eq!(
            nailed_prefix(&[seg("hit")], &cfg("tl", false, false)),
            "hit"
        );
    }

    #[test]
    fn combined_display_spaces_nailed_prefix_against_pending_tail() {
        let roman = [seg("tsu")];
        let hanji = [seg("珠")];
        // derived_display("a", tl) == "a" (latin romanization) → roman-ending
        // prefix inserts the §10.2 boundary space regardless of `is_hanji_first`.
        assert_eq!(
            combined_display(&roman, "a", &cfg("tl", false, false)),
            "tsu a"
        );
        assert_eq!(
            combined_display(&roman, "a", &cfg("tl", true, false)),
            "tsu a"
        );
        // Hanji-ending prefix: no boundary space before a roman pending tail.
        assert_eq!(
            combined_display(&hanji, "a", &cfg("tl", false, false)),
            "珠a"
        );
        assert_eq!(
            combined_display(&hanji, "a", &cfg("tl", true, false)),
            "珠a"
        );
        // Mixed Han-Lo prefix (#853): `啥mih` ends in romanization → spaced;
        // `tsit塊` ends in Hanji → unspaced.
        assert_eq!(
            combined_display(&[seg("啥mih")], "taitsi", &cfg("tl", true, false)),
            "啥mih taitsi"
        );
        assert_eq!(
            combined_display(&[seg("tsit塊")], "taitsi", &cfg("tl", true, false)),
            "tsit塊taitsi"
        );
        // No pending tail → no dangling separator.
        assert_eq!(
            combined_display(&roman, "", &cfg("tl", false, false)),
            "tsu"
        );
        // No nailed prefix → tail only, no leading separator.
        assert_eq!(combined_display(&[], "a", &cfg("tl", false, false)), "a");
    }

    #[test]
    fn mixed_han_lo_and_roman_boundaries_follow_neighboring_edges() {
        // #853: internal spacing depends on the neighboring rendered edges at
        // each boundary rather than the mode-wide `is_hanji_first` flag.
        for hanji_first in [true, false] {
            let c = cfg("tl", hanji_first, false);
            for (left, right, expected) in [
                ("啥mih", "tāi-tsì", "啥mih tāi-tsì"),
                ("啥mih", "頭路", "啥mih頭路"),
                ("啥mih", "代誌", "啥mih代誌"),
                ("我", "beh", "我beh"),
                ("iáu", "leh", "iáu leh"),
                ("iáu", "咧", "iáu咧"),
                ("m\u{0304}好", "tāi-tsì", "m\u{0304}好tāi-tsì"),
                ("iáu", "m\u{0304}好", "iáu m\u{0304}好"),
                ("啥mih", "tsit塊", "啥mih tsit塊"),
                ("啥o\u{0358}", "tāi-tsì", "啥o\u{0358} tāi-tsì"),
                ("啥siⁿ", "tāi-tsì", "啥siⁿ tāi-tsì"),
            ] {
                assert_eq!(
                    nailed_prefix(&[seg(left), seg(right)], &c),
                    expected,
                    "hanji_first={hanji_first} {left:?}+{right:?}"
                );
            }
        }
    }

    // `nailed_prefix_with_oracle` is the pure join; these pin the
    // separator policy against a hermetic compound oracle (the live
    // lexicon-backed path is locked in `engine/lexicon/tests/
    // compound_hanji.rs` + the graceful no-lexicon path by the §10.2
    // predicate-matrix tests above, which now route through this fn).
    // v3.5.9 extended the v3.5.8 §10.2 Option A bigram-only oracle to
    // longest-match `n >= 2`.

    #[test]
    fn oracle_false_everywhere_is_byte_identical_to_plain_space_join() {
        // Regression pin: with no compound ever, the roman-ish join is
        // exactly the pre-Option-A behaviour.
        let n = [seg("hit"), seg("tui")];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |_, _, _| false),
            "hit tui"
        );
        // Pure Hanji → neither compound-eligible nor roman-spaced,
        // oracle irrelevant.
        let h = [seg("彼"), seg("隻")];
        assert_eq!(
            nailed_prefix_with_oracle(&h, SegmentText::Display, false, None, |_, _, _| true),
            "彼隻"
        );
    }

    #[test]
    fn compound_hyphen_joins_pure_roman_picks_only() {
        let compound = |h: &str, _: &str, n: u8| n == 2 && h == "查某";
        // Two single-syllable pure romanization picks join with `-` even when
        // `output_both_scripts == false` (including Hanji-first roman picks).
        assert_eq!(
            nailed_prefix_with_oracle(
                &[seg_dc("tsa", "查", 1), seg_dc("bóo", "某", 1)],
                SegmentText::Display,
                false,
                None,
                compound,
            ),
            "tsa-bóo"
        );
        // Hanji, mixed Hanji↔roman, mixed Han-Lo, and bracketed pairs are NOT
        // pure single-syllable romanization, so they never synthesize `-`.
        assert_eq!(
            nailed_prefix_with_oracle(
                &[seg_dc("查", "查", 1), seg_dc("某", "某", 1)],
                SegmentText::Display,
                false,
                None,
                compound,
            ),
            "查某"
        );
        assert_eq!(
            nailed_prefix_with_oracle(
                &[seg_dc("查", "查", 1), seg_dc("bóo", "某", 1)],
                SegmentText::Display,
                false,
                None,
                compound,
            ),
            "查bóo"
        );
        assert_eq!(
            nailed_prefix_with_oracle(
                &[seg_dc("tsa", "查", 1), seg_dc("某", "某", 1)],
                SegmentText::Display,
                false,
                None,
                compound,
            ),
            "tsa某"
        );
        assert_eq!(
            nailed_prefix_with_oracle(
                &[seg_dc("查 (tsa)", "查", 1), seg_dc("某 (bóo)", "某", 1)],
                SegmentText::Display,
                true,
                None,
                compound,
            ),
            "查 (tsa) 某 (bóo)"
        );
    }

    #[test]
    fn known_two_syllable_compound_renders_internal_hyphen() {
        // hit ê tsa bóo → hit ê tsa-bóo (查某 is the only 2-syll
        // compound; "彼个" / others are not in the oracle). Regression
        // pin: the v3.5.9 longest-match refactor must preserve the
        // v3.5.8 §10.2 Option A bigram path.
        let n = [
            seg_dc("hit", "彼", 1),
            seg_dc("ê", "个", 1),
            seg_dc("tsa", "查", 1),
            seg_dc("bóo", "某", 1),
        ];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, _, n| n == 2
                && h == "查某"),
            "hit ê tsa-bóo"
        );
    }

    #[test]
    fn known_three_syllable_compound_renders_internal_hyphens() {
        // 紅尾冬 (red-tail fish) is a known 3-syll compound; both 紅尾
        // (n=2) and 紅尾冬 (n=3) are in the oracle. Longest-match-left
        // picks n=3, emitting hyphens between all three members:
        // "Âng-bóe-tang", NOT "Âng-bóe tang".
        let n = [
            seg_dc("Âng", "紅", 1),
            seg_dc("bóe", "尾", 1),
            seg_dc("tang", "冬", 1),
        ];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, _, n| matches!(
                (h, n),
                ("紅尾冬", 3) | ("紅尾", 2)
            )),
            "Âng-bóe-tang"
        );
    }

    #[test]
    fn overlapping_bigrams_do_not_imply_trigram() {
        // Oracle says both 查某 (n=2) and 某人 (n=2) are compounds, but
        // 查某人 (n=3) is NOT. Longest-match tries n=3 (false), then
        // n=2 from the leftmost position (true) → consumes 查-某,
        // advances to 人, emits ` 人` → "tsa-bóo lâng", never
        // "tsa-bóo-lâng". Anti-overgluing is a natural consequence of
        // leftmost longest-match, not a separate `prev_hyphen` guard.
        let n = [
            seg_dc("tsa", "查", 1),
            seg_dc("bóo", "某", 1),
            seg_dc("lâng", "人", 1),
        ];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, _, n| n == 2
                && (h == "查某" || h == "某人")),
            "tsa-bóo lâng"
        );
    }

    #[test]
    fn disjoint_bigrams_each_render_internal_hyphen() {
        // A-B-C-D with AB and CD both 2-syll compounds, ABC and BCD
        // and ABCD none → "A-B C-D". Disjoint runs don't block each
        // other; only an in-flight run is anti-extended.
        let n = [
            seg_dc("tsa", "查", 1),
            seg_dc("bóo", "某", 1),
            seg_dc("mâ", "麻", 1),
            seg_dc("huân", "煩", 1),
        ];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, _, n| n == 2
                && (h == "查某" || h == "麻煩")),
            "tsa-bóo mâ-huân"
        );
    }

    #[test]
    fn multi_syllable_segment_is_not_a_compound_run_member() {
        // A 2-syllable nailed segment (e.g. the compound was tapped
        // whole) is never folded into an n-syll compound run even if
        // the oracle would match the canonical concatenation. The
        // longest-match scan stops counting at the first non-single-
        // syllable segment.
        let n = [seg_dc("tsa-bóo", "查某", 2), seg_dc("lâng", "人", 1)];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |_, _, _| true),
            "tsa-bóo lâng"
        );
    }

    #[test]
    fn user_typed_trailing_hyphen_inside_run_disqualifies_compound() {
        // `tai-` (user hyphen-continuation) appears first in the run.
        // Oracle DOES hit `(台灣, 2)`, but `longest_compound_run` must
        // exclude segments whose `display_text` already ends with `-`
        // (otherwise the in-run auto-hyphen would render `tai--uan`).
        // Expected: push `tai-` alone, then the next iteration sees
        // `s.ends_with('-')` and pushes `uan` with no boundary →
        // `tai-uan` (Codex PR #349 r3311725114).
        let n = [seg_dc("tai-", "台", 1), seg_dc("uan", "灣", 1)];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, _, n| n == 2
                && h == "台灣"),
            "tai-uan"
        );
    }

    #[test]
    fn syllable_joiner_joins_the_compound_run_and_keeps_the_typed_hyphen() {
        // Syllable Separator None / Space: the compound run is still detected
        // (台灣 stays one word) but joined with the setting's joiner; the
        // following word boundary and a user-typed `tai-` continuation are
        // untouched.
        let n = [
            seg_dc("tai", "台", 1),
            seg_dc("uan", "灣", 1),
            seg_dc("lang", "人", 1),
        ];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, Some(""), |h, _, n| n == 2
                && h == "台灣"),
            "taiuan lang"
        );
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, Some(" "), |h, _, n| n == 2
                && h == "台灣"),
            "tai uan lang"
        );
        let typed = [seg_dc("tai-", "台", 1), seg_dc("uan", "灣", 1)];
        for joiner in ["", " "] {
            assert_eq!(
                nailed_prefix_with_oracle(
                    &typed,
                    SegmentText::Display,
                    false,
                    Some(joiner),
                    |h, _, n| n == 2 && h == "台灣"
                ),
                "tai-uan",
                "{joiner:?}"
            );
        }
    }

    #[test]
    fn compound_run_capped_at_max_dictionary_phrase_length() {
        // Builder caps `syllable_count` at 4 (`dictionary/build/
        // dictionary_records.py:43`); the longest-match scan mirrors
        // the cap. Even if the oracle would happily say "yes" for a
        // 5-syllable concat, `longest_compound_run` never asks at
        // `n=5` — the result is the longest 4-syllable match (n=4
        // here), and the 5th segment renders as a separate word with
        // a space boundary (Codex PR #349 r3311725130).
        let n = [
            seg_dc("a", "A", 1),
            seg_dc("b", "B", 1),
            seg_dc("c", "C", 1),
            seg_dc("d", "D", 1),
            seg_dc("e", "E", 1),
        ];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, _, n| {
                // ALL prefixes match — without the cap we'd get a
                // single 5-syll run "a-b-c-d-e".
                matches!((h, n), ("ABCDE", 5) | ("ABCD", 4) | ("ABC", 3) | ("AB", 2))
            }),
            "a-b-c-d e"
        );
    }

    #[test]
    fn user_typed_trailing_hyphen_suppresses_then_blocks_next_compound() {
        // "tai-" is a user hyphen-continuation: boundary emits nothing
        // and the following segment skips its compound check (run_len
        // forced to 1 by `s.ends_with('-')`), so even though 灣國 is in
        // the oracle the (uan, X) pair does NOT auto-compound.
        let n = [
            seg_dc("tai-", "台", 1),
            seg_dc("uan", "灣", 1),
            seg_dc("X", "國", 1),
        ];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, _, n| n == 2
                && h == "灣國"),
            "tai-uan X"
        );
    }

    #[test]
    fn no_lexicon_installed_keeps_compound_pairs_space_joined() {
        // `nailed_prefix` (lexicon-wired) with no dictionary installed
        // in the unit-test process → graceful pure space-join.
        let n = [seg_dc("tsa", "查", 1), seg_dc("bóo", "某", 1)];
        assert_eq!(nailed_prefix(&n, &cfg("tl", false, false)), "tsa bóo");
        assert_eq!(nailed_prefix(&n, &cfg("tl", true, false)), "tsa bóo");
    }

    // The `-` run typed before a pick folds into that pick's `raw_text`;
    // the boundary in front of it renders the run, whatever the oracle
    // or the word space would have emitted.

    fn seg_raw(display: &str, canonical: &str, raw: &str) -> NailedSegment {
        NailedSegment {
            raw_text: raw.to_owned(),
            ..seg_dc(display, canonical, 1)
        }
    }

    #[test]
    fn typed_run_renders_verbatim_over_space_and_compound_joiner() {
        let no_compound = |_: &str, _: &str, _: u8| false;
        let compound = |h: &str, _: &str, n: u8| n == 2 && h == "轉來";
        for (raw, expected) in [
            ("-lâi", "tńg-lâi"),
            ("--lâi", "tńg--lâi"),
            ("---lâi", "tńg---lâi"),
        ] {
            let n = [seg_dc("tńg", "轉", 1), seg_raw("lâi", "來", raw)];
            assert_eq!(
                nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, no_compound),
                expected,
                "{raw}"
            );
            assert_eq!(
                nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, compound),
                expected,
                "{raw} compound"
            );
        }
        // Nothing typed → the oracle decides, as before.
        let n = [seg_dc("tńg", "轉", 1), seg_raw("lâi", "來", "lâi")];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, no_compound),
            "tńg lâi"
        );
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, compound),
            "tńg-lâi"
        );
    }

    #[test]
    fn typed_run_inside_a_compound_keeps_the_rest_of_the_run_grouped() {
        // Only 台灣人 is a compound; `-` typed between 台 and 灣 must not
        // turn 灣|人 into a word boundary (`tâi-uân lâng`).
        let n = [
            seg_dc("tâi", "台", 1),
            seg_raw("uân", "灣", "--uan"),
            seg_raw("lâng", "人", "lang"),
        ];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, _, n| n == 3
                && h == "台灣人"),
            "tâi--uân-lâng"
        );
    }

    #[test]
    fn the_oracle_sees_the_run_reading_beside_its_hanji_at_every_length() {
        // #772: the reading truncates with the Hanji — 紅尾冬 is asked as
        // (紅尾冬, ângbuétang, 3), then (紅尾, ângbué, 2) — so a run is a
        // compound only under the reading the user picked.
        let seg_tl = |display: &str, hanji: &str| NailedSegment {
            association_tl: display.to_owned(),
            ..seg_dc(display, hanji, 1)
        };
        let n = [
            seg_tl("âng", "紅"),
            seg_tl("bué", "尾"),
            seg_tl("tang", "冬"),
        ];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, r, n| {
                (h, r, n) == ("紅尾冬", "ângbuétang", 3)
            }),
            "âng-bué-tang"
        );
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, r, n| {
                (h, r, n) == ("紅尾", "ângbué", 2)
            }),
            "âng-bué tang"
        );
        // The same Hanji under another reading is no compound.
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, r, n| {
                (h, r, n) == ("紅尾", "ângbé", 2)
            }),
            "âng bué tang"
        );
    }

    #[test]
    fn typed_run_renders_through_the_syllable_joiner() {
        for (joiner, raw, expected) in [
            ("", "-lâi", "tńglâi"),
            ("", "--lâi", "tńg·lâi"),
            ("", "----lâi", "tńg··lâi"),
            (" ", "-lâi", "tńg lâi"),
            (" ", "--lâi", "tńg ·lâi"),
            (" ", "---lâi", "tńg ·lâi"),
        ] {
            let n = [seg_dc("tńg", "轉", 1), seg_raw("lâi", "來", raw)];
            assert_eq!(
                nailed_prefix_with_oracle(
                    &n,
                    SegmentText::Display,
                    false,
                    Some(joiner),
                    |_, _, _| { false }
                ),
                expected,
                "{joiner:?} {raw}"
            );
        }
    }

    #[test]
    fn tps_rendered_dot_piece_takes_no_typed_run() {
        // Under TPS with Annotate in Brackets, a Hanji-less `--ah` piece
        // renders as `tl_display_to_tps` text, `˙ㄚㆷ` (U+02D9): it carries its
        // neutral-tone mark like a roman `·ah`, so the typed `--` is not
        // written again (§51 never doubled).
        let n = [
            seg_dc("轉 (ㄉㆭˋ)", "轉", 1),
            seg_raw("\u{02d9}ㄚㆷ", "", "--ah"),
        ];
        // TPS always renders with `syllable_joiner` None
        // (`AppConfig::rendered_syllable_joiner`).
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, true, None, |_, _, _| false),
            "轉 (ㄉㆭˋ)\u{02d9}ㄚㆷ"
        );
    }

    #[test]
    fn space_joiner_separates_a_rendered_dot_piece_after_a_typed_run() {
        // The `·guá` piece carries its neutral-tone dot, not the syllable
        // boundary: Space still writes one in front of it, None adds nothing.
        let n = [seg_dc("hōo", "予", 1), seg_raw("·guá", "我", "--gua")];
        let render = |joiner| {
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, Some(joiner), |_, _, _| {
                false
            })
        };
        assert_eq!(render(" "), "hōo ·guá");
        assert_eq!(render(""), "hōo·guá");
        // A literal `--guá` piece keeps carrying its own separator.
        let literal = [seg_dc("hōo", "予", 1), seg_raw("--guá", "我", "--gua")];
        assert_eq!(
            nailed_prefix_with_oracle(
                &literal,
                SegmentText::Display,
                false,
                Some(" "),
                |_, _, _| { false }
            ),
            "hōo--guá"
        );
    }

    #[test]
    fn an_untyped_khinsiann_piece_attaches_to_the_romanization_before_it() {
        // `hoah` → hó + the dictionary's `--ah`: no `-` was typed, yet the
        // piece carries its own separator, so no word space goes in front
        // of it — under every joiner, and in the learned reading too.
        let render = |display: &str, text, joiner| {
            let n = [seg_dc("hó", "hó", 1), seg_raw(display, "--ah", "ah")];
            nailed_prefix_with_oracle(&n, text, false, joiner, |_, _, _| false)
        };
        assert_eq!(render("--ah", SegmentText::Display, None), "hó--ah");
        assert_eq!(render("·ah", SegmentText::Display, Some(" ")), "hó ·ah");
        assert_eq!(render("·ah", SegmentText::Display, Some("")), "hó·ah");
        assert_eq!(render("--ah", SegmentText::AssociationTl, None), "hó--ah");
        // Control: an ordinary romanized word still takes the word space.
        let n = [seg_dc("hó", "hó", 1), seg_raw("ah", "ah", "ah")];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |_, _, _| false),
            "hó ah"
        );
    }

    #[test]
    fn an_untyped_khinsiann_piece_keeps_the_space_after_a_bracketed_pair() {
        // Annotate in Brackets: the piece before ends in `)`, not a
        // romanization syllable, so the word space stays — under either
        // script order and every joiner.
        let render = |first: &str, second: &str, joiner| {
            let n = [seg_dc(first, "好", 1), seg_raw(second, "矣", "ah")];
            nailed_prefix_with_oracle(&n, SegmentText::Display, true, joiner, |_, _, _| false)
        };
        assert_eq!(render("hó (好)", "--ah (矣)", None), "hó (好) --ah (矣)");
        assert_eq!(render("hó (好)", "·ah (矣)", Some("")), "hó (好) ·ah (矣)");
        assert_eq!(
            render("好 (hó)", "--矣 (--ah)", None),
            "好 (hó) --矣 (--ah)"
        );
    }

    #[test]
    fn typed_run_is_not_doubled_when_the_segment_already_carries_it() {
        // A dictionary khinsiann piece, a §34 literal, and their None-mode
        // `·` forms open with their own separator.
        for display in ["--khí-lâi", "--khilai", "·khílâi"] {
            let n = [seg_dc("kì", "記", 1), seg_raw(display, "起來", "--khilai")];
            assert_eq!(
                nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |_, _, _| false),
                format!("kì{display}"),
                "{display}"
            );
        }
        // Inside a compound too: the oracle's joiner must not stack onto
        // a segment that renders its own `--` (`tńg---lâi`).
        let n = [seg_dc("tńg", "轉", 1), seg_raw("--lâi", "來", "--lai")];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |h, _, n| n == 2
                && h == "轉來"),
            "tńg--lâi"
        );
        // No run typed: a self-separated segment still carries its own
        // boundary, so no word space goes in front of it.
        let n = [
            seg_dc("kì", "記", 1),
            seg_raw("--khí-lâi", "起來", "khilai"),
        ];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |_, _, _| false),
            "kì--khí-lâi"
        );
        // A continuation segment (`tai-`) already ends the boundary.
        let n = [seg_dc("tai-", "台", 1), seg_raw("uan", "灣", "-uan")];
        assert_eq!(
            nailed_prefix_with_oracle(&n, SegmentText::Display, false, None, |_, _, _| false),
            "tai-uan"
        );
    }

    #[test]
    fn typed_run_suppresses_on_hanji_but_persists_before_romanization() {
        // Pure Hanji renders no `--` separator; the run stays in `raw_text` only.
        let hanji = [seg_dc("轉", "轉", 1), seg_raw("來", "來", "--lai")];
        assert_eq!(
            nailed_prefix_with_oracle(&hanji, SegmentText::Display, false, None, |_, _, _| true),
            "轉來"
        );
        // Hanji followed by a romanized khinsiann pick (`講` + `--leh` → `講--leh`)
        // preserves the explicit continuation without adding an unwanted space.
        let mixed = [seg_dc("講", "講", 1), seg_raw("leh", "咧", "--leh")];
        assert_eq!(
            nailed_prefix_with_oracle(&mixed, SegmentText::Display, false, None, |_, _, _| false),
            "講--leh"
        );
        assert_eq!(
            nailed_prefix_with_oracle(&mixed, SegmentText::Display, false, Some(""), |_, _, _| {
                false
            }),
            "講·leh"
        );
        assert_eq!(
            nailed_prefix_with_oracle(&mixed, SegmentText::Display, false, Some(" "), |_, _, _| {
                false
            }),
            "講·leh"
        );
    }

    #[test]
    fn pending_tail_opening_with_a_typed_run_gets_no_boundary_space() {
        let n = [seg_dc("tńg", "轉", 1)];
        let c = cfg("tl", false, false);
        assert_eq!(combined_display(&n, "--lai", &c), "tńg--lai");
        assert_eq!(combined_display(&n, "-lai", &c), "tńg-lai");
        assert_eq!(combined_display(&n, "lai", &c), "tńg lai");
        let (_, tail_start) = combined_display_with_tail(&n, "--lai", &c);
        assert_eq!(tail_start, "tńg".len());
    }
    #[test]
    fn three_segment_script_switches_follow_meeting_edges_in_both_modes() {
        for hanji_first in [false, true] {
            let config = cfg("tl", hanji_first, false);
            for (pieces, expected) in [
                (["啥mih", "tāi-tsì", "頭路"], "啥mih tāi-tsì頭路"),
                (["iáu", "咧", "leh"], "iáu咧leh"),
            ] {
                assert_eq!(nailed_prefix(&pieces.map(seg), &config), expected);
            }
        }
    }

    #[test]
    fn both_scripts_pending_tail_keeps_word_space_in_either_bracket_order() {
        for display in ["彼 (hit)", "hit (彼)"] {
            assert_eq!(
                combined_display(&[seg(display)], "tui", &cfg("tl", true, true)),
                format!("{display} tui")
            );
        }
    }

    #[test]
    fn compound_run_can_start_after_a_hanji_to_roman_switch() {
        let pieces = [
            seg_dc("查", "查", 1),
            seg_dc("tsa", "查", 1),
            seg_dc("bóo", "某", 1),
        ];
        assert_eq!(
            nailed_prefix_with_oracle(&pieces, SegmentText::Display, false, None, |h, _, n| h
                == "查某"
                && n == 2),
            "查tsa-bóo"
        );
    }
    #[test]
    fn digit_literal_edges_join_with_word_space_under_non_tps() {
        let config = cfg("tl", false, false);
        assert_eq!(combined_display(&[seg("guá")], "123", &config), "guá 123");
        assert_eq!(nailed_prefix(&[seg("guá"), seg("123")], &config), "guá 123");
        assert_eq!(nailed_prefix(&[seg("123"), seg("guá")], &config), "123 guá");
    }

    #[test]
    fn nailed_ends_in_khinsiann_tracks_typed_and_dictionary_neutral_tails() {
        assert!(!nailed_ends_in_khinsiann(&[]));
        assert!(!nailed_ends_in_khinsiann(&[seg_raw("講", "kóng", "kong")]));
        assert!(nailed_ends_in_khinsiann(&[
            seg_raw("講", "kóng", "kong"),
            seg_raw("--一", "tsi̍t", "--tsit"),
        ]));
        assert!(nailed_ends_in_khinsiann(&[
            seg_raw("講", "kóng", "kong"),
            seg_raw("--一", "tsi̍t", "--tsit"),
            seg_raw("-聲", "siann", "-siann"),
        ]));
        // Word without a typed separator resets neutral tone.
        assert!(!nailed_ends_in_khinsiann(&[
            seg_raw("講", "kóng", "kong"),
            seg_raw("--一", "tsi̍t", "--tsit"),
            seg_raw("聲", "siann", "siann"),
        ]));
        // Dictionary word ending in `--` opens neutral tone; a space word resets it.
        assert!(nailed_ends_in_khinsiann(&[seg_raw(
            "會記--得",
            "ē-kì--tit",
            "ekitit"
        )]));
        assert!(!nailed_ends_in_khinsiann(&[seg_raw(
            "九--月重陽",
            "káu--ge̍h tiông-iông",
            "kaugehtiongiong"
        )]));
    }

    #[test]
    fn nailed_join_with_khinsiann_adds_mid_word_hyphens_and_avoids_doubling() {
        let join = |segs: &[NailedSegment], both| {
            super::nailed_join_with_oracle(
                segs,
                SegmentText::Display,
                both,
                true,
                false,
                true,
                None,
                |_, _, _| false,
            )
        };
        // Plain segments (as in unit tests) get `--` and interior `-`.
        assert_eq!(
            join(
                &[
                    seg_raw("寫", "siá", "sia"),
                    seg_raw("出來", "tshut-lâi", "--tshutlai"),
                ],
                false
            ),
            "寫--出-來"
        );
        // Non-dictionary `-`-chained segments continue neutral tone.
        assert_eq!(
            join(
                &[
                    seg_raw("講", "kóng", "kong"),
                    seg_raw("一", "tsi̍t", "--tsit"),
                    seg_raw("聲", "siann", "-siann"),
                ],
                false
            ),
            "講--一-聲"
        );
        // Dictionary `--`-ending word followed by `-`.
        assert_eq!(
            join(
                &[
                    seg_raw("會記--得", "ē-kì--tit", "ekitit"),
                    seg_raw("矣", "ah", "-ah"),
                ],
                false
            ),
            "會記--得-矣"
        );
        // Pre-rendered candidate strip cells do not double `--` / `-`, including with brackets.
        assert_eq!(
            join(
                &[
                    seg_raw("--出-來", "tshut-lâi", "--tshutlai"),
                    seg_raw("-聲", "siann", "-siann"),
                ],
                false
            ),
            "--出-來-聲"
        );
        assert_eq!(
            join(
                &[
                    seg_raw("寫 (siá)", "siá", "sia"),
                    seg_raw("--出-來 (tshut-lâi)", "tshut-lâi", "--tshutlai"),
                ],
                true
            ),
            "寫 (siá)--出-來 (tshut-lâi)"
        );
        assert_eq!(
            join(
                &[
                    seg_raw("講 (kóng)", "kóng", "kong"),
                    seg_raw("--一 (tsi̍t)", "tsi̍t", "--tsit"),
                    seg_raw("-聲 (siann)", "siann", "-siann"),
                ],
                true
            ),
            "講 (kóng)--一 (tsi̍t)-聲 (siann)"
        );
    }

    #[test]
    fn nailed_join_with_han_lo_space_keeps_typed_run_before_hanji_and_spaces_dot_before_roman() {
        let join = |segs: &[NailedSegment]| {
            super::nailed_join_with_oracle(
                segs,
                SegmentText::Display,
                false,
                true,
                true,
                true,
                Some(" "),
                |_, _, _| false,
            )
        };
        assert_eq!(
            join(&[
                seg_raw("tso̍h", "tso̍h", "tsoh"),
                seg_raw("日", "ji̍t", "--jit"),
            ]),
            "tso̍h--日"
        );
        assert_eq!(
            join(&[
                seg_raw("講", "kóng", "kong"),
                seg_raw("·leh", "--leh", "--leh"),
            ]),
            "講 \u{00b7}leh"
        );
    }

    #[test]
    fn nailed_join_spaces_digit_word_boundaries_per_config_and_keeps_attachments() {
        let off = cfg("tl", true, false);
        let on_off = AppConfig {
            auto_space_enabled: true,
            ..cfg("tl", true, false)
        };
        let on_on = AppConfig {
            auto_space_enabled: true,
            han_lo_auto_space_enabled: true,
            ..cfg("tl", true, false)
        };
        let tps = AppConfig {
            auto_space_enabled: true,
            han_lo_auto_space_enabled: true,
            ..cfg("tps", true, false)
        };

        // Hanji <-> Digit spaces when Han-Lo ON only.
        for (segs, expected_on, expected_off) in [
            (vec![seg("打"), seg("110")], "打 110", "打110"),
            (vec![seg("110"), seg("電話")], "110 電話", "110電話"),
            (vec![seg("角1"), seg("錢")], "角1 錢", "角1錢"),
        ] {
            assert_eq!(nailed_prefix(&segs, &on_on), expected_on);
            assert_eq!(nailed_prefix(&segs, &on_off), expected_off);
            assert_eq!(nailed_prefix(&segs, &off), expected_off);
            assert_eq!(nailed_prefix(&segs, &tps), expected_off);
        }

        // Roman <-> Digit spaces under non-TPS even when Auto-Space is off; never under TPS.
        for (segs, expected_tl) in [
            (vec![seg("phah"), seg("110")], "phah 110"),
            (vec![seg("110"), seg("tiān-uē")], "110 tiān-uē"),
            (vec![seg("角1"), seg("tsînn")], "角1 tsînn"),
        ] {
            assert_eq!(nailed_prefix(&segs, &off), expected_tl);
            assert_eq!(nailed_prefix(&segs, &on_off), expected_tl);
            assert_eq!(nailed_prefix(&segs, &on_on), expected_tl);
        }
        assert_eq!(nailed_prefix(&[seg("phah"), seg("110")], &tps), "phah110");
        assert_eq!(
            nailed_prefix(&[seg("110"), seg("tiān-uē")], &tps),
            "110tiān-uē"
        );
        assert_eq!(
            combined_display(&[seg("110")], "tianue", &off),
            "110 tianue"
        );
        assert_eq!(combined_display(&[seg("110")], "tianue", &tps), "110tianue");

        // Digit <-> Digit, trailing '-', and neutral-tone openings stay attached.
        assert_eq!(nailed_prefix(&[seg("110"), seg("119")], &on_on), "110119");
        assert_eq!(nailed_prefix(&[seg("tai-"), seg("110")], &on_on), "tai-110");
        assert_eq!(nailed_prefix(&[seg("110"), seg("--ah")], &on_on), "110--ah");
        assert_eq!(
            nailed_prefix(&[seg("110"), seg("\u{00b7}ah")], &on_on),
            "110\u{00b7}ah"
        );
    }
}
