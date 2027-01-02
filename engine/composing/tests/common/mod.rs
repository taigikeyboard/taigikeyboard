//! Shared helpers for composing integration tests.
//!
//! Each test binary root (`tests/it.rs`, `tests/prod.rs`,
//! `tests/no_lexicon.rs`, see `Cargo.toml`) declares `mod common;` once and
//! its test-file modules reach the helpers as `crate::common` — the helpers
//! never leak into the production crate (same pattern as
//! `engine/lexicon/tests/common/mod.rs`).
//!
//! Only helper *definitions* live here — the composing-shaped fixture
//! builders (`dictionary.fst` / `syllables.fst` families over [`Row`]), the
//! `AppConfig` / `ComposingRequest` constructors, and the `Start →
//! FetchAtPos` driver. Crate-neutral pieces (install lock,
//! temp files, TKDB / TKWA serializers, production artifacts) come from the
//! `test-support` dev-dependency. Every test file keeps its own fixture rows,
//! syllable samples, and assertions.

#![allow(dead_code)] // Different test files use different subsets.

use std::path::{Path, PathBuf};

use composing::api::{CommitScript, Engine};
use composing::{requests, Applied, EngineHandle, Intent, UserRows};
use lexicon::{
    CustomEntry, EngineHandle as LexiconHandle, LearnedEntry, LexiconPaths, SyllableInventory,
};
use phonetics::{canonicalize_poj_syllable, canonicalize_syllable};
use protos::engine::composing_request::Method;
use protos::engine::effect::Kind;
use protos::engine::{
    AppConfig, CandidateMessage, CommitOutcome, CommitResolution, ComposingRequest,
    ComposingResponse, DictionarySourceToggles, Effect, FetchAtPos, Start,
};
use ranking::FrequencyData;
use test_support::{
    build_tkdb, build_tkwa, fst_entry, walker_cost_from_fixture_frequency, write_fst_set, TkdbRow,
    TKDB_VERSION,
};

pub const RANK_NEUTRAL_BITMASK: u16 = 1u16 << 11;

/// One dictionary fixture row. Empty `hanji` ⇒ TAILO (no hanji). `rowid` is
/// the 1-based slice index, shared between `dictionary.bin` (offset-table
/// order) and the `dictionary.fst` keys (`<family>:<key> + 0xFF + rowid_le`).
/// `toneless_key` feeds only the `tl:` family; TPS-only fixtures leave it
/// empty because their families derive from `tl`.
pub struct Row {
    pub toneless_key: &'static str,
    pub hanji: &'static str,
    pub tl: &'static str,
    pub syll: u8,
    pub freq: u32,
}

/// TKDB v4 record layout in the current header (`TKDB_VERSION`): every row rank-neutral with no kautian
/// provenance (subtag 0) and the walker cost its frequency had before E1
/// ([`walker_cost_from_fixture_frequency`]).
pub fn build_tkdb_v4(rows: &[Row]) -> Vec<u8> {
    build_tkdb_v4_costed(rows, |row| walker_cost_from_fixture_frequency(row.freq))
}

/// [`build_tkdb_v4`] with each row's walker cost from `walker_cost`, for
/// fixtures where the corpus cost and the frequency disagree on purpose.
pub fn build_tkdb_v4_costed(rows: &[Row], walker_cost: impl Fn(&Row) -> u16) -> Vec<u8> {
    build_tkdb_v4_rows(rows, |_| RANK_NEUTRAL_BITMASK, walker_cost)
}

/// [`build_tkdb_v4`] with each row's source bitmask from `source_bitmask`,
/// for fixtures that pin the user's dictionary switches. Rows a plain
/// [`build_tkdb_v4`] builds carry [`RANK_NEUTRAL_BITMASK`] (the LKK bit),
/// which [`default_source_toggles`] keeps on.
pub fn build_tkdb_v4_sourced(rows: &[Row], source_bitmask: impl Fn(&Row) -> u16) -> Vec<u8> {
    build_tkdb_v4_rows(rows, source_bitmask, |row| {
        walker_cost_from_fixture_frequency(row.freq)
    })
}

