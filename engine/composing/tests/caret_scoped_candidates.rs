//! INVARIANT_COMPOSING_CARET_SCOPED_CANDIDATES (`docs/architecture/behavioral-invariants.md` §67):
//! Full `FetchAtPos` + `CommitContinuous` round-trips for caret-scoped
//! candidate listing, in-composition reselection, un-nailing via
//! `MoveCaret(Left)` and `DeleteBackward`, atomic `EditBoundaryBeforeSuffix`,
//! and isolation from desktop TPS `hanji_conversion`.

use std::path::PathBuf;

use composing::api::{CaretDirection, CommitScript, Phase};
use composing::{requests, Engine, Intent, ListContext, WordListStart};
use protos::engine::effect::Kind;
use protos::engine::{AppConfig, CandidateMessage, CommitOutcome, ComposingResponse};
use test_support::{engine_install_lock, fst_entry, write_fst_set, write_temp};

use crate::common::{
    build_syllables_fst, build_tkdb_v4, commit_text, config_converting, config_tl, effect_kinds,
    empty_association_bin, install_lexicon, pick_of, Fetch, Row,
};

/// Hermetic fixture rows. Strict-prefix controls are included for every
/// multi-letter syllable tested (`gu` for `gua`, `be` for `beh`, `ko` for
/// `kong`, `so` for `soo`, plus `soo` + `i` as the `si` abbreviation source).
const FIXTURE_ROWS: &[Row] = &[
    Row {
        toneless_key: "gua",
        hanji: "我",
        tl: "guá",
        syll: 1,
        freq: 1000,
    },
    Row {
        toneless_key: "gua",
        hanji: "外",
        tl: "guā",
        syll: 1,
        freq: 500,
    },
    // Strict-prefix control for `gua`.
    Row {
        toneless_key: "gu",
        hanji: "牛",
        tl: "gû",
        syll: 1,
        freq: 250,
    },
    Row {
        toneless_key: "beh",
        hanji: "欲",
        tl: "beh",
        syll: 1,
        freq: 900,
    },
    // Strict-prefix control for `beh`.
    Row {
        toneless_key: "be",
        hanji: "馬",
        tl: "bé",
        syll: 1,
        freq: 100,
    },
    Row {
        toneless_key: "la",
        hanji: "啦",
        tl: "la",
        syll: 1,
        freq: 400,
    },
    Row {
        toneless_key: "li",
        hanji: "你",
        tl: "lí",
        syll: 1,
        freq: 800,
    },
    Row {
        toneless_key: "kong",
        hanji: "講",
        tl: "kóng",
        syll: 1,
        freq: 700,
    },
    // Strict-prefix control for `kong`.
    Row {
        toneless_key: "ko",
        hanji: "哥",
        tl: "ko",
        syll: 1,
        freq: 150,
    },
    Row {
        toneless_key: "si",
        hanji: "是",
        tl: "sī",
        syll: 1,
        freq: 1000,
    },
    Row {
        toneless_key: "si",
        hanji: "死",
        tl: "sí",
        syll: 1,
        freq: 900,
    },
    Row {
        toneless_key: "si",
        hanji: "詩",
        tl: "si",
        syll: 1,
        freq: 50,
    },
    Row {
        toneless_key: "si",
        hanji: "絲",
        tl: "si",
        syll: 1,
        freq: 40,
    },
    Row {
        toneless_key: "sooi",
        hanji: "所以",
        tl: "sóo-í",
        syll: 2,
        freq: 200,
    },
    Row {
        toneless_key: "soo",
        hanji: "鎖",
        tl: "sóo",
        syll: 1,
        freq: 60,
    },
    // Strict-prefix control for `soo`.
    Row {
        toneless_key: "so",
        hanji: "嫂",
        tl: "só",
        syll: 1,
        freq: 120,
    },
    Row {
        toneless_key: "i",
        hanji: "伊",
        tl: "i",
        syll: 1,
        freq: 300,
    },
];

const SYLLABLE_SAMPLES: &[&str] = &[
    "gua2", "gua7", "gu5", "beh", "be2", "la", "li2", "kong2", "ko", "si7", "si2", "si", "soo2",
    "so2", "i2",
];

