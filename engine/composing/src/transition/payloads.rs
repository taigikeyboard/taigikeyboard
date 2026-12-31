//! The NextWord and learned-phrase payloads a commit's transition emits: the
//! next-word handshake effects and the `(Hanji, canonical-TL)` pair a final
//! continuous commit learns (§50).

use crate::api::{LearnedComposition, NailedSegment};
use lexicon::LearnedEntry;
use protos::engine::effect;
use protos::engine::AppConfig;
use protos::engine::{
    CommittedWord, ComposingResponse, Effect, NextWordClearForNewComposing, NextWordWordSelected,
};

/// Learned phrases (§50) — the longest composition the final commit turns
/// into one learned `(Hanji, canonical-TL)` pair, in syllables. ChiaKey caps
/// its in-buffer word capture at 6 characters; a Taigi phrase past six
/// syllables is a clause, not a word.
const MAX_LEARNED_PHRASE_SYLLABLES: usize = 6;

/// v3.6.1 R2 — resolve the NextWord `roman` arg for a committed
/// continuous segment: the candidate's canonical TL when the platform
/// supplied it (`CommitContinuous.association_tl` / `NailedSegment
/// .association_tl`), else the raw committed slice. The canonical-TL path
/// keeps the learned `prev_tl` / `next_tl` aligned with a normal candidate
/// commit (fixing continuous-vs-normal fragmentation). Every shell sends
/// `association_tl`; the raw fallback covers a picked candidate that
/// carries no canonical TL (TPS-OOV, hanji-absent).
pub(crate) fn association_roman(association_tl: &str, raw_text: &str) -> String {
    if association_tl.is_empty() {
        raw_text.to_owned()
    } else {
        association_tl.to_owned()
    }
}

/// Sets `CommitResolution.taught_next_word` from the commit's handshake
/// ([`next_word_terminal`]), so a shell that has the engine apply the
/// handshakes (`ComposingRequest.next_word_context`) need not scan for it.
pub(crate) fn mark_taught_next_word(response: &mut ComposingResponse) {
    let taught = response
        .effect
        .iter()
        .any(|effect| matches!(effect.kind, Some(effect::Kind::NextWordWordSelected(_))));
    if let Some(commit) = response.commit.as_mut() {
        commit.taught_next_word = taught;
    }
}

/// The NextWord handshake of a commit whose last word is `text` / `roman`,
/// after the nailed `preceding`: [`next_word_word_selected`] when the user
/// picked every one of them, else `NextWordClearForNewComposing` — a segment
/// nailed as shown is never one end of a next-word pair, and the chain would
/// bridge across it (B4, H7). Every legacy segment is picked.
pub(super) fn next_word_terminal(
    text: String,
    roman: String,
    preceding: &[NailedSegment],
    learning_paused: bool,
) -> Effect {
    if preceding.iter().all(|segment| segment.is_picked) {
        next_word_word_selected(text, roman, true, preceding, learning_paused)
    } else {
        next_word_clear_for_new_composing()
    }
}

/// [`next_word_terminal`] of a composition that is all nailed: its last
/// segment is the last word — learned only when it was picked too.
pub(super) fn next_word_nailed_terminal(nailed: &[NailedSegment]) -> Effect {
    match nailed.split_last() {
        Some((last, preceding)) if last.is_picked => next_word_terminal(
            last.canonical_text.clone(),
            // R2: this segment had a candidate selected at nail time → use
            // its canonical TL (raw-slice fallback). A pending tail has no
            // candidate and keys on its raw form.
            association_roman(&last.association_tl, &last.raw_text),
            preceding,
            last.picked_while_paused,
        ),
        _ => next_word_clear_for_new_composing(),
    }
}