fn build_tkdb_v4_rows(
    rows: &[Row],
    source_bitmask: impl Fn(&Row) -> u16,
    walker_cost: impl Fn(&Row) -> u16,
) -> Vec<u8> {
    let tkdb_rows: Vec<TkdbRow<'_>> = rows
        .iter()
        .map(|row| TkdbRow {
            bitmask: source_bitmask(row),
            frequency: row.freq,
            syllable_count: Some(row.syll),
            kautian_subtag: Some(0),
            walker_cost: Some(walker_cost(row)),
            hanji: row.hanji,
            tl: row.tl,
        })
        .collect();
    build_tkdb(b"TKDB", TKDB_VERSION, &tkdb_rows)
}

/// `dictionary.fst` with the toneless `tl:` family, the `poj:` family
/// (derived per row via `derive_poj_notone`) and the `tps:` family plus its
/// er↔or variant, and for multi-syllable rows the `<family>-abbrev:` acronym
/// key, plus the `hanzi:` family — the same chain as `create_fst.py`. Only
/// the whole-buffer abbreviation lookup (§46) reads the acronym family; the
/// nailed-join compound oracle (`lexicon::compound_hanji_exists`) reads
/// `hanzi:`.
pub fn build_dictionary_fst(rows: &[Row]) -> PathBuf {
    let mut entries: Vec<Vec<u8>> = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let rowid = (idx + 1) as u32;
        entries.push(fst_entry(b"tl:", row.toneless_key, rowid));
        if !row.hanji.is_empty() {
            entries.push(fst_entry(b"hanzi:", row.hanji, rowid));
        }
        if let Some(poj_notone) = derive_poj_notone(row.tl) {
            entries.push(fst_entry(b"poj:", &poj_notone, rowid));
        }
        let tps_notone = phonetics::tps_notone_from_tl(row.tl);
        if !tps_notone.is_empty() {
            entries.push(fst_entry(b"tps:", &tps_notone, rowid));
            let tps_notone_var = phonetics::tps_notone_or_variant(&tps_notone);
            if !tps_notone_var.is_empty() {
                entries.push(fst_entry(b"tps:", &tps_notone_var, rowid));
            }
        }
        // `extract_abbrev` / `extract_tps_abbrev` are "" for one syllable;
        // the acronym face goes to the family's own `*-abbrev:` range (§46).
        for (family, abbrev) in [
            (&b"tl-abbrev:"[..], phonetics::derive_abbrev(row.tl)),
            (&b"poj-abbrev:"[..], phonetics::poj_abbrev_from_tl(row.tl)),
            (&b"tps-abbrev:"[..], phonetics::tps_abbrev_from_tl(row.tl)),
        ] {
            if !abbrev.is_empty() {
                entries.push(fst_entry(family, &abbrev, rowid));
                if family == b"tps-abbrev:" {
                    let var = phonetics::tps_notone_or_variant(&abbrev);
                    if !var.is_empty() {
                        entries.push(fst_entry(family, &var, rowid));
                    }
                }
            }
        }
    }
    write_fst_set("dictionary.fst", entries)
}

/// `dictionary.fst` with the toneless `tl:<tl_notone>` family AND the toned
/// `tl:<tl_num>` family (derived from the display `tl` via
/// `phonetics::normalize_input` — the SAME normalizer the runtime applies to
/// numeric-tone input, so a `tl:tsua2` runtime query byte-matches the fixture
/// key). Production `create_fst.py:127-130` emits both; without the toned
/// keys the explicit-tone filter would have nothing to hit. The toned key is
/// emitted only when the result carries a tone digit (display-unmarked
/// tone-1/4 syllables collapse onto the toneless key).
pub fn build_dictionary_fst_tl_toned(rows: &[Row]) -> PathBuf {
    let mut entries: Vec<Vec<u8>> = Vec::with_capacity(rows.len() * 2);
    for (idx, row) in rows.iter().enumerate() {
        let rowid = (idx + 1) as u32;
        entries.push(fst_entry(b"tl:", row.toneless_key, rowid));
        let tl_num = phonetics::normalize_input(row.tl);
        if tl_num.bytes().any(|b| b.is_ascii_digit()) {
            entries.push(fst_entry(b"tl:", &tl_num, rowid));
        }
    }
    write_fst_set("dictionary.fst", entries)
}