fn build_combined_fst(rows: &[Row]) -> PathBuf {
    let mut entries = Vec::with_capacity(rows.len() * 6);
    for (idx, row) in rows.iter().enumerate() {
        let rowid = (idx + 1) as u32;
        entries.push(fst_entry(b"tl:", row.toneless_key, rowid));
        if !row.hanji.is_empty() {
            entries.push(fst_entry(b"hanzi:", row.hanji, rowid));
        }
        let tps_notone = phonetics::tps_notone_from_tl(row.tl);
        if !tps_notone.is_empty() {
            entries.push(fst_entry(b"tps:", &tps_notone, rowid));
        }
        let tps_num = phonetics::tps_num_from_tl(row.tl);
        if !tps_num.is_empty() {
            entries.push(fst_entry(b"tps:", &tps_num, rowid));
        }
        let tl_abbrev = phonetics::derive_abbrev(row.tl);
        if !tl_abbrev.is_empty() {
            entries.push(fst_entry(b"tl-abbrev:", &tl_abbrev, rowid));
        }
        let tps_abbrev = phonetics::tps_abbrev_from_tl(row.tl);
        if !tps_abbrev.is_empty() {
            entries.push(fst_entry(b"tps-abbrev:", &tps_abbrev, rowid));
        }
    }
    write_fst_set("caret-scoped.fst", entries)
}

fn install_fixture() {
    let fst = build_combined_fst(FIXTURE_ROWS);
    let dict = write_temp("caret-scoped-dict.bin", &build_tkdb_v4(FIXTURE_ROWS));
    let assoc = write_temp("caret-scoped-assoc.bin", &empty_association_bin());
    let syllables = build_syllables_fst(SYLLABLE_SAMPLES);
    install_lexicon(&fst, &dict, &assoc, &syllables);
}

fn fetch_candidates(engine: &mut Engine, cfg: &AppConfig) -> Vec<CandidateMessage> {
    requests::apply(Fetch::default().intent(), engine, cfg)
        .continuous
        .expect("continuous carrier present")
        .candidates
}

fn find_hanji<'a>(candidates: &'a [CandidateMessage], hanji: &str) -> &'a CandidateMessage {
    candidates
        .iter()
        .find(|c| c.hanji.as_deref() == Some(hanji))
        .unwrap_or_else(|| panic!("expected {hanji} in {candidates:?}"))
}

fn move_left_n(engine: &mut Engine, n: usize, cfg: &AppConfig) -> ComposingResponse {
    let mut last = engine.snapshot(cfg);
    for _ in 0..n {
        last = engine.apply(
            Intent::MoveCaret {
                direction: Some(CaretDirection::Left),
            },
            cfg,
        );
    }
    last
}

fn phase_caret(engine: &Engine) -> (String, usize, Vec<String>) {
    match engine.snapshot_state().phase {
        Phase::Continuous {
            raw, caret, nailed, ..
        } => (
            raw,
            caret,
            nailed.into_iter().map(|s| s.display_text).collect(),
        ),
        Phase::Idle => panic!("expected Continuous"),
    }
}

#[test]
fn invariant_composing_caret_scoped_candidates_mid_tail_prefix_pick_continues_with_suffix() {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_tl();

    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "guabehlalikong".into(),
        },
        &cfg,
    );
    // Move caret to `gua|behlalikong` (raw_caret = 3).
    let moved = move_left_n(&mut engine, "behlalikong".len(), &cfg);
    assert_eq!(
        effect_kinds(&moved.effect),
        vec!["UpdatePreedit", "RefreshCandidates"]
    );
    assert_eq!(moved.preedit.as_ref().unwrap().raw_caret, 3);

    // FetchAtPos lists only `gua` (no `beh`/`be` suffix leakage).
    let listed = fetch_candidates(&mut engine, &cfg);
    assert!(listed.iter().any(|c| c.hanji.as_deref() == Some("我")));
    assert!(listed.iter().any(|c| c.hanji.as_deref() == Some("外")));
    assert!(listed.iter().all(|c| c.consumed_span_end <= 3));
    assert!(!listed.iter().any(|c| c.hanji.as_deref() == Some("欲")));

    // Completing the scoped prefix (`consumed_bytes == caret == 3`) advances
    // the caret to the end of `behlalikong` so the user converts the suffix
    // rather than immediately re-entering LastNailedSegment.
    let gua = find_hanji(&listed, "我").clone();
    let resp = engine.apply(pick_of(&gua, CommitScript::Hanji), &cfg);
    assert_eq!(
        resp.commit.as_ref().unwrap().outcome,
        CommitOutcome::Nailed as i32
    );
    assert_eq!(
        effect_kinds(&resp.effect),
        vec!["UpdatePreedit", "RefreshCandidates"]
    );
    assert_eq!(
        phase_caret(&engine),
        ("behlalikong".into(), 11, vec!["我".into()])
    );
    assert_eq!(
        engine.pending_snapshot(&cfg).context,
        ListContext::Word("我".into(), "guá".into())
    );
    assert_eq!(engine.pending_snapshot(&cfg).listed_raw, "behlalikong");

    // Follow-up fetch lists the right suffix (not `我`).
    let suffix_list = fetch_candidates(&mut engine, &cfg);
    assert!(suffix_list.iter().any(|c| c.hanji.as_deref() == Some("欲")));
    assert!(!suffix_list.iter().any(|c| c.hanji.as_deref() == Some("馬")));

    // Backspace deletes from the end of `behlalikong` (`g`).
    let bs = engine.apply(Intent::DeleteBackward, &cfg);
    assert_eq!(bs.preedit.as_ref().unwrap().raw_input, "behlalikon");
    assert_eq!(bs.preedit.as_ref().unwrap().raw_caret, 10);
}