/// Final-commit NextWord handshake: the terminal word, with the nailed
/// segments committed before it (`preceding`, document order) so NextWord
/// learns the whole composition as one sequence (behavioral-invariants §40).
fn next_word_word_selected(
    text: String,
    roman: String,
    trigger_prediction: bool,
    preceding: &[NailedSegment],
    learning_paused: bool,
) -> Effect {
    let preceding = preceding
        .iter()
        .map(|segment| CommittedWord {
            text: segment.canonical_text.clone(),
            roman: association_roman(&segment.association_tl, &segment.raw_text),
            learning_paused: segment.picked_while_paused,
        })
        .collect();
    Effect {
        kind: Some(effect::Kind::NextWordWordSelected(NextWordWordSelected {
            text,
            roman,
            trigger_prediction,
            preceding,
            learning_paused,
        })),
    }
}

/// Whether a composition [`learned_composition`] learned holds a word picked in
/// romanization (a hanji-less segment, which it admits only under Hàn-Lô
/// lām): [`crate::api::LearnedComposition::counts_as_picked`].
fn holds_a_romanized_pick(nailed: &[NailedSegment]) -> bool {
    nailed.iter().any(|seg| seg.hanji.is_none())
}

/// Learned phrases (§50) — the finalized multi-segment composition a final
/// continuous commit produces from its nailed segments, or `None` when the
/// composition is not one: fewer than two segments, any segment the user
/// did not pick (B4), any segment without a hanji pick or without a
/// canonical TL, or more than
/// [`MAX_LEARNED_PHRASE_SYLLABLES`] in total. The TL pieces join under
/// the commit's word boundaries ([`crate::nailed::learned_reading`]): a
/// dictionary compound with `-`, separate words with a space, and the
/// separator the user typed wins — by kind only ([`canonical_separators`];
/// the dictionary cannot cover every phrase and the user manages the
/// separator, USER 2026-09-22). The cap counts
/// the joined TL, not the segments' echoed `syllable_count` — that is
/// platform input, and the TL is what the phrase stores.
///
/// Under Hàn-Lô lām (`AppConfig::lists_roman_twins`) a picked hanji-less
/// segment whose reading is a dictionary word — a word written in
/// romanization — stands in the phrase as its canonical TL, as the
/// whole-sentence candidate writes it (`我kap伊`), with a space between two
/// romanized words (`我 kap i` reads `我kap i`) and the `-` / `--` the user
/// typed in front of one kept (`記--khí-lâi`, `我tsia̍h--ah`). A §34 literal
/// or typo no dictionary word reads (`asdf`) never learns. The phrase still
/// needs one Hanji segment, since one in romanization alone is already its
/// reading's romanization row.
pub(super) fn learned_composition(
    nailed: &[NailedSegment],
    config: &AppConfig,
) -> Option<LearnedComposition> {
    if nailed.len() < 2 {
        return None;
    }
    // The composition's own mode, as its fetches read it
    // (`continuous::listing_buffer`): Bopomofo typed on a TL / POJ layout is a
    // TPS buffer, which lists no romanization and so learns none.
    let raw: String = nailed.iter().map(|seg| seg.raw_text.as_str()).collect();
    let han_lo = crate::continuous::lists_roman_twins(
        config,
        crate::derived::buffer_input_mode(&raw, config),
    );
    let mut hanji = String::new();
    let mut any_hanji = false;
    for seg in nailed {
        if !seg.is_picked || seg.picked_while_paused || seg.association_tl.is_empty() {
            return None;
        }
        // `commit_continuous` stored an empty hanji as `None` already. A
        // Hanji piece is the segment's stored spelling (`canonical_text`),
        // not the shown Hanji, which POJ mode renders.
        let Some(_) = seg.hanji else {
            if !han_lo || !crate::nailed::reading_is_dictionary_word(&seg.association_tl, config) {
                return None;
            }
            let piece = &seg.association_tl;
            let run = crate::nailed::typed_separator_run(&seg.raw_text);
            if !hanji.is_empty() && !run.is_empty() && !piece.starts_with('-') {
                // The separator kind the user typed (`canonical_separators`).
                hanji.push_str(if run.len() >= 2 { "--" } else { "-" });
            } else if crate::commit_text::spaces_romanized_words(&hanji, piece) {
                hanji.push(' ');
            }
            hanji.push_str(piece);
            continue;
        };
        any_hanji = true;
        hanji.push_str(&phonetics::api::strip_khinsiann_hanji(&seg.canonical_text));
    }
    if !any_hanji {
        return None;
    }
    let canonical_tl = canonical_separators(&crate::nailed::learned_reading(nailed, config));
    let syllable_count = phonetics::api::tl_syllables(&canonical_tl).count();
    if syllable_count == 0 || syllable_count > MAX_LEARNED_PHRASE_SYLLABLES {
        return None;
    }
    let has_explicit_separator = nailed.iter().enumerate().any(|(i, seg)| {
        !crate::nailed::typed_separator_run(&seg.raw_text).is_empty()
            || (i > 0 && seg.association_tl.starts_with("--"))
    });
    Some(LearnedComposition {
        entry: LearnedEntry {
            hanji,
            canonical_tl,
        },
        counts_as_picked: holds_a_romanized_pick(nailed),
        has_explicit_separator,
    })
}