/// Both TPS key families per row (`tps:<tps_notone>` + `tps:<tps_num>`) plus
/// their `er`→`or` variants and `tps-abbrev:` (+ variant) keys, mirroring
/// `create_fst.py` for TPS conversion + abbreviation fixtures.
pub fn build_dictionary_fst_tps_with_abbrev(rows: &[Row]) -> PathBuf {
    let mut entries: Vec<Vec<u8>> = Vec::with_capacity(rows.len() * 4);
    for (idx, row) in rows.iter().enumerate() {
        let rowid = (idx + 1) as u32;
        let tps_notone = phonetics::tps_notone_from_tl(row.tl);
        if !tps_notone.is_empty() {
            entries.push(fst_entry(b"tps:", &tps_notone, rowid));
            let var = phonetics::tps_notone_or_variant(&tps_notone);
            if !var.is_empty() {
                entries.push(fst_entry(b"tps:", &var, rowid));
            }
        }
        let tps_num = phonetics::tps_num_from_tl(row.tl);
        if !tps_num.is_empty() {
            entries.push(fst_entry(b"tps:", &tps_num, rowid));
            let var = phonetics::tps_notone_or_variant(&tps_num);
            if !var.is_empty() {
                entries.push(fst_entry(b"tps:", &var, rowid));
            }
        }
        let abbrev = phonetics::tps_abbrev_from_tl(row.tl);
        if !abbrev.is_empty() {
            entries.push(fst_entry(b"tps-abbrev:", &abbrev, rowid));
            let var = phonetics::tps_notone_or_variant(&abbrev);
            if !var.is_empty() {
                entries.push(fst_entry(b"tps-abbrev:", &var, rowid));
            }
        }
    }
    write_fst_set("dictionary-tps-abbrev.fst", entries)
}

/// Both TPS key families per row (`tps:<tps_notone>` + `tps:<tps_num>`),
/// mirroring `create_fst.py:126-141`. For a tone-1 or tone-4 row the two are
/// byte-identical (no mark to add) and dedupe to one key.
pub fn build_dictionary_fst_tps(rows: &[Row]) -> PathBuf {
    let mut entries: Vec<Vec<u8>> = Vec::with_capacity(rows.len() * 2);
    for (idx, row) in rows.iter().enumerate() {
        let rowid = (idx + 1) as u32;
        entries.push(fst_entry(
            b"tps:",
            &phonetics::tps_notone_from_tl(row.tl),
            rowid,
        ));
        entries.push(fst_entry(
            b"tps:",
            &phonetics::tps_num_from_tl(row.tl),
            rowid,
        ));
    }
    write_fst_set("dictionary-tps.fst", entries)
}

/// Derive `poj_notone` from `record.tl` at fixture-build time, mirroring the
/// production `dictionary/build/create_fst.py:124-127` pipeline (TL display
/// → POJ display → per-syllable `canonicalize_poj_syllable` → concat).
/// Returns `None` when any non-empty syllable fails phonotactic gating (the
/// production pipeline would have omitted that row's POJ keys).
pub fn derive_poj_notone(tl_display: &str) -> Option<String> {
    let poj_display = phonetics::api::tl_display_to_poj_display(tl_display);
    let mut out = String::new();
    for token in poj_display.split(['-', ' ']) {
        if token.is_empty() {
            continue;
        }
        let (toneless, _) = canonicalize_poj_syllable(token)?;
        out.push_str(&toneless);
    }
    (!out.is_empty()).then_some(out)
}

/// Tagged-single-FST syllable keys for one canonical syllable: the toned key
/// (when `tone` is non-empty) plus the toneless key — the per-row dual emit
/// of the production `create_syllables_fst.py`.
fn push_syllable_keys(keys: &mut Vec<String>, family: &str, canonical: &str, tone: &str) {
    if tone.is_empty() {
        keys.push(format!("{family}:{canonical}"));
    } else {
        keys.push(format!("{family}:{canonical}{tone}"));
        keys.push(format!("{family}:{canonical}"));
    }
}