#[test]
fn invariant_composing_caret_scoped_candidates_partial_prefix_pick_keeps_remaining_scope() {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_tl();

    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "guabehlalikong".into(),
        },
        &cfg,
    );
    // Caret at `guabeh|lalikong` (raw_caret = 6).
    move_left_n(&mut engine, "lalikong".len(), &cfg);
    let listed = fetch_candidates(&mut engine, &cfg);
    assert!(listed.iter().all(|c| c.consumed_span_end <= 6));
    assert!(listed.iter().any(|c| c.hanji.as_deref() == Some("我欲")));
    assert!(!listed.iter().any(|c| c.hanji.as_deref() == Some("馬")));

    // Partial pick `我` (3 bytes out of 6) leaves caret at 3 (`我beh|lalikong`).
    let gua = find_hanji(&listed, "我").clone();
    assert_eq!(gua.consumed_span_end, 3);
    engine.apply(pick_of(&gua, CommitScript::Hanji), &cfg);
    assert_eq!(
        phase_caret(&engine),
        ("behlalikong".into(), 3, vec!["我".into()])
    );

    // Follow-up fetch lists `beh` only, with context `我`.
    let beh_list = fetch_candidates(&mut engine, &cfg);
    assert!(beh_list.iter().all(|c| c.consumed_span_end <= 3));
    assert!(beh_list.iter().any(|c| c.hanji.as_deref() == Some("欲")));
    assert!(!beh_list.iter().any(|c| c.hanji.as_deref() == Some("馬")));
    assert!(!beh_list.iter().any(|c| c.hanji.as_deref() == Some("啦")));

    // Picking `欲` finishes the remaining scope (`3 == 3`), jumping caret to end of `lalikong`.
    let beh = find_hanji(&beh_list, "欲").clone();
    engine.apply(pick_of(&beh, CommitScript::Hanji), &cfg);
    assert_eq!(
        phase_caret(&engine),
        ("lalikong".into(), 8, vec!["我".into(), "欲".into()])
    );
}

#[test]
fn invariant_composing_caret_scoped_candidates_caret_zero_without_nailed_is_empty() {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_tl();

    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "guabeh".into(),
        },
        &cfg,
    );
    engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Start),
        },
        &cfg,
    );
    assert_eq!(phase_caret(&engine), ("guabeh".into(), 0, vec![]));

    let listed = fetch_candidates(&mut engine, &cfg);
    assert!(listed.is_empty(), "expected empty list at |guabeh");

    // Out-of-scope pick is ignored.
    let ignored = engine.apply(
        Intent::CommitContinuous {
            canonical_text: "我".into(),
            association_tl: "guá".into(),
            hanji: Some("我".into()),
            consumed_bytes: 3,
            syllable_count: 1,
            script: Some(CommitScript::Hanji),
            roman: "guá".into(),
            listing_token: None,
        },
        &cfg,
    );
    assert_eq!(
        ignored.commit.as_ref().unwrap().outcome,
        CommitOutcome::Ignored as i32
    );

    // Backspace is a no-op when nothing precedes the caret and nothing is nailed.
    let bs = engine.apply(Intent::DeleteBackward, &cfg);
    assert!(bs.effect.is_empty());
    assert!(bs.is_composing);

    // Enter still commits the whole composition.
    let committed = engine.apply(Intent::CommitRaw, &cfg);
    assert_eq!(commit_text(&committed).as_deref(), Some("guabeh"));
    assert!(!committed.is_composing);
}

#[test]
fn invariant_composing_caret_scoped_candidates_mode_uses_listed_slice_only() {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_tl();

    // TL prefix before TPS suffix: listed slice `gua` stays TL.
    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "guaㄒㄧˋ".into(),
        },
        &cfg,
    );
    move_left_n(&mut engine, "ㄒㄧˋ".chars().count(), &cfg);
    assert_eq!(phase_caret(&engine).1, 3);
    let listed = fetch_candidates(&mut engine, &cfg);
    assert!(listed.iter().any(|c| c.hanji.as_deref() == Some("我")));

    // TPS prefix before Latin suffix: listed slice `ㄒㄧˋ` upgrades to TPS.
    let mut tps_prefix = Engine::new();
    tps_prefix.apply(
        Intent::Start {
            text: "ㄒㄧˋgua".into(),
        },
        &cfg,
    );
    move_left_n(&mut tps_prefix, 3, &cfg);
    let listed_tps = fetch_candidates(&mut tps_prefix, &cfg);
    assert!(listed_tps.iter().any(|c| c.hanji.as_deref() == Some("死")));
    assert!(!listed_tps.iter().any(|c| c.hanji.as_deref() == Some("我")));
}

