//! A learned phrase (§50) is reached through its abbreviation face (§46)
//! as a dictionary word and a custom word are: the whole buffer `gbtsp`
//! lists 我欲食飯 `guá beh tsia̍h-pn̄g` in the abbreviation block, and a pick
//! of it counts as an abbreviation pick. Its own process: the user-data
//! handle is process-wide.
#![cfg(feature = "user-data")]

mod common;

use common::{open_user_data, production_lexicon_ready, tl_config};
use protos::engine::{
    composing_request, CandidateMessage, CommitContinuous, CommitOutcome, CommitScript,
    ComposingResponse, FetchAtPos, Start,
};

const HANJI: &str = "我欲食飯";
const TL: &str = "guá beh tsia̍h-pn̄g";

/// The composing requests share one generation, so none resets the buffer.
fn composing(method: composing_request::Method) -> ComposingResponse {
    common::composing(tl_config(false), 7, method, None)
}

/// Composes `raw` and answers its list.
fn listed(raw: &str) -> Vec<CandidateMessage> {
    composing(composing_request::Method::Start(Start {
        text: raw.to_owned(),
    }));
    composing(composing_request::Method::FetchAtPos(FetchAtPos::default()))
        .continuous
        .expect("a list")
        .candidates
}

/// The whole-buffer row of the learned phrase in `rows`.
fn phrase_row<'a>(rows: &'a [CandidateMessage], raw: &str) -> Option<&'a CandidateMessage> {
    rows.iter().find(|row| {
        row.hanji.as_deref() == Some(HANJI)
            && row.canonical_tl == TL
            && row.consumed_span_end as usize == raw.len()
    })
}

// trace: `derive_abbrev("guá beh tsia̍h-pn̄g")` — one leading spelling unit
// per syllable, `ts` whole (`derivation.rs` ABBREV_INITIALS) → `g b ts p` =
// `gbtsp`; `gbts` is a strict prefix of the face, which the exact match
// never reaches (§46 "Exact, not prefix").
#[test]
fn a_learned_phrase_is_listed_and_picked_through_its_abbreviation() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    open_user_data(directory.path());
    let stores = common::user_data_stores();
    stores.learned_phrases.learn_phrase(HANJI, TL);
    // Flush the queued write before the fetch reads it.
    stores.learned_phrases.all_rows();

    assert!(
        phrase_row(&listed("gbts"), "gbts").is_none(),
        "a prefix of the face reaches nothing"
    );
    let rows = listed("gbtsp");
    let row = phrase_row(&rows, "gbtsp")
        .unwrap_or_else(|| panic!("`gbtsp` lists {HANJI} {TL}: {rows:?}"));

    let committed = composing(composing_request::Method::CommitContinuous(
        CommitContinuous {
            canonical_text: row.display_text.clone(),
            association_tl: row.canonical_tl.clone(),
            hanji: row.hanji.clone(),
            consumed_bytes: row.consumed_span_end,
            syllable_count: row.syllable_count,
            script: CommitScript::Lead as i32,
            roman: row.roman.clone(),
            listing_token: None,
        },
    ));
    assert_eq!(
        committed.commit.map(|commit| commit.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    let counts = stores
        .frequency
        .all_rows()
        .unwrap()
        .into_iter()
        .find(|row| row.word == HANJI && row.tl == TL)
        .map(|row| (row.count, row.abbrev_count));
    assert_eq!(counts, Some((1, 1)), "an abbreviation pick");
    let learn_count = stores
        .learned_phrases
        .all_rows()
        .unwrap()
        .into_iter()
        .find(|row| row.hanji == HANJI && row.canonical_tl == TL)
        .map(|row| row.learn_count);
    assert_eq!(learn_count, Some(2), "the pick touches the phrase");
}