/// `tl:` family keys for TL samples (POJ→TL fold + nasal/o-dot ASCII fold via
/// `canonicalize_syllable`). `.expect()` (not silent skip) so a wrong
/// grounding assumption fails loudly.
pub fn tl_syllable_keys(samples: &[&str]) -> Vec<String> {
    let mut keys = Vec::new();
    for s in samples {
        let (canonical, tone) = canonicalize_syllable(s)
            .unwrap_or_else(|| panic!("tl sample {s:?} failed canonicalize_syllable"));
        push_syllable_keys(&mut keys, "tl", &canonical, &tone);
    }
    keys
}

/// `poj:` family keys for POJ samples (encoding-only fold via
/// `canonicalize_poj_syllable`; POJ ASCII spelling such as `chiah` preserved).
pub fn poj_syllable_keys(samples: &[&str]) -> Vec<String> {
    let mut keys = Vec::new();
    for s in samples {
        let (canonical, tone) = canonicalize_poj_syllable(s)
            .unwrap_or_else(|| panic!("poj sample {s:?} failed canonicalize_poj_syllable"));
        push_syllable_keys(&mut keys, "poj", &canonical, &tone);
    }
    keys
}

/// Hermetic `SyllableInventory` over an explicit key list (sorted + deduped
/// by [`write_fst_set`]).
pub fn inventory_from_keys(keys: Vec<String>) -> SyllableInventory {
    let path = write_fst_set(
        "inventory.fst",
        keys.into_iter().map(String::into_bytes).collect(),
    );
    SyllableInventory::open(&path).expect("open inventory")
}

/// Inventory carrying BOTH the `tl:` and `poj:` families — mirrors the
/// production `fst-builder build-syllables --tl-input --poj-input` pipeline.
pub fn build_dual_inventory(tl_samples: &[&str], poj_samples: &[&str]) -> SyllableInventory {
    let mut keys = tl_syllable_keys(tl_samples);
    keys.extend(poj_syllable_keys(poj_samples));
    inventory_from_keys(keys)
}

/// TL-only inventory so `contains_in(InputMode::Tl, …)` probes hit.
pub fn build_inventory(samples: &[&str]) -> SyllableInventory {
    build_dual_inventory(samples, &[])
}

/// POJ-only inventory (`poj:chiah`, not `poj:tsiah`).
pub fn build_poj_inventory(samples: &[&str]) -> SyllableInventory {
    build_dual_inventory(&[], samples)
}

/// `syllables.fst` with the `tl:` family only.
pub fn build_syllables_fst_tl(samples: &[&str]) -> PathBuf {
    write_fst_set(
        "syllables.fst",
        tl_syllable_keys(samples)
            .into_iter()
            .map(String::into_bytes)
            .collect(),
    )
}

/// `syllables.fst` with `tl:` / `poj:` / `tps:` family keys (numeric AND
/// toneless canonical forms) for every sample, so production lookups via
/// `contains_in(mode, …)` resolve under any mode.
pub fn build_syllables_fst(samples: &[&str]) -> PathBuf {
    let mut keys: Vec<String> = Vec::new();
    for s in samples {
        keys.extend(tl_syllable_keys(&[s]));
        // POJ-form sample derived from the TL-form input (`tsua7` → POJ
        // `chua7`), then normalized through `canonicalize_poj_syllable`;
        // samples that fail the POJ phonotactic gate contribute no `poj:` key.
        let poj_display = phonetics::api::tl_display_to_poj_display(s);
        if let Some((poj_canonical, poj_tone)) = canonicalize_poj_syllable(&poj_display) {
            push_syllable_keys(&mut keys, "poj", &poj_canonical, &poj_tone);
        }
        // TPS via `tl_numeric_token_to_tps` with `or_maps_to_er=true`
        // (Node bridge default). `to_zhuyin` emits a trailing space marker
        // for tone-1 inputs and joins multi-token output with `-`; the
        // sample is a single syllable so strip both.
        let numeric = phonetics::to_tone_number(s);
        let tps_with_tone = phonetics::tl_numeric_token_to_tps(&numeric, false, true);
        let tps_clean: String = tps_with_tone
            .chars()
            .filter(|&c| !c.is_whitespace() && c != '-')
            .collect();
        if !tps_clean.is_empty() {
            let tps_toneless: String = tps_clean
                .chars()
                .filter(|&c| !phonetics::is_tps_tone_mark(c))
                .collect();
            keys.push(format!("tps:{tps_clean}"));
            if !tps_toneless.is_empty() {
                keys.push(format!("tps:{tps_toneless}"));
            }
        }
    }
    write_fst_set(
        "syllables.fst",
        keys.into_iter().map(String::into_bytes).collect(),
    )
}