#[test]
fn invariant_composing_caret_scoped_candidates_abbrev_basis_and_reselection() {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_tl();

    // Caret-scoped abbreviation pick in `si|beh`.
    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "sibeh".into(),
        },
        &cfg,
    );
    move_left_n(&mut engine, 3, &cfg);
    let listed = fetch_candidates(&mut engine, &cfg);
    let sooi = find_hanji(&listed, "所以").clone();
    assert_eq!(sooi.consumed_span_end, 2);

    // Moving caret away invalidates the abbreviation listing record.
    let mut moved = engine.clone();
    moved.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Left),
        },
        &cfg,
    );
    let stale_pick = moved.apply_learning(pick_of(&sooi, CommitScript::Hanji), &cfg);
    assert_eq!(
        stale_pick.response.commit.as_ref().unwrap().outcome,
        CommitOutcome::Ignored as i32
    );

    // Picking at the matching caret scope counts as an abbreviation pick and jumps to end of `beh`.
    let applied = engine.apply_learning(pick_of(&sooi, CommitScript::Hanji), &cfg);
    assert!(applied.learning.usage.unwrap().abbreviation);
    assert_eq!(phase_caret(&engine), ("beh".into(), 3, vec!["所以".into()]));

    // Move back to `所以|beh` (`LastNailedSegment`), fetch, and repick `所以` as abbreviation.
    engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Start),
        },
        &cfg,
    );
    let reselect = fetch_candidates(&mut engine, &cfg);
    let sooi_again = find_hanji(&reselect, "所以").clone();
    let repicked = engine.apply_learning(pick_of(&sooi_again, CommitScript::Hanji), &cfg);
    assert!(repicked.learning.usage.unwrap().abbreviation);
    assert_eq!(phase_caret(&engine), ("beh".into(), 3, vec!["所以".into()]));
}

#[test]
fn invariant_composing_caret_scoped_candidates_reselect_with_suffix_and_multiword() {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_tl();

    // Single-word nailed segment with suffix: `我|behlalikong` -> repick `外` -> `外behlalikong|`.
    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "guabehlalikong".into(),
        },
        &cfg,
    );
    move_left_n(&mut engine, "behlalikong".len(), &cfg);
    let gua = find_hanji(&fetch_candidates(&mut engine, &cfg), "我").clone();
    engine.apply(pick_of(&gua, CommitScript::Hanji), &cfg);

    engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Start),
        },
        &cfg,
    );
    assert_eq!(
        phase_caret(&engine),
        ("behlalikong".into(), 0, vec!["我".into()])
    );
    assert_eq!(engine.pending_snapshot(&cfg).listed_raw, "gua");
    assert_eq!(
        engine.pending_snapshot(&cfg).context,
        ListContext::Committed
    );

    let reselect = fetch_candidates(&mut engine, &cfg);
    assert!(reselect.iter().all(|c| c.consumed_span_end <= 3));
    assert!(!reselect.iter().any(|c| c.hanji.as_deref() == Some("欲")));
    let gua_alt = find_hanji(&reselect, "外").clone();
    engine.apply(pick_of(&gua_alt, CommitScript::Hanji), &cfg);
    assert_eq!(
        phase_caret(&engine),
        ("behlalikong".into(), 11, vec!["外".into()])
    );
    assert_eq!(
        engine.pending_snapshot(&cfg).context,
        ListContext::Word("外".into(), "guā".into())
    );

    // Multi-word nailed segment reselection (`我欲|lalikong`): sentence synth `我欲`
    // stays available, and partial repick `我` yields `我beh|lalikong`.
    let mut multi = Engine::new();
    multi.apply(
        Intent::Start {
            text: "guabehlalikong".into(),
        },
        &cfg,
    );
    move_left_n(&mut multi, "lalikong".len(), &cfg);
    let guabeh = find_hanji(&fetch_candidates(&mut multi, &cfg), "我欲").clone();
    multi.apply(pick_of(&guabeh, CommitScript::Hanji), &cfg);
    assert_eq!(
        phase_caret(&multi),
        ("lalikong".into(), 8, vec!["我欲".into()])
    );

    multi.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Start),
        },
        &cfg,
    );
    let reselect_multi = fetch_candidates(&mut multi, &cfg);
    assert!(reselect_multi
        .iter()
        .any(|c| c.hanji.as_deref() == Some("我欲")));
    let partial = find_hanji(&reselect_multi, "我").clone();
    multi.apply(pick_of(&partial, CommitScript::Hanji), &cfg);
    assert_eq!(
        phase_caret(&multi),
        ("behlalikong".into(), 3, vec!["我".into()])
    );
    let after_partial = fetch_candidates(&mut multi, &cfg);
    assert!(after_partial
        .iter()
        .any(|c| c.hanji.as_deref() == Some("欲")));
    assert!(after_partial.iter().all(|c| c.consumed_span_end <= 3));
}