/// The canonical separators a learned TL stores: a `-` run of three or
/// more is the khinsiann `--` (`---` → `--`), and the khinsiann marker
/// binds to the word before it, so the word space in front of a
/// dictionary khinsiann piece drops (`kì --khí-lâi` → `kì--khí-lâi`).
fn canonical_separators(tl: &str) -> String {
    let mut out = String::with_capacity(tl.len());
    let mut run = 0;
    for c in tl.chars() {
        if c == '-' {
            if run == 0 && out.ends_with(' ') {
                out.pop();
            }
            run += 1;
            if run <= 2 {
                out.push(c);
            }
        } else {
            run = 0;
            out.push(c);
        }
    }
    out
}

pub(super) fn next_word_clear_for_new_composing() -> Effect {
    Effect {
        kind: Some(effect::Kind::NextWordClearForNewComposing(
            NextWordClearForNewComposing {},
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picked_seg(hanji: &str, tl: &str, picked_while_paused: bool) -> NailedSegment {
        NailedSegment {
            display_text: hanji.to_owned(),
            canonical_text: hanji.to_owned(),
            raw_text: tl.to_owned(),
            association_tl: tl.to_owned(),
            hanji: Some(hanji.to_owned()),
            raw_span: (0, tl.len()),
            syllable_count: 1,
            is_picked: true,
            picked_while_paused,
        }
    }

    #[test]
    fn paused_nailed_segment_suppresses_learned_phrase_and_propagates_to_next_word() {
        let cfg = AppConfig::default();
        let nailed = [
            picked_seg("測", "tshik", true),
            picked_seg("無", "bô", false),
        ];
        assert!(learned_composition(&nailed, &cfg).is_none());

        let effect = next_word_nailed_terminal(&nailed);
        let Some(effect::Kind::NextWordWordSelected(selected)) = effect.kind else {
            panic!("expected NextWordWordSelected, got {:?}", effect.kind);
        };
        assert_eq!(selected.text, "無");
        assert!(!selected.learning_paused);
        assert_eq!(selected.preceding.len(), 1);
        assert_eq!(selected.preceding[0].text, "測");
        assert!(selected.preceding[0].learning_paused);

        let trailing_paused = [
            picked_seg("測", "tshik", false),
            picked_seg("無", "bô", true),
        ];
        assert!(learned_composition(&trailing_paused, &cfg).is_none());
        let Some(effect::Kind::NextWordWordSelected(selected)) =
            next_word_nailed_terminal(&trailing_paused).kind
        else {
            panic!("expected NextWordWordSelected");
        };
        assert!(selected.learning_paused);
        assert!(!selected.preceding[0].learning_paused);
    }
}