/// Per-syllable TPS inventory, toned + toneless, for every syllable of
/// every fixture row (a phrase row contributes each of its syllables).
pub fn build_syllables_fst_tps(rows: &[Row]) -> PathBuf {
    let mut keys: Vec<String> = Vec::new();
    for row in rows {
        for token in row.tl.split(['-', ' ']) {
            if token.is_empty() {
                continue;
            }
            keys.push(format!("tps:{}", phonetics::tps_notone_from_tl(token)));
            keys.push(format!("tps:{}", phonetics::tps_num_from_tl(token)));
        }
    }
    write_fst_set(
        "syllables-tps.fst",
        keys.into_iter().map(String::into_bytes).collect(),
    )
}

/// Empty `association.bin` — `TKWA` + version 2 + 0 keys/entries/ts.
pub fn empty_association_bin() -> Vec<u8> {
    build_tkwa(2, &[])
}

/// Validate the four fixture paths and swap them into the process-global
/// `lexicon::EngineHandle` singleton.
pub fn install_lexicon(
    fst_path: &Path,
    dict_path: &Path,
    association_path: &Path,
    syllables_path: &Path,
) {
    let paths = LexiconPaths::validated(
        fst_path.to_str().unwrap(),
        dict_path.to_str().unwrap(),
        association_path.to_str().unwrap(),
        syllables_path.to_str().unwrap(),
        2,
    )
    .expect("LexiconPaths::validated");
    LexiconHandle::install(paths).expect("EngineHandle::install");
}

/// `AppConfig` with every toggle off (proto defaults); `candidate_display_mode`
/// is the proto enum value (`0` = side-by-side default).
pub fn config_with_display_mode(input_mode: &str, candidate_display_mode: i32) -> AppConfig {
    AppConfig {
        input_mode: input_mode.to_string(),
        candidate_display_mode,
        ..Default::default()
    }
}

pub fn config(input_mode: &str) -> AppConfig {
    config_with_display_mode(input_mode, 0)
}

/// [`config`] asking for the Hanji conversion of a TPS preedit, every
/// dictionary source on.
pub fn config_converting(input_mode: &str) -> AppConfig {
    AppConfig {
        hanji_conversion: Some(protos::engine::HanjiConversion {}),
        ..config(input_mode)
    }
}

/// The words of the engine's Hanji conversion as `(raw span, display)`;
/// empty when it holds none.
pub fn converted_words(engine: &Engine) -> Vec<((usize, usize), String)> {
    match engine.snapshot_state().phase {
        composing::Phase::Continuous {
            conversion: Some(conversion),
            ..
        } => conversion
            .segments
            .into_iter()
            .map(|segment| (segment.raw_span, segment.display_text))
            .collect(),
        _ => Vec::new(),
    }
}

/// A fresh engine already in `Phase::Continuous` over `raw` (TL config).
pub fn engine_in_continuous(raw: &str) -> Engine {
    let mut e = Engine::new();
    e.apply(
        composing::Intent::Start {
            text: raw.to_string(),
        },
        &config_tl(),
    );
    e
}

/// Wall clock the user-frequency fixtures are anchored on.
pub const NOW_MS: i64 = 1_700_000_000_000;

/// One `user_frequency.db` row: `hanji` / `canonical_tl` picked `count`
/// times, last `age_ms` before [`NOW_MS`].
#[derive(Clone, Debug)]
pub struct Selected {
    pub hanji: String,
    pub canonical_tl: String,
    pub count: i32,
    pub last_used_ms: i64,
}