#[test]
fn invariant_composing_caret_scoped_candidates_all_nailed_empty_tail_reselect_and_finalize() {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_tl();

    // Wait: to land in all-nailed empty tail (`我|`), nail `我` from `guabeh`
    // and delete `beh` down to `""`.
    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "guabeh".into(),
        },
        &cfg,
    );
    let gua = find_hanji(&fetch_candidates(&mut engine, &cfg), "我").clone();
    engine.apply(pick_of(&gua, CommitScript::Hanji), &cfg);
    for _ in 0..3 {
        engine.apply(Intent::DeleteBackward, &cfg);
    }
    assert_eq!(phase_caret(&engine), ("".into(), 0, vec!["我".into()]));

    let reselect = fetch_candidates(&mut engine, &cfg);
    let gua_alt = find_hanji(&reselect, "外").clone();
    let applied = engine.apply_learning(pick_of(&gua_alt, CommitScript::Hanji), &cfg);
    assert!(!applied.response.is_composing);
    assert_eq!(commit_text(&applied.response).as_deref(), Some("外"));
    assert_eq!(
        applied.response.commit.as_ref().unwrap().outcome,
        CommitOutcome::Finalized as i32
    );
    assert!(applied
        .response
        .effect
        .iter()
        .any(|e| matches!(e.kind, Some(Kind::NextWordWordSelected(_)))));
    assert_eq!(
        applied
            .learning
            .usage
            .as_ref()
            .map(|u| u.display_text.as_str()),
        Some("外")
    );

    // Multi-word all-nailed empty tail (`我欲|`): partial repick `我` stays composing (`我beh|`).
    let mut multi = Engine::new();
    multi.apply(
        Intent::Start {
            text: "guabehla".into(),
        },
        &cfg,
    );
    move_left_n(&mut multi, "la".len(), &cfg);
    let guabeh = find_hanji(&fetch_candidates(&mut multi, &cfg), "我欲").clone();
    multi.apply(pick_of(&guabeh, CommitScript::Hanji), &cfg);
    multi.apply(Intent::DeleteBackward, &cfg);
    multi.apply(Intent::DeleteBackward, &cfg);
    assert_eq!(phase_caret(&multi), ("".into(), 0, vec!["我欲".into()]));

    let reselect_multi = fetch_candidates(&mut multi, &cfg);
    let partial = find_hanji(&reselect_multi, "我").clone();
    let resp = multi.apply(pick_of(&partial, CommitScript::Hanji), &cfg);
    assert!(resp.is_composing);
    assert_eq!(
        resp.commit.as_ref().unwrap().outcome,
        CommitOutcome::Nailed as i32
    );
    assert_eq!(phase_caret(&multi), ("beh".into(), 3, vec!["我".into()]));
}