pub fn selected(hanji: &str, canonical_tl: &str, count: i32, age_ms: i64) -> Selected {
    Selected {
        hanji: hanji.into(),
        canonical_tl: canonical_tl.into(),
        count,
        last_used_ms: NOW_MS - age_ms,
    }
}

/// A custom-dictionary entry: `hanji` filed under `roman`.
pub fn custom(roman: &str, hanji: &str) -> CustomEntry {
    CustomEntry {
        roman: roman.into(),
        hanji: Some(hanji.into()),
    }
}

/// A `FetchAtPos` as the engine runs it: the settings a platform sends plus
/// the user rows the engine reads from its stores (`composing::UserRows`).
/// Its source filter is the config's `dictionary_sources` (absent = every
/// source).
#[derive(Clone, Debug, Default)]
pub struct Fetch {
    pub now_ms: i64,
    pub literal_roman_candidate_disabled: bool,
    pub frequency: Vec<Selected>,
    pub custom: Vec<CustomEntry>,
    pub learned: Vec<LearnedEntry>,
    /// The learned phrases the store matched on their abbreviation face
    /// (`UserRows::abbreviated_learned`).
    pub abbreviated_learned: Vec<LearnedEntry>,
    /// The rows the dispatch layer reads under the sentence walk's inner
    /// edges (`UserRows::edge_custom` / `edge_learned`).
    pub edge_custom: Vec<CustomEntry>,
    pub edge_learned: Vec<LearnedEntry>,
    pub context: ranking::ContextRanks,
}

/// Every kautian subcollection on — the default on every platform.
pub fn all_kautian_subcollections() -> protos::engine::KautianSubcollectionToggles {
    protos::engine::KautianSubcollectionToggles {
        accent_lukang: true,
        accent_sansia: true,
        accent_taipak: true,
        accent_gilan: true,
        accent_tainan: true,
        accent_kaohsiung: true,
        accent_kinmen: true,
        accent_makung: true,
        accent_sintik: true,
        accent_taichung: true,
        name_appendix: true,
        alt_reading: true,
    }
}

/// The switches a fresh install has on every platform (desktop
/// `DictionarySourceToggles::DEFAULT`; iOS / Android defaults agree):
/// every kautian subcollection on, every other source (Taihoa and iTaigi
/// among them) off.
pub fn default_source_toggles() -> DictionarySourceToggles {
    DictionarySourceToggles {
        kautian: true,
        kautian_subcollections: Some(all_kautian_subcollections()),
        taigitv: true,
        kungge: true,
        stti: true,
        khpoo: true,
        lkk: true,
        dev: true,
        ..Default::default()
    }
}

/// [`config`] carrying the user's dictionary switches, as every composing op
/// the platforms send does (`AppConfig.dictionary_sources`) — the fetch's and
/// the conversion's source filter.
pub fn config_with_sources(input_mode: &str, sources: DictionarySourceToggles) -> AppConfig {
    AppConfig {
        dictionary_sources: Some(sources),
        ..config(input_mode)
    }
}

/// `rows` as the frequency map a ranking reads.
pub fn frequency_map(rows: impl IntoIterator<Item = Selected>) -> ranking::FrequencyMap {
    rows.into_iter()
        .map(|row| {
            let data = FrequencyData {
                count: row.count,
                last_used_ms: row.last_used_ms,
                ..Default::default()
            };
            (row.hanji, row.canonical_tl, data)
        })
        .collect()
}

impl Fetch {
    pub fn intent(self) -> Intent {
        let frequency = frequency_map(self.frequency);
        Intent::FetchAtPos {
            now_ms: self.now_ms,
            literal_roman_candidate_disabled: self.literal_roman_candidate_disabled,
            user_rows: UserRows {
                frequency,
                custom: self.custom,
                learned: self.learned,
                abbreviated_learned: self.abbreviated_learned,
                edge_custom: self.edge_custom,
                edge_learned: self.edge_learned,
            },
            context: self.context,
        }
    }
}

pub fn config_tl() -> AppConfig {
    config("tl")
}

/// [`config_tl`] carrying the user's dictionary switches
/// ([`config_with_sources`]).
pub fn config_tl_with_sources(sources: DictionarySourceToggles) -> AppConfig {
    config_with_sources("tl", sources)
}