#[test]
fn invariant_composing_caret_scoped_candidates_unnail_via_left_and_backspace() {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_tl();

    // Un-nail via MoveCaret(Left) from `我|beh` -> `gua|beh`, NextWordClear emitted.
    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "guabeh".into(),
        },
        &cfg,
    );
    let gua = find_hanji(&fetch_candidates(&mut engine, &cfg), "我").clone();
    engine.apply(pick_of(&gua, CommitScript::Hanji), &cfg);
    engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Start),
        },
        &cfg,
    );
    let unnailed = engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Left),
        },
        &cfg,
    );
    assert_eq!(
        effect_kinds(&unnailed.effect),
        vec![
            "NextWordClearForNewComposing",
            "UpdatePreedit",
            "RefreshCandidates"
        ]
    );
    assert_eq!(phase_caret(&engine), ("guabeh".into(), 3, vec![]));
    let listed = fetch_candidates(&mut engine, &cfg);
    assert!(listed.iter().any(|c| c.hanji.as_deref() == Some("我")));
    assert!(!listed.iter().any(|c| c.hanji.as_deref() == Some("欲")));

    // Un-nail via MoveCaret(Left) from all-nailed `我|` -> `gua|`.
    let mut empty_tail = Engine::new();
    empty_tail.apply(
        Intent::Start {
            text: "guabeh".into(),
        },
        &cfg,
    );
    let gua = find_hanji(&fetch_candidates(&mut empty_tail, &cfg), "我").clone();
    empty_tail.apply(pick_of(&gua, CommitScript::Hanji), &cfg);
    for _ in 0..3 {
        empty_tail.apply(Intent::DeleteBackward, &cfg);
    }
    let unnailed_empty = empty_tail.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Left),
        },
        &cfg,
    );
    assert_eq!(
        effect_kinds(&unnailed_empty.effect),
        vec![
            "NextWordClearForNewComposing",
            "UpdatePreedit",
            "RefreshCandidates"
        ]
    );
    assert_eq!(phase_caret(&empty_tail), ("gua".into(), 3, vec![]));

    // Un-nail via DeleteBackward from `我|beh` -> `gua|beh`, second Backspace -> `gu|beh`.
    let mut bs_engine = Engine::new();
    bs_engine.apply(
        Intent::Start {
            text: "guabeh".into(),
        },
        &cfg,
    );
    let gua = find_hanji(&fetch_candidates(&mut bs_engine, &cfg), "我").clone();
    bs_engine.apply(pick_of(&gua, CommitScript::Hanji), &cfg);
    bs_engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Start),
        },
        &cfg,
    );
    let first_bs = bs_engine.apply(Intent::DeleteBackward, &cfg);
    assert_eq!(
        effect_kinds(&first_bs.effect),
        vec![
            "NextWordClearForNewComposing",
            "UpdatePreedit",
            "RefreshCandidates"
        ]
    );
    assert_eq!(phase_caret(&bs_engine), ("guabeh".into(), 3, vec![]));
    let second_bs = bs_engine.apply(Intent::DeleteBackward, &cfg);
    assert_eq!(
        effect_kinds(&second_bs.effect),
        vec!["UpdatePreedit", "RefreshCandidates"]
    );
    assert_eq!(phase_caret(&bs_engine), ("gubeh".into(), 2, vec![]));
}

#[test]
fn invariant_composing_caret_scoped_candidates_atomic_edit_boundary_before_suffix() {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_tl();

    // Idle is a no-op.
    let mut idle = Engine::new();
    let resp = idle.apply(
        Intent::EditBoundaryBeforeSuffix {
            suffix: "ang5".into(),
            remove: false,
        },
        &cfg,
    );
    assert!(resp.effect.is_empty());
    assert!(!resp.is_composing);

    // Split and undo preserve nailed segments and emit one UpdatePreedit + RefreshCandidates.
    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "guatho2ang5".into(),
        },
        &cfg,
    );
    move_left_n(&mut engine, "tho2ang5".len(), &cfg);
    let gua = find_hanji(&fetch_candidates(&mut engine, &cfg), "我").clone();
    engine.apply(pick_of(&gua, CommitScript::Hanji), &cfg);
    assert_eq!(
        phase_caret(&engine),
        ("tho2ang5".into(), 8, vec!["我".into()])
    );

    // Move caret into the middle first; atomic edit places it back at end.
    move_left_n(&mut engine, 3, &cfg);
    let split = engine.apply(
        Intent::EditBoundaryBeforeSuffix {
            suffix: "ang5".into(),
            remove: false,
        },
        &cfg,
    );
    assert_eq!(
        effect_kinds(&split.effect),
        vec!["UpdatePreedit", "RefreshCandidates"]
    );
    assert_eq!(
        phase_caret(&engine),
        ("tho2-ang5".into(), 9, vec!["我".into()])
    );
    assert_eq!(split.preedit.as_ref().unwrap().raw_caret, 9);

    let undo = engine.apply(
        Intent::EditBoundaryBeforeSuffix {
            suffix: "ang5".into(),
            remove: true,
        },
        &cfg,
    );
    assert_eq!(
        effect_kinds(&undo.effect),
        vec!["UpdatePreedit", "RefreshCandidates"]
    );
    assert_eq!(
        phase_caret(&engine),
        ("tho2ang5".into(), 8, vec!["我".into()])
    );
    assert_eq!(undo.preedit.as_ref().unwrap().raw_caret, 8);

    // Removing without a preceding `-`, or mismatched suffix, is a no-op.
    let missing_dash = engine.apply(
        Intent::EditBoundaryBeforeSuffix {
            suffix: "ang5".into(),
            remove: true,
        },
        &cfg,
    );
    assert!(missing_dash.effect.is_empty());
    let wrong_suffix = engine.apply(
        Intent::EditBoundaryBeforeSuffix {
            suffix: "zzz".into(),
            remove: false,
        },
        &cfg,
    );
    assert!(wrong_suffix.effect.is_empty());

    // Empty suffix is a no-op.
    let empty_suffix = engine.apply(
        Intent::EditBoundaryBeforeSuffix {
            suffix: String::new(),
            remove: false,
        },
        &cfg,
    );
    assert!(empty_suffix.effect.is_empty());
    assert_eq!(
        phase_caret(&engine),
        ("tho2ang5".into(), 8, vec!["我".into()])
    );

    // Multibyte UTF-8 / TPS suffix (`ㄅㄚ`, 6 bytes / 2 chars).
    let mut tps = Engine::new();
    let mut cfg_tps = config_tl();
    cfg_tps.input_mode = "tps".into();
    tps.apply(
        Intent::Start {
            text: "ㄅㄚㄅㄚ".into(),
        },
        &cfg_tps,
    );
    move_left_n(&mut tps, 1, &cfg_tps);
    let tps_split = tps.apply(
        Intent::EditBoundaryBeforeSuffix {
            suffix: "ㄅㄚ".into(),
            remove: false,
        },
        &cfg_tps,
    );
    assert_eq!(
        effect_kinds(&tps_split.effect),
        vec!["UpdatePreedit", "RefreshCandidates"]
    );
    assert_eq!(
        phase_caret(&tps),
        ("ㄅㄚ-ㄅㄚ".into(), "ㄅㄚ-ㄅㄚ".len(), vec![])
    );
    assert_eq!(
        tps_split.preedit.as_ref().unwrap().raw_caret,
        "ㄅㄚ-ㄅㄚ".len() as u32
    );

    let tps_undo = tps.apply(
        Intent::EditBoundaryBeforeSuffix {
            suffix: "ㄅㄚ".into(),
            remove: true,
        },
        &cfg_tps,
    );
    assert_eq!(
        effect_kinds(&tps_undo.effect),
        vec!["UpdatePreedit", "RefreshCandidates"]
    );
    assert_eq!(
        phase_caret(&tps),
        ("ㄅㄚㄅㄚ".into(), "ㄅㄚㄅㄚ".len(), vec![])
    );
    assert_eq!(
        tps_undo.preedit.as_ref().unwrap().raw_caret,
        "ㄅㄚㄅㄚ".len() as u32
    );
}