/// The `ComposingResponse.commit` a pick answers with. A pick that finalizes
/// picked every segment, so it teaches next word.
pub fn resolution(
    outcome: CommitOutcome,
    text: &str,
    roman: bool,
    space: bool,
) -> CommitResolution {
    CommitResolution {
        outcome: outcome as i32,
        document_text: text.into(),
        wrote_romanization: roman,
        earns_auto_space: space,
        leaves_trailing_auto_space: false,
        taught_next_word: outcome == CommitOutcome::Finalized,
        swallows_preceding_auto_space: false,
        prepends_leading_space: false,
        appends_trailing_space: false,
        next_arm: protos::engine::AutoSpaceArmKind::AutoSpaceArmNone as i32,
    }
}

/// The `ComposingResponse.commit` of a pick that changed nothing.
pub fn ignored() -> CommitResolution {
    CommitResolution {
        outcome: CommitOutcome::Ignored as i32,
        ..CommitResolution::default()
    }
}

/// The document text a response commits (`CommitTextReplacingPreedit`).
pub fn commit_text(resp: &ComposingResponse) -> Option<String> {
    resp.effect.iter().find_map(|e| match e.kind.as_ref() {
        Some(Kind::CommitTextReplacingPreedit(c)) => Some(c.text.clone()),
        _ => None,
    })
}

/// The ordered effect kinds of a response, by proto message name.
pub fn effect_kinds(effects: &[Effect]) -> Vec<&'static str> {
    effects
        .iter()
        .map(|e| match e.kind.as_ref().expect("effect kind") {
            Kind::UpdatePreedit(_) => "UpdatePreedit",
            Kind::ClearPreeditWithoutCommit(_) => "ClearPreeditWithoutCommit",
            Kind::CommitTextReplacingPreedit(_) => "CommitTextReplacingPreedit",
            Kind::ClearCandidates(_) => "ClearCandidates",
            Kind::RefreshCandidates(_) => "RefreshCandidates",
            Kind::ResetCandidateContext(_) => "ResetCandidateContext",
            Kind::NextWordWordSelected(_) => "NextWordWordSelected",
            Kind::NextWordClearForNewComposing(_) => "NextWordClearForNewComposing",
            Kind::NextWordDecided(_) => "NextWordDecided",
        })
        .collect()
}

pub fn req(method: Method) -> ComposingRequest {
    ComposingRequest {
        next_word_context: None,
        host_cursor: None,
        method: Some(method),
    }
}

/// `method` sent through `handle` at `generation`.
pub fn send(handle: &EngineHandle, generation: u64, method: Method, config: &AppConfig) -> Applied {
    handle
        .handle_learning(&req(method), config, generation)
        .expect("composing request")
}

/// A handle in `Phase::Continuous` over `raw` at `generation`.
pub fn continuous(raw: &str, generation: u64, config: &AppConfig) -> EngineHandle {
    let handle = EngineHandle::new();
    let start = Method::Start(Start { text: raw.into() });
    send(&handle, generation, start, config);
    handle
}

/// The `CommitContinuous` a tap on `row` sends, writing `script`.
pub fn pick_of(row: &CandidateMessage, script: CommitScript) -> Intent {
    Intent::CommitContinuous {
        canonical_text: row.display_text.clone(),
        association_tl: row.canonical_tl.clone(),
        hanji: row.hanji.clone(),
        consumed_bytes: row.consumed_span_end as usize,
        syllable_count: row.syllable_count as u8,
        script: Some(script),
        roman: row.roman.clone(),
        listing_token: None,
    }
}

/// Drive `raw` through `Start → FetchAtPos` on a fresh
/// `Engine` and return the `FetchAtPos` response (its `continuous` carrier is
/// `None` when the engine never entered the continuous phase — callers that
/// care distinguish that from an empty candidate list).
pub fn fetch_at_pos_response(config: &AppConfig, raw: &str, fetch: Fetch) -> ComposingResponse {
    fetched_engine(config, raw, fetch).1
}