fn fetch_with_token(engine: &mut Engine, config: &AppConfig) -> (Vec<CandidateMessage>, u64) {
    let resp = requests::apply(Fetch::default().intent(), engine, config);
    let continuous = resp.continuous.expect("expected continuous response");
    (continuous.candidates, continuous.listing_token)
}

fn pick_of_with_token(row: &CandidateMessage, script: CommitScript, token: u64) -> Intent {
    Intent::CommitContinuous {
        canonical_text: row.display_text.clone(),
        association_tl: row.canonical_tl.clone(),
        hanji: row.hanji.clone(),
        consumed_bytes: row.consumed_span_end as usize,
        syllable_count: row.syllable_count as u8,
        script: Some(script),
        roman: row.roman.clone(),
        listing_token: Some(token),
    }
}

#[test]
fn invariant_composing_caret_scoped_candidates_rejects_stale_pick_with_equal_length_after_caret_move(
) {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_tl();

    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "guabeh".into(),
        },
        &cfg,
    );
    move_left_n(&mut engine, "beh".len(), &cfg);
    let gua = find_hanji(&fetch_candidates(&mut engine, &cfg), "我").clone();
    engine.apply(pick_of(&gua, CommitScript::Hanji), &cfg);
    assert_eq!(phase_caret(&engine), ("beh".into(), 3, vec!["我".into()]));

    // Fetch at `我beh|`: record listing token and pick `欲` (consumed_span_end == 3).
    let (tail_list, stale_token) = fetch_with_token(&mut engine, &cfg);
    assert_ne!(stale_token, 0);
    let beh = find_hanji(&tail_list, "欲").clone();
    assert_eq!(beh.consumed_span_end, 3);

    // Move caret to `我|beh` (nailed `gua` also has len == 3, unrelated reading).
    engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Start),
        },
        &cfg,
    );
    assert_eq!(phase_caret(&engine), ("beh".into(), 0, vec!["我".into()]));

    // Stale tap carrying `我beh|`'s token must be ignored with zero mutation/usage.
    let stale_applied = engine.apply_learning(
        pick_of_with_token(&beh, CommitScript::Hanji, stale_token),
        &cfg,
    );
    assert_eq!(
        stale_applied.response.commit.as_ref().unwrap().outcome,
        CommitOutcome::Ignored as i32
    );
    assert!(stale_applied.response.effect.is_empty());
    assert!(stale_applied.learning.usage.is_none());
    assert_eq!(phase_caret(&engine), ("beh".into(), 0, vec!["我".into()]));

    // Fresh fetch at `我|beh` returns a different token and succeeds.
    let (reselect_list, fresh_token) = fetch_with_token(&mut engine, &cfg);
    assert_ne!(fresh_token, 0);
    assert_ne!(fresh_token, stale_token);
    let kuai = find_hanji(&reselect_list, "外").clone();
    let fresh_applied = engine.apply_learning(
        pick_of_with_token(&kuai, CommitScript::Hanji, fresh_token),
        &cfg,
    );
    assert_eq!(
        fresh_applied.response.commit.as_ref().unwrap().outcome,
        CommitOutcome::Nailed as i32
    );
    assert_eq!(phase_caret(&engine), ("beh".into(), 3, vec!["外".into()]));
}

#[test]
fn invariant_composing_caret_scoped_candidates_rejects_stale_suffix_pick_after_same_display_reselect(
) {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_tl();

    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "sibeh".into(),
        },
        &cfg,
    );
    move_left_n(&mut engine, "beh".len(), &cfg);
    let si_poet = find_hanji(&fetch_candidates(&mut engine, &cfg), "詩").clone();
    engine.apply(pick_of(&si_poet, CommitScript::Roman), &cfg);
    assert_eq!(phase_caret(&engine), ("beh".into(), 3, vec!["si".into()]));

    // Fetch `beh` / `欲` while `詩` is nailed as romanization `si`.
    let (tail_list, stale_token) = fetch_with_token(&mut engine, &cfg);
    assert_ne!(stale_token, 0);
    let beh = find_hanji(&tail_list, "欲").clone();

    // Move to `si|beh` and reselect homophone `絲` as romanization `si`.
    engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Start),
        },
        &cfg,
    );
    let si_silk = find_hanji(&fetch_candidates(&mut engine, &cfg), "絲").clone();
    engine.apply(pick_of(&si_silk, CommitScript::Roman), &cfg);
    assert_eq!(phase_caret(&engine), ("beh".into(), 3, vec!["si".into()]));

    // Fresh token differs because `canonical_text` / `hanji` changed even though
    // `raw_text`, `display_text`, and `is_picked` stayed identical.
    let (_, fresh_token) = fetch_with_token(&mut engine, &cfg);
    assert_ne!(fresh_token, stale_token);

    let stale_applied = engine.apply_learning(
        pick_of_with_token(&beh, CommitScript::Hanji, stale_token),
        &cfg,
    );
    assert_eq!(
        stale_applied.response.commit.as_ref().unwrap().outcome,
        CommitOutcome::Ignored as i32
    );
    assert!(stale_applied.response.effect.is_empty());
    assert!(stale_applied.learning.usage.is_none());
    assert_eq!(phase_caret(&engine), ("beh".into(), 3, vec!["si".into()]));

    // Fresh token commits cleanly.
    let fresh_applied = engine.apply_learning(
        pick_of_with_token(&beh, CommitScript::Hanji, fresh_token),
        &cfg,
    );
    assert_eq!(
        fresh_applied.response.commit.as_ref().unwrap().outcome,
        CommitOutcome::Finalized as i32
    );
}

#[test]
fn desktop_tps_hanji_conversion_stays_on_word_list_start_contract() {
    let _lock = engine_install_lock();
    install_fixture();
    let cfg = config_converting("tps");

    let mut engine = Engine::new();
    for ch in "ㄒㄧˋㄒㄧ ".chars() {
        engine.apply(
            Intent::TpsKey {
                key: ch.to_string(),
            },
            &cfg,
        );
    }
    assert_eq!(engine.word_list_start(&cfg), Some(WordListStart::InTail(8)));

    // Moving left under TPS conversion emits only UpdatePreedit (no RefreshCandidates).
    let moved = engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Left),
        },
        &cfg,
    );
    assert_eq!(effect_kinds(&moved.effect), vec!["UpdatePreedit"]);
    assert_eq!(engine.word_list_start(&cfg), Some(WordListStart::InTail(0)));

    // Pick `是` over 8 bytes -> keeps composing, emits ClearCandidates, never finalizes.
    let listed = fetch_candidates(&mut engine, &cfg);
    let si = find_hanji(&listed, "死").clone();
    let picked = engine.apply(pick_of(&si, CommitScript::Lead), &cfg);
    assert_eq!(
        effect_kinds(&picked.effect),
        vec!["UpdatePreedit", "ClearCandidates"]
    );
    assert!(picked.is_composing);
    assert_eq!(
        picked.commit.as_ref().unwrap().outcome,
        CommitOutcome::Nailed as i32
    );

    // Move left to 0, then left again re-opens with UnnailedCaret::BeforeIt (caret == 0).
    engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Start),
        },
        &cfg,
    );
    let reopened = engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Left),
        },
        &cfg,
    );
    assert_eq!(reopened.preedit.as_ref().unwrap().raw_caret, 0);
    assert_eq!(phase_caret(&engine).1, 0);

    // Backspace at caret 0 with non-empty pending stays a no-op under TPS conversion.
    let bs = engine.apply(Intent::DeleteBackward, &cfg);
    assert!(bs.effect.is_empty());
}