/// [`fetch_at_pos_response`], with the engine it answered (the fetch's rows
/// recorded on it, `requests::apply`).
pub fn fetched_engine(config: &AppConfig, raw: &str, fetch: Fetch) -> (Engine, ComposingResponse) {
    let mut engine = continuous_engine(config, raw);
    let response = requests::apply(fetch.intent(), &mut engine, config);
    (engine, response)
}

/// [`fetch_at_pos_response`] for a wire `FetchAtPos`, decoded the way a
/// platform request is (`requests::handle`) — no user rows.
pub fn wire_fetch_at_pos_response(
    config: &AppConfig,
    raw: &str,
    fetch: FetchAtPos,
) -> ComposingResponse {
    let mut engine = continuous_engine(config, raw);
    requests::handle(&req(Method::FetchAtPos(fetch)), &mut engine, config).expect("FetchAtPos")
}

/// A fresh engine composing `raw` under `config`.
pub fn continuous_engine(config: &AppConfig, raw: &str) -> Engine {
    let mut engine = Engine::new();
    requests::handle(
        &req(Method::Start(Start { text: raw.into() })),
        &mut engine,
        config,
    )
    .expect("Start");
    engine
}

/// [`fetch_at_pos_response`] under `config(input_mode)` with
/// `custom_dictionary.db` entries attached, reduced to the candidate hanji
/// in display order (roman-only candidates dropped). An empty `custom`
/// leaves the lexicon whole-buffer custom merge unexercised.
pub fn fetch_hanji_with_custom(
    raw: &str,
    input_mode: &str,
    custom: Vec<CustomEntry>,
) -> Vec<String> {
    fetch_hanji(
        raw,
        input_mode,
        Fetch {
            custom,
            ..Default::default()
        },
    )
}

/// [`fetch_at_pos_response`] under `config(input_mode)` with an arbitrary
/// `FetchAtPos` payload, reduced to the candidate hanji in display order
/// (roman-only candidates — including the §34 literal at index 0 — dropped).
pub fn fetch_hanji(raw: &str, input_mode: &str, fetch: Fetch) -> Vec<String> {
    let resp = fetch_at_pos_response(&config(input_mode), raw, fetch);
    resp.continuous
        .map(|c| {
            c.candidates
                .into_iter()
                .filter_map(|cand| cand.hanji)
                .collect()
        })
        .unwrap_or_default()
}

/// One candidate as the platform sees it: `(hanji, roman, display_text,
/// canonical_tl)` — the rendered cell plus the identity sidechannels it
/// commits.
pub type Cell = (Option<String>, String, String, String);

/// [`fetch_at_pos_response`] reduced to [`Cell`]s in display order (the §34
/// literal included, at index 0).
pub fn fetch_cells(config: &AppConfig, raw: &str, fetch: Fetch) -> Vec<Cell> {
    fetch_at_pos_response(config, raw, fetch)
        .continuous
        .map(|c| {
            c.candidates
                .into_iter()
                .map(|cand| (cand.hanji, cand.roman, cand.display_text, cand.canonical_tl))
                .collect()
        })
        .unwrap_or_default()
}

/// The first cell carrying `hanji`; panics with the whole list when none does.
pub fn cell_with_hanji<'a>(cells: &'a [Cell], hanji: &str) -> &'a Cell {
    cells
        .iter()
        .find(|c| c.0.as_deref() == Some(hanji))
        .unwrap_or_else(|| panic!("no candidate with hanji {hanji}; got {cells:?}"))
}

/// Installs the production lexicon (`assets/dictionaries/`) once per test process;
/// `false` (callers soft-skip) when the artifacts are absent — run `make dict`.
pub fn production_lexicon_ready() -> bool {
    static READY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *READY.get_or_init(|| {
        let Some(artifacts) = test_support::ProductionArtifacts::locate() else {
            return false;
        };
        let paths = lexicon::LexiconPaths::validated(
            &artifacts.dictionary_fst,
            &artifacts.dictionary_bin,
            &artifacts.association_bin,
            &artifacts.syllables_fst,
            0,
        )
        .expect("validate production LexiconPaths");
        lexicon::EngineHandle::install(paths).is_ok()
    })
}
