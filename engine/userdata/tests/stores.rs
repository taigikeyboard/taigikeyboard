//! The three learning stores against real SQLite files in temporary
//! directories. Ported from the former macOS learning-store, capacity and
//! custom-dictionary store tests.

use crate::common::{pair, paths, scratch};
use phonetics::api::{derive_custom_query_key, CustomSearchKey, InputMode};
use std::sync::{Arc, Mutex};
use userdata::{
    derive_custom_search_keys, CustomDictionaryError, CustomDictionaryRow, CustomDictionaryStore,
    JournalMode, LearnedPhraseRow, LearnedPhraseStore, LearningCapacity, SearchKeyDeriver,
    UserAssociationStore, UserDataStores, UserFrequencyStore,
};

fn frequency_store(
    directory: &tempfile::TempDir,
    capacity: LearningCapacity,
) -> UserFrequencyStore {
    let store = UserFrequencyStore::new(paths(directory).frequency, JournalMode::Wal, capacity);
    store.open_blocking();
    assert!(store.is_ready());
    store
}

/// A stub derivation: every roman yields one TL and one POJ notone key
/// with `prefix` in front, so a test can tell which derivation wrote a row.
fn stub_deriver(prefix: &'static str) -> SearchKeyDeriver {
    Arc::new(move |roman: &str| {
        Some(vec![
            CustomSearchKey {
                family: "tl",
                form: "notone",
                key: format!("{prefix}{roman}"),
            },
            CustomSearchKey {
                family: "poj",
                form: "notone",
                key: format!("{prefix}{roman}"),
            },
        ])
    })
}

fn custom_store(
    directory: &tempfile::TempDir,
    deriver: SearchKeyDeriver,
    limit: usize,
) -> CustomDictionaryStore {
    let store = CustomDictionaryStore::new(
        paths(directory).custom_dictionary,
        JournalMode::Wal,
        deriver,
        limit,
    );
    store.open_blocking();
    store
}

fn query_key(key: &str, family: &'static str) -> CustomSearchKey {
    CustomSearchKey {
        family,
        form: "notone",
        key: key.into(),
    }
}

fn hanji_of(rows: &[CustomDictionaryRow]) -> Vec<&str> {
    rows.iter().map(|r| r.hanji.as_str()).collect()
}

// Frequency

#[test]
fn recording_counts_the_pair_and_reads_back_by_word() {
    // A word is (Hanji, canonical TL).
    let directory = scratch();
    let store = frequency_store(&directory, UserFrequencyStore::shipped_capacity());
    store.record("重", "tāng");
    store.record("重", "tāng");
    store.record("重", "tîng");
    store.record("", "tîng");
    let rows = store.all_rows().unwrap();
    assert_eq!(
        rows.len(),
        2,
        "two readings, two rows; the empty word is refused"
    );
    assert_eq!(
        (rows[0].word.as_str(), rows[0].tl.as_str(), rows[0].count),
        ("重", "tāng", 2)
    );
    assert_eq!(rows[1].count, 1);
    assert!(
        rows[0].last_used_ms > 1_600_000_000_000,
        "milliseconds since the epoch"
    );
    let by_word = store
        .rows_for_words(&["重".to_owned(), "無".to_owned()])
        .unwrap();
    assert_eq!(by_word.len(), 2);
    assert_eq!(store.rows_for_words(&[]).unwrap().len(), 0);
    store.delete_all().unwrap();
    assert!(store.all_rows().unwrap().is_empty());
}

#[test]
fn an_abbreviation_pick_counts_in_both_columns_a_reading_pick_in_one() {
    let directory = scratch();
    let store = frequency_store(&directory, UserFrequencyStore::shipped_capacity());
    store.record("所以", "sóo-í");
    store.record_abbreviation("所以", "sóo-í");
    store.record_abbreviation("所以", "sóo-í");
    store.record_abbreviation("阿姨", "a-î");
    let rows = store.all_rows().unwrap();
    let row = |word: &str| rows.iter().find(|row| row.word == word).unwrap();
    assert_eq!((row("所以").count, row("所以").abbrev_count), (3, 2));
    assert!(row("所以").abbrev_last_used_ms > 1_600_000_000_000);
    assert_eq!((row("阿姨").count, row("阿姨").abbrev_count), (1, 1));
}

/// A table from before the split gains the abbreviation columns on open and
/// keeps every row: its picks read as reading picks.
#[test]
fn a_table_from_before_the_split_gains_the_columns_and_keeps_its_counts() {
    let directory = scratch();
    let path = paths(&directory).frequency;
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE user_frequency (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    word TEXT NOT NULL,
                    tl TEXT NOT NULL DEFAULT '',
                    count INTEGER DEFAULT 1,
                    last_used TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                    UNIQUE(word, tl)
                );
                INSERT INTO user_frequency (word, tl, count) VALUES ('是', 'sī', 1548);
                PRAGMA user_version = 2;",
            )
            .unwrap();
    }
    let store = frequency_store(&directory, UserFrequencyStore::shipped_capacity());
    let rows = store.all_rows().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].count,
            rows[0].abbrev_count,
            rows[0].abbrev_last_used_ms
        ),
        (1548, 0, 0)
    );
    store.record_abbreviation("是", "sī");
    let rows = store.all_rows().unwrap();
    assert_eq!((rows[0].count, rows[0].abbrev_count), (1549, 1));
}

/// The khinsiann migration merging `會記--得` into `會記得` merges the
/// abbreviation picks too.
#[test]
fn a_khinsiann_merge_sums_the_abbreviation_picks_and_keeps_the_later_one() {
    let directory = scratch();
    let path = paths(&directory).frequency;
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE user_frequency (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    word TEXT NOT NULL,
                    tl TEXT NOT NULL DEFAULT '',
                    count INTEGER DEFAULT 1,
                    last_used TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
                    abbrev_count INTEGER NOT NULL DEFAULT 0,
                    abbrev_last_used TIMESTAMP,
                    UNIQUE(word, tl)
                );
                INSERT INTO user_frequency (word, tl, count, abbrev_count, abbrev_last_used)
                    VALUES ('會記得', 'ē-kì--tit', 5, 1, '2026-01-01 00:00:00');
                INSERT INTO user_frequency (word, tl, count, abbrev_count, abbrev_last_used)
                    VALUES ('會記--得', 'ē-kì--tit', 3, 2, '2026-01-02 00:00:00');
                PRAGMA user_version = 2;",
            )
            .unwrap();
    }
    let store = frequency_store(&directory, UserFrequencyStore::shipped_capacity());
    let rows = store.all_rows().unwrap();
    // trace: counts 5 + 3, abbreviation picks 1 + 2, the later abbreviation
    // time 2026-01-02T00:00:00Z = 1767312000 s.
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (
            rows[0].word.as_str(),
            rows[0].count,
            rows[0].abbrev_count,
            rows[0].abbrev_last_used_ms
        ),
        ("會記得", 8, 3, 1_767_312_000_000)
    );
}

#[test]
fn a_store_that_is_not_open_answers_none_rather_than_waiting() {
    let directory = scratch();
    let store = UserFrequencyStore::new(
        paths(&directory).frequency,
        JournalMode::Wal,
        UserFrequencyStore::shipped_capacity(),
    );
    assert!(!store.is_ready());
    assert_eq!(store.rows_for_words(&["字".to_owned()]), None);
    store.record("字", "ji");
    assert!(
        store.delete_all().is_err(),
        "the user's action reports not-open"
    );
}

#[test]
fn recording_past_the_cap_prunes_down_below_it_least_used_first() {
    // trace: `LearningCapacity` (`capacity.rs`) — prune low count first, then stale.
    let directory = scratch();
    let store = frequency_store(
        &directory,
        LearningCapacity::new("user_frequency", 10, 4, 1),
    );
    for index in 0..20 {
        store.record(&format!("字{index}"), &format!("tsi{index}"));
    }
    let rows = store.all_rows().unwrap();
    assert!(
        rows.len() <= 10,
        "the table grew past its cap: {}",
        rows.len()
    );
    assert!(
        !rows.is_empty(),
        "pruning emptied the table instead of trimming it"
    );

    let directory = scratch();
    let store = frequency_store(&directory, LearningCapacity::new("user_frequency", 3, 2, 1));
    for _ in 0..5 {
        store.record("常", "siông");
    }
    let once_used: Vec<String> = (0..8).map(|i| format!("罕{i}")).collect();
    for word in &once_used {
        store.record(word, "hán");
    }
    let survivors: Vec<String> = store
        .all_rows()
        .unwrap()
        .into_iter()
        .map(|r| r.word)
        .collect();
    assert!(
        survivors.contains(&"常".to_owned()),
        "the most-used row was pruned: {survivors:?}"
    );
    assert!(
        once_used.iter().filter(|w| survivors.contains(w)).count() < once_used.len(),
        "nothing was pruned: {survivors:?}"
    );
}

// Association

#[test]
fn bigrams_are_keyed_on_both_readings_and_written_in_order() {
    let directory = scratch();
    let store = UserAssociationStore::new(
        paths(&directory).association,
        JournalMode::Wal,
        UserAssociationStore::shipped_capacity(),
    );
    store.open_blocking();
    store.record(&[
        pair("重", "tîng", "複", "hok"),
        pair("重", "tāng", "複", "hok"),
    ]);
    store.record(&[
        pair("重", "tîng", "複", "hok"),
        pair("", "x", "複", "hok"),
        pair("a", "a", "", ""),
    ]);
    let rows = store.all_rows().unwrap();
    assert_eq!(
        rows.len(),
        2,
        "different prev_tl = different rows; empty halves refused"
    );
    assert_eq!(rows[0].pair.previous_tl, "tîng");
    assert_eq!(rows[0].count, 2);
    store.delete_all().unwrap();
    assert!(store.all_rows().unwrap().is_empty());
}

#[test]
fn recording_associations_past_the_cap_prunes_down_below_it() {
    // A compound commit counts several rows towards one throttle tick.
    let directory = scratch();
    let store = UserAssociationStore::new(
        paths(&directory).association,
        JournalMode::Wal,
        LearningCapacity::new("user_association", 10, 4, 1),
    );
    store.open_blocking();
    for index in 0..10 {
        store.record(&[
            pair(&format!("前{index}"), "a", &format!("後{index}"), "b"),
            pair(&format!("後{index}"), "b", &format!("再{index}"), "c"),
        ]);
    }
    let rows = store.all_rows().unwrap();
    assert!(rows.len() <= 10, "{}", rows.len());
    assert!(!rows.is_empty());
}

// Custom dictionary

#[test]
fn an_added_entry_is_found_by_its_key_from_another_romanization_and_by_prefix() {
    // trace: `CustomDictionaryStore::rows_matching` (`custom_dictionary.rs`).
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    store
        .upsert(&CustomDictionaryRow::new("gua", "我"))
        .unwrap();
    store
        .upsert(&CustomDictionaryRow::new("taigi", "台語"))
        .unwrap();
    assert_eq!(
        hanji_of(&store.rows_matching(&query_key("gua", "tl"), 20)),
        ["我"]
    );
    assert_eq!(store.rows_matching(&query_key("gua", "poj"), 20).len(), 1);
    assert_eq!(
        hanji_of(&store.rows_matching(&query_key("tai", "tl"), 20)),
        ["台語"]
    );
    let keystroke = store.keystroke_rows(
        &query_key("ta", "tl"),
        CustomDictionaryStore::KEYSTROKE_LIMIT,
    );
    assert_eq!(keystroke.len(), 1);
    assert_eq!(keystroke[0].roman, "taigi");
    assert_eq!(store.count().unwrap(), 2);
}

#[test]
fn keystroke_rows_match_an_abbreviation_whole_and_the_shortest_key_first() {
    // trace: `derive_custom_search_keys` — 陳建中 `tân kiàn-tiong` stores
    // tl notone `tankiantiong`, tl abbrev `tkt`; 陳 `tân` stores `tan` and no
    // abbreviation (one syllable).
    let directory = scratch();
    let store = custom_store(
        &directory,
        Arc::new(derive_custom_search_keys),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    store
        .upsert(&CustomDictionaryRow::new("tân kiàn-tiong", "陳建中"))
        .unwrap();
    store
        .upsert(&CustomDictionaryRow::new("tân", "陳"))
        .unwrap();
    let keystroke = |key: &str| {
        store.keystroke_rows(
            &query_key(key, "tl"),
            CustomDictionaryStore::KEYSTROKE_LIMIT,
        )
    };
    // `tankiantiong` (12) sorts after `tan` (3), though `tân kiàn…` sorts
    // first by roman.
    assert_eq!(hanji_of(&keystroke("t")), ["陳", "陳建中"]);
    assert_eq!(hanji_of(&keystroke("tkt")), ["陳建中"]);
    assert!(keystroke("tk").is_empty(), "an abbreviation matches whole");
    // The search page keeps prefix-matching the abbreviation, as the system
    // dictionary search does.
    assert_eq!(
        hanji_of(&store.rows_matching(&query_key("tk", "tl"), 20)),
        ["陳建中"]
    );
}

#[test]
fn editing_the_romanization_drops_the_old_keys_and_deleting_removes_the_entry() {
    // trace: `CustomDictionaryStore::upsert` replaces an id's keys; `delete`.
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    let mut entry = CustomDictionaryRow::new("gua", "我");
    store.upsert(&entry).unwrap();
    entry.roman = "goa".into();
    store.upsert(&entry).unwrap();
    assert_eq!(store.rows_matching(&query_key("goa", "tl"), 20).len(), 1);
    assert!(
        store.rows_matching(&query_key("gua", "tl"), 20).is_empty(),
        "still answering to the old romanization"
    );
    assert_eq!(store.count().unwrap(), 1, "an edit is not a second row");
    assert!(store.delete(&entry.id).unwrap());
    assert!(
        !store.delete(&entry.id).unwrap(),
        "nothing left with that id"
    );
    assert!(store.rows_matching(&query_key("goa", "tl"), 20).is_empty());
}

#[test]
fn add_unless_stored_keeps_one_row_per_word_whatever_its_spelling() {
    let directory = scratch();
    let store = custom_store(&directory, Arc::new(derive_custom_search_keys), 3);
    // trace: canonical_tl_form("góa", Tl) folds the POJ spelling to "guá"
    // (`phonetics::api::canonical_tl_form` doc), so the stored POJ row IS 我/guá.
    store
        .upsert(&CustomDictionaryRow::new("góa", "我"))
        .unwrap();
    store
        .add_unless_stored(&CustomDictionaryRow::new("guá", "我"))
        .unwrap();
    assert_eq!(store.count().unwrap(), 1, "the same word, spelled in POJ");

    // Same Hanji, another reading (Core Principle #6): a second word.
    store
        .upsert(&CustomDictionaryRow::new("tāng", "重"))
        .unwrap();
    store
        .add_unless_stored(&CustomDictionaryRow::new("tîng", "重"))
        .unwrap();
    assert_eq!(store.count().unwrap(), 3);

    // Full: a new word is refused, a stored one is not.
    assert!(matches!(
        store.add_unless_stored(&CustomDictionaryRow::new("tâi-uân", "台灣")),
        Err(CustomDictionaryError::CapacityReached { limit: 3 })
    ));
    store
        .add_unless_stored(&CustomDictionaryRow::new("tîng", "重"))
        .unwrap();
    assert_eq!(store.count().unwrap(), 3);
}

// INVARIANT_CUSTOM_DICT_CAPACITY (behavioral-invariants.md §27)
#[test]
fn the_capacity_refuses_a_new_entry_but_never_an_edit() {
    let directory = scratch();
    let store = custom_store(&directory, stub_deriver(""), 2);
    let first = CustomDictionaryRow::new("a", "甲");
    store.upsert(&first).unwrap();
    store.upsert(&CustomDictionaryRow::new("b", "乙")).unwrap();
    assert!(matches!(
        store.upsert(&CustomDictionaryRow::new("c", "丙")),
        Err(CustomDictionaryError::CapacityReached { limit: 2 })
    ));
    let mut edited = first.clone();
    edited.hanji = "假".into();
    store.upsert(&edited).unwrap();
    assert_eq!(store.count().unwrap(), 2);
    assert!(
        store.rows_matching(&query_key("c", "tl"), 20).is_empty(),
        "the refused row left no keys"
    );
}

#[test]
fn a_roman_that_derives_no_keys_is_refused_before_anything_is_written() {
    let directory = scratch();
    let refusing: SearchKeyDeriver = Arc::new(|_| Some(Vec::new()));
    let store = custom_store(&directory, refusing, CustomDictionaryStore::MAX_ENTRIES);
    assert!(matches!(
        store.upsert(&CustomDictionaryRow::new("???", "問")),
        Err(CustomDictionaryError::SearchKeyDerivationFailed { .. })
    ));
    assert_eq!(store.count().unwrap(), 0);
}

#[test]
fn listing_pages_filters_and_counts_with_one_predicate() {
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    for (roman, hanji) in [("gua", "我"), ("li", "你"), ("i", "伊"), ("guan_a", "阮仔")] {
        store
            .upsert(&CustomDictionaryRow::new(roman, hanji))
            .unwrap();
    }
    assert_eq!(store.rows("", 2, 0).unwrap().len(), 2);
    assert_eq!(store.rows("", 10, 3).unwrap().len(), 1);
    assert_eq!(store.count_matching("gua").unwrap(), 2, "gua + guan_a");
    assert_eq!(store.rows("gua", 10, 0).unwrap().len(), 2);
    assert_eq!(
        store.count_matching("_a").unwrap(),
        1,
        "`_` is literal, not a wildcard"
    );
    assert_eq!(
        store.count_matching("你").unwrap(),
        1,
        "the hanzi column filters too"
    );
    assert_eq!(
        store.count_matching("  ").unwrap(),
        4,
        "blank filter = everything"
    );
    assert_eq!(store.all_rows().unwrap().len(), 4);
    store.delete_all().unwrap();
    assert_eq!(store.count().unwrap(), 0);
}

#[test]
fn batch_import_skips_duplicates_stops_at_the_cap_and_refuses_an_oversize_file() {
    // trace: `CustomDictionaryStore::batch_import` (`custom_dictionary.rs`).
    let directory = scratch();
    let store = custom_store(&directory, stub_deriver(""), 3);
    store
        .upsert(&CustomDictionaryRow::new("gua", "我"))
        .unwrap();
    let rows = [
        CustomDictionaryRow::new("gua", "我"),
        CustomDictionaryRow::new("li", "你"),
        CustomDictionaryRow::new("li", "你"),
    ];
    let result = store.batch_import(&rows).unwrap();
    assert_eq!(
        (result.imported, result.skipped),
        (1, 2),
        "a stored duplicate and an in-file duplicate"
    );
    let more = [
        CustomDictionaryRow::new("i", "伊"),
        CustomDictionaryRow::new("in", "𪜶"),
    ];
    let result = store.batch_import(&more).unwrap();
    assert_eq!(
        (result.imported, result.skipped),
        (1, 1),
        "the cap stops the import partway"
    );
    assert_eq!(store.count().unwrap(), 3);
    let too_many: Vec<_> = (0..4)
        .map(|i| CustomDictionaryRow::new(&format!("r{i}"), ""))
        .collect();
    assert!(matches!(
        store.batch_import(&too_many),
        Err(CustomDictionaryError::CapacityReached { limit: 3 })
    ));
    assert_eq!(store.batch_import(&[]).unwrap().imported, 0);
}

#[test]
fn keys_written_by_an_older_derivation_are_rederived_once() {
    // trace: `CustomDictionaryStore::rederive_search_keys_if_needed`.
    let directory = scratch();
    let old_store = custom_store(
        &directory,
        stub_deriver("old-"),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    let entry = CustomDictionaryRow::new("gua", "我");
    old_store.upsert(&entry).unwrap();
    assert_eq!(
        hanji_of(&old_store.rows_matching(&query_key("old-gua", "tl"), 20)),
        ["我"]
    );
    drop(old_store);
    set_user_version(&directory, 2);

    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let recording = {
        let calls = Arc::clone(&calls);
        let inner = stub_deriver("new-");
        Arc::new(move |roman: &str| {
            calls.lock().unwrap().push(roman.to_owned());
            inner(roman)
        }) as SearchKeyDeriver
    };
    let new_store = custom_store(&directory, recording, CustomDictionaryStore::MAX_ENTRIES);
    new_store.rederive_search_keys_if_needed().unwrap();
    assert_eq!(
        hanji_of(&new_store.rows_matching(&query_key("new-gua", "tl"), 20)),
        ["我"]
    );
    assert!(
        new_store
            .rows_matching(&query_key("old-gua", "tl"), 20)
            .is_empty(),
        "the superseded key has to be gone"
    );
    assert_eq!(calls.lock().unwrap().as_slice(), ["gua"]);
    // A store at the current shape is not re-derived.
    new_store.rederive_search_keys_if_needed().unwrap();
    assert_eq!(
        calls.lock().unwrap().len(),
        1,
        "a second launch derived nothing"
    );
}

#[test]
fn the_search_page_finds_a_tl_eng_entry_typed_with_e_and_the_ng_key() {
    let directory = scratch();
    let store = custom_store(
        &directory,
        Arc::new(userdata::derive_custom_search_keys),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    store
        .upsert(&CustomDictionaryRow::new("éng-tsēng", "永靖"))
        .unwrap();
    for typed in ["ㄝㄥㄗㄝㄥ", "ㆤㄥㄗㆤㄥ", "ㆤㆭㄗㆤㆭ", "ㆤㄥ"] {
        assert_eq!(
            hanji_of(&store.rows_matching(&query_key(typed, "tps"), 20)),
            ["永靖"],
            "{typed}"
        );
    }
}

#[test]
fn every_entry_of_a_dictionary_larger_than_one_chunk_is_rederived() {
    // trace: IMPORT_CHUNK_SIZE is 500; 1001 entries take three chunks.
    let directory = scratch();
    let old_store = custom_store(
        &directory,
        stub_deriver("old-"),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    let rows: Vec<CustomDictionaryRow> = (0..1001)
        .map(|n| CustomDictionaryRow::new(&format!("gua{n}x"), &format!("我{n}")))
        .collect();
    assert_eq!(old_store.batch_import(&rows).unwrap().imported, 1001);
    drop(old_store);
    set_user_version(&directory, 10);

    let new_store = custom_store(
        &directory,
        stub_deriver("new-"),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    new_store.rederive_search_keys_if_needed().unwrap();
    assert_eq!(
        new_store
            .rows_matching(&query_key("new-gua", "tl"), 2000)
            .len(),
        1001
    );
    assert!(new_store
        .rows_matching(&query_key("old-gua", "tl"), 20)
        .is_empty());
}

#[test]
fn an_unversioned_store_with_rows_is_rederived_and_an_edit_in_flight_keeps_its_own_keys() {
    let directory = scratch();
    let old_store = custom_store(
        &directory,
        stub_deriver("old-"),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    let entry = CustomDictionaryRow::new("gua", "我");
    old_store.upsert(&entry).unwrap();
    drop(old_store);
    set_user_version(&directory, 0);

    let new_store = custom_store(
        &directory,
        stub_deriver("new-"),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    // The edit landing between the snapshot and the re-derivation write.
    let mut edited = entry.clone();
    edited.roman = "goa".into();
    new_store.upsert(&edited).unwrap();
    new_store.rederive_search_keys_if_needed().unwrap();
    assert_eq!(
        hanji_of(&new_store.rows_matching(&query_key("new-goa", "tl"), 20)),
        ["我"]
    );
    assert!(new_store
        .rows_matching(&query_key("new-gua", "tl"), 20)
        .is_empty());
}

/// Stamp the version an older build would have recorded, from a second
/// connection to the same file.
fn set_user_version(directory: &tempfile::TempDir, version: i64) {
    let connection =
        rusqlite::Connection::open(directory.path().join("custom_dictionary.db")).unwrap();
    connection
        .pragma_update(None, "user_version", version)
        .unwrap();
}

#[test]
fn a_store_that_is_not_open_answers_no_rows_rather_than_waiting() {
    let directory = scratch();
    let store = CustomDictionaryStore::new(
        paths(&directory).custom_dictionary,
        JournalMode::Wal,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    assert!(store.rows_matching(&query_key("gua", "tl"), 20).is_empty());
    assert!(store.count().is_err());
}

// INVARIANT_CUSTOM_DICT_CROSS_MODE (behavioral-invariants.md §26)
#[test]
fn the_engine_derivation_finds_a_poj_entry_typed_as_tl() {
    // The real seam: keys from the engine, query key from the engine.
    let directory = scratch();
    let stores = UserDataStores::new(directory.path().to_path_buf());
    stores.custom_dictionary.open_blocking();
    for (roman, hanji) in [("gâu-tsá", "𠢕早"), ("tsia̍h-pá--buē", "食飽未")] {
        stores
            .custom_dictionary
            .upsert(&CustomDictionaryRow::new(roman, hanji))
            .unwrap();
    }
    let query = derive_custom_query_key("tsiahpa", "tl").expect("a query key");
    let found = stores.custom_dictionary.rows_matching(&query, 20);
    assert_eq!(hanji_of(&found), ["食飽未"]);
    assert!(derive_custom_search_keys("gâu-tsá").is_some_and(|keys| !keys.is_empty()));
    let poj_query = derive_custom_query_key("chiahpa", "poj").expect("a POJ query key");
    assert_eq!(
        hanji_of(&stores.custom_dictionary.rows_matching(&poj_query, 20)),
        ["食飽未"]
    );
}

// Codex PR4 post-impl: the oracle cases the first pass left out.

#[test]
fn the_throttle_lets_the_table_overshoot_between_checks_and_never_prunes_under_the_cap() {
    // trace: LearningCapacityTests — shipped throttle 100 keeps the COUNT off
    // the keystroke path; only every Nth record checks.
    let directory = scratch();
    let store = frequency_store(
        &directory,
        LearningCapacity::new("user_frequency", 5, 2, 10),
    );
    for index in 0..9 {
        store.record(&format!("字{index}"), "tsi");
    }
    assert_eq!(
        store.all_rows().unwrap().len(),
        9,
        "nine writes, no check yet: overshoot allowed"
    );
    store.record("字9", "tsi");
    // trace: count=10 > max=5 → LIMIT min(batch=2, 10-5+2=7) = 2 → 8 rows.
    // One check deletes ONE batch; the cap is reached over later checks.
    assert_eq!(
        store.all_rows().unwrap().len(),
        8,
        "the tenth write checks and prunes one batch"
    );

    let directory = scratch();
    let store = frequency_store(
        &directory,
        LearningCapacity::new("user_frequency", 50, 2, 1),
    );
    for index in 0..10 {
        store.record(&format!("字{index}"), "tsi");
    }
    assert_eq!(
        store.all_rows().unwrap().len(),
        10,
        "under the cap nothing is pruned"
    );
}

#[test]
fn clearing_one_learning_store_leaves_the_others_alone() {
    let directory = scratch();
    let stores = UserDataStores::new(directory.path().to_path_buf());
    stores.frequency.open_blocking();
    stores.association.open_blocking();
    stores.custom_dictionary.open_blocking();
    stores.learned_phrases.open_blocking();
    stores.frequency.record("字", "ji");
    stores.association.record(&[pair("字", "ji", "典", "tian")]);
    stores
        .custom_dictionary
        .upsert(&CustomDictionaryRow::new("gâu-tsá", "𠢕早"))
        .unwrap();
    stores.learned_phrases.learn_phrase("記起來", "kì--khí-lâi");
    stores.association.delete_all().unwrap();
    assert!(stores.association.all_rows().unwrap().is_empty());
    assert_eq!(stores.frequency.all_rows().unwrap().len(), 1);
    assert_eq!(stores.custom_dictionary.count().unwrap(), 1);
    assert_eq!(stores.learned_phrases.all_rows().unwrap().len(), 1);
}

fn learned_store(directory: &tempfile::TempDir, limit: usize) -> LearnedPhraseStore {
    let store = LearnedPhraseStore::new(
        paths(directory).learned_phrases,
        JournalMode::Wal,
        Arc::new(derive_custom_search_keys),
        limit,
    );
    store.open_blocking();
    assert!(store.is_ready());
    store
}

fn learned_matches(store: &LearnedPhraseStore, input: &str, mode: &str) -> Vec<String> {
    // Learning is queued behind the writer; `all_rows` is the barrier.
    store.all_rows();
    let key = derive_custom_query_key(input, mode).expect("query key");
    store
        .rows_matching(&key, LearnedPhraseStore::KEYSTROKE_LIMIT)
        .into_iter()
        .map(|row| row.hanji)
        .collect()
}

#[test]
fn learning_the_same_pair_twice_is_one_row_with_count_two_found_by_the_whole_buffer_only() {
    let directory = scratch();
    let store = learned_store(&directory, LearnedPhraseStore::MAX_ENTRIES);
    store.learn_phrase("記起來", "kì--khí-lâi");
    store.learn_phrase("記起來", "kì--khí-lâi");
    store.learn_phrase("", "kì--khí-lâi");
    store.learn_phrase("記起來", "");
    assert_eq!(
        store.all_rows().unwrap(),
        vec![LearnedPhraseRow {
            hanji: "記起來".into(),
            canonical_tl: "kì--khí-lâi".into(),
            learn_count: 2,
        }]
    );
    assert_eq!(learned_matches(&store, "kikhilai", "tl"), ["記起來"]);
    assert_eq!(learned_matches(&store, "ki3khi2lai5", "tl"), ["記起來"]);
    assert_eq!(learned_matches(&store, "kikhilai", "poj"), ["記起來"]);
    assert!(
        learned_matches(&store, "kikhi", "tl").is_empty(),
        "a prefix must not match"
    );
    assert!(
        learned_matches(&store, "kikhilaia", "tl").is_empty(),
        "a longer buffer must not match"
    );
}

// INVARIANT_TPS_DEFOLD_ENUMERATE (behavioral-invariants.md §35)
// trace: `kat-sí` files `ㄍㄚㆵㄒㄧ`; `ka-ta` … file `ㄍㄚㄉ…`. The typed `ㄍㄚㆵ`
// reads both, and the store cannot see a typed space that closes it as kat.
#[test]
fn a_tps_keys_other_readings_do_not_crowd_out_the_word_typed_as_is() {
    let directory = scratch();
    let store = custom_store(
        &directory,
        Arc::new(derive_custom_search_keys),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    for index in 0..45 {
        store
            .upsert(&CustomDictionaryRow::new("ka-ta", &format!("家{index}")))
            .unwrap();
        store
            .upsert(&CustomDictionaryRow::new("a-ka", &format!("阿{index}")))
            .unwrap();
    }
    store
        .upsert(&CustomDictionaryRow::new("kat-sí", "結死"))
        .unwrap();
    store.upsert(&CustomDictionaryRow::new("ak", "沃")).unwrap();
    let limit = CustomDictionaryStore::KEYSTROKE_LIMIT;

    let typed = derive_custom_query_key("ㄍㄚㆵ", "tps").expect("query key");
    let rows = store.keystroke_rows(&typed, limit);
    assert_eq!(rows[0].hanji, "結死");
    assert_eq!(rows.len(), 1 + limit, "the other reading has its own limit");

    // `ㄚㆻ` is ak in full and the abbreviation `ㄚㄍ` of `a-ka`.
    let typed = derive_custom_query_key("ㄚㆻ", "tps").expect("query key");
    assert_eq!(store.keystroke_rows(&typed, limit)[0].hanji, "沃");

    // A whole edge body: only the other reading holds words.
    let edge = phonetics::api::toneless_edge_key("ㄍㄚㆵㄚ", InputMode::Tps);
    let rows = store.rows_with_keys(&[edge], limit);
    assert_eq!(rows.len(), limit);
    assert!(rows.iter().all(|row| row.roman == "ka-ta"));
}

// The other direction: however many words the typed key holds itself, they
// spend their own limit only. trace: `ka-ta` files `ㄍㄚㄉㄚ`, `kat-a` `ㄍㄚㆵㄚ`.
#[test]
fn words_typed_as_is_do_not_crowd_out_a_tps_keys_other_readings() {
    let limit = CustomDictionaryStore::KEYSTROKE_LIMIT;
    let directory = scratch();
    let store = custom_store(
        &directory,
        Arc::new(derive_custom_search_keys),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    for index in 0..(2 * limit + 5) {
        store
            .upsert(&CustomDictionaryRow::new("ka-ta", &format!("家{index}")))
            .unwrap();
    }
    store
        .upsert(&CustomDictionaryRow::new("kat-a", "結仔"))
        .unwrap();
    let typed = derive_custom_query_key("ㄍㄚㄉㄚ", "tps").expect("query key");
    let edge = phonetics::api::toneless_edge_key("ㄍㄚㄉㄚ", InputMode::Tps);
    for rows in [
        store.keystroke_rows(&typed, limit),
        store.rows_with_keys(&[edge], limit),
    ] {
        assert_eq!(rows.len(), limit + 1);
        assert_eq!(rows[limit].hanji, "結仔");
    }
    // No word starts with `ㆻ`, so a lone `ㄍ` reads what it always did.
    let typed = derive_custom_query_key("ㄍ", "tps").expect("query key");
    assert_eq!(store.keystroke_rows(&typed, limit).len(), limit);

    let learned_limit = LearnedPhraseStore::KEYSTROKE_LIMIT;
    let learned = learned_store(&directory, LearnedPhraseStore::MAX_ENTRIES);
    for index in 0..(2 * learned_limit + 5) {
        learned.learn_phrase(&format!("家{index}"), "ka-ta");
    }
    assert_eq!(
        learned_matches(&learned, "ㄍㄚㄉㄚ", "tps").len(),
        learned_limit
    );
    learned.learn_phrase("結仔", "kat-a");
    let found = learned_matches(&learned, "ㄍㄚㄉㄚ", "tps");
    assert_eq!(found.len(), learned_limit + 1);
    assert_eq!(found[learned_limit], "結仔");
}

// A walk asks for all its edges in one read, each answered as if asked alone.
// trace: `ka-ta` files `ㄍㄚㄉㄚ`, `kat-a` `ㄍㄚㆵㄚ`; `má` `ㄇㄚ`, `m̄-á` `ㆬㄚ`:
// each edge below holds one of its pair and finds the other by its reading.
#[test]
fn every_edge_of_a_walk_finds_its_other_readings() {
    let directory = scratch();
    let custom = custom_store(
        &directory,
        Arc::new(derive_custom_search_keys),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    let learned = learned_store(&directory, LearnedPhraseStore::MAX_ENTRIES);
    for (roman, hanji) in [
        ("ka-ta", "家焦"),
        ("kat-a", "結仔"),
        ("má", "馬"),
        ("m̄-á", "毋仔"),
    ] {
        custom
            .upsert(&CustomDictionaryRow::new(roman, hanji))
            .unwrap();
        learned.learn_phrase(hanji, roman);
    }
    // Flushes the queued learns.
    assert_eq!(learned.all_rows().unwrap().len(), 4);
    let edges = ["ㄍㄚㆵㄚ", "ㄇㄚ", "ㄍㄚㄉㄚ"]
        .map(|body| phonetics::api::toneless_edge_key(body, InputMode::Tps));
    let expected = ["結仔", "家焦", "馬", "毋仔"];

    let rows = custom.rows_with_keys(&edges, CustomDictionaryStore::KEYSTROKE_LIMIT);
    let found: Vec<&str> = rows.iter().map(|row| row.hanji.as_str()).collect();
    assert_eq!(found, expected);
    let rows = learned.rows_matching_any(&edges, LearnedPhraseStore::KEYSTROKE_LIMIT);
    let found: Vec<&str> = rows.iter().map(|row| row.hanji.as_str()).collect();
    assert_eq!(found, expected);
}

// trace: `m̄-á` files `ㆬㄚ`, `má` files `ㄇㄚ` — one key sequence.
#[test]
fn a_learned_phrase_typed_as_is_outlasts_more_composed_other_readings() {
    let directory = scratch();
    let store = learned_store(&directory, LearnedPhraseStore::MAX_ENTRIES);
    for index in 0..6 {
        for _ in 0..3 {
            store.learn_phrase(&format!("馬{index}"), "má");
        }
    }
    store.learn_phrase("毋仔", "m̄-á");
    let found = learned_matches(&store, "ㆬㄚ", "tps");
    assert_eq!(found[0], "毋仔");
    assert_eq!(found.len(), 1 + LearnedPhraseStore::KEYSTROKE_LIMIT);
    // A typed wildcard is text: it lists nothing.
    assert!(learned_matches(&store, "ㄇ*", "tps").is_empty());
}

fn learned_abbreviation_matches(
    store: &LearnedPhraseStore,
    input: &str,
    mode: &str,
) -> Vec<String> {
    store.all_rows();
    let key = derive_custom_query_key(input, mode).expect("query key");
    store
        .abbreviation_rows(&key, LearnedPhraseStore::KEYSTROKE_LIMIT)
        .into_iter()
        .map(|row| row.hanji)
        .collect()
}

// trace: `derive_custom_search_keys("kì--khí-lâi")` abbreviation keys — TL
// `kkhl`, POJ `kkhl` (`kì--khí-lâi` reads the same), TPS `ㄍㄎㄌ`
// (`tps_abbrev_from_tl`); `tshut-khì tsia̍h` → TL `tshkhts`, POJ
// `chhut-khì chia̍h` → `chhkhch`.
#[test]
fn a_learned_phrase_is_found_by_its_whole_abbreviation_face_in_each_family() {
    let directory = scratch();
    let store = learned_store(&directory, LearnedPhraseStore::MAX_ENTRIES);
    store.learn_phrase("記起來", "kì--khí-lâi");
    store.learn_phrase("出去食", "tshut-khì tsia̍h");
    assert_eq!(
        learned_abbreviation_matches(&store, "kkhl", "tl"),
        ["記起來"]
    );
    assert_eq!(
        learned_abbreviation_matches(&store, "kkhl", "poj"),
        ["記起來"]
    );
    assert_eq!(
        learned_abbreviation_matches(&store, "ㄍㄎㄌ", "tps"),
        ["記起來"]
    );
    assert_eq!(
        learned_abbreviation_matches(&store, "tshkhts", "tl"),
        ["出去食"]
    );
    assert_eq!(
        learned_abbreviation_matches(&store, "chhkhch", "poj"),
        ["出去食"]
    );
    assert!(
        learned_abbreviation_matches(&store, "kkh", "tl").is_empty(),
        "a prefix of the face must not match"
    );
    assert!(
        learned_matches(&store, "kkhl", "tl").is_empty(),
        "the reading query never matches a face"
    );
}

#[test]
fn touching_bumps_a_known_pair_and_ignores_an_unknown_one_most_composed_first() {
    let directory = scratch();
    let store = learned_store(&directory, LearnedPhraseStore::MAX_ENTRIES);
    store.learn_phrase("機起來", "ki-khí-lâi");
    store.learn_phrase("記起來", "kì--khí-lâi");
    store.touch_phrase("記起來", "kì--khí-lâi");
    store.touch_phrase("台語", "tâi-gí");
    assert_eq!(
        store
            .all_rows()
            .unwrap()
            .iter()
            .map(|row| (row.hanji.as_str(), row.learn_count))
            .collect::<Vec<_>>(),
        [("記起來", 2), ("機起來", 1)]
    );
    assert_eq!(
        learned_matches(&store, "kikhilai", "tl"),
        ["記起來", "機起來"]
    );
}

#[test]
fn learning_past_the_cap_evicts_the_fewest_composed_row_and_its_keys_never_the_newest() {
    let directory = scratch();
    let store = learned_store(&directory, 3);
    for i in 0..3 {
        store.learn_phrase(&format!("詞{i}"), &format!("su-{i}"));
    }
    store.learn_phrase("詞0", "su-0");
    store.learn_phrase("新詞", "sin-su");
    let rows = store.all_rows().unwrap();
    let hanji: Vec<&str> = rows.iter().map(|row| row.hanji.as_str()).collect();
    assert_eq!(rows.len(), 3, "rows stay at the cap; got {hanji:?}");
    assert!(hanji.contains(&"詞0"), "the twice-composed row survives");
    assert!(hanji.contains(&"新詞"), "the newest learn is kept");
    let evicted = if hanji.contains(&"詞1") {
        "su2"
    } else {
        "su1"
    };
    assert!(
        learned_matches(&store, evicted, "tl").is_empty(),
        "the evicted row's keys are gone"
    );
}

#[test]
fn wiping_learned_phrases_clears_rows_and_keys_and_the_store_learns_again() {
    let directory = scratch();
    let store = learned_store(&directory, LearnedPhraseStore::MAX_ENTRIES);
    store.learn_phrase("記起來", "kì--khí-lâi");
    store.delete_all().unwrap();
    assert!(store.all_rows().unwrap().is_empty());
    assert!(learned_matches(&store, "kikhilai", "tl").is_empty());
    store.learn_phrase("記起來", "kì--khí-lâi");
    assert_eq!(learned_matches(&store, "kikhilai", "tl"), ["記起來"]);
}

#[test]
fn a_custom_dictionary_that_reached_the_parked_learned_shape_keeps_only_its_manual_rows() {
    let directory = scratch();
    {
        let connection =
            rusqlite::Connection::open(directory.path().join("custom_dictionary.db")).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE custom_dictionary (id TEXT PRIMARY KEY, roman TEXT NOT NULL, hanzi TEXT NOT NULL, created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP, updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP, origin INTEGER NOT NULL DEFAULT 0, learn_count INTEGER NOT NULL DEFAULT 0);
                 CREATE TABLE custom_search_key (entry_id TEXT NOT NULL, family TEXT NOT NULL, form TEXT NOT NULL, key TEXT NOT NULL);
                 CREATE UNIQUE INDEX idx_custom_learned_pair ON custom_dictionary(hanzi, roman) WHERE origin = 1;
                 INSERT INTO custom_dictionary (id, roman, hanzi) VALUES ('m1', 'tâi-gí', '台語');
                 INSERT INTO custom_search_key VALUES ('m1', 'tl', 'notone', 'taigi');
                 INSERT INTO custom_dictionary (id, roman, hanzi, origin, learn_count) VALUES ('l1', 'kì--khí-lâi', '記起來', 1, 3);
                 INSERT INTO custom_search_key VALUES ('l1', 'tl', 'notone', 'kikhilai');
                 PRAGMA user_version = 4;",
            )
            .unwrap();
    }
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    assert_eq!(hanji_of(&store.all_rows().unwrap()), ["台語"]);
    assert!(
        store
            .rows_matching(&query_key("kikhilai", "tl"), 20)
            .is_empty(),
        "the learned row's keys went with it"
    );
    assert_eq!(
        hanji_of(&store.rows_matching(&query_key("taigi", "tl"), 20)),
        ["台語"]
    );
    let connection =
        rusqlite::Connection::open(directory.path().join("custom_dictionary.db")).unwrap();
    let columns: Vec<String> = connection
        .prepare("PRAGMA table_info(custom_dictionary);")
        .unwrap()
        .query_map([], |row| row.get(1))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(
        !columns.iter().any(|c| c == "origin" || c == "learn_count"),
        "the columns are dropped; got {columns:?}"
    );
}

#[test]
fn an_import_crosses_the_chunk_boundary_and_derives_each_romanization_once() {
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let recording = {
        let calls = Arc::clone(&calls);
        let inner = stub_deriver("");
        Arc::new(move |roman: &str| {
            calls.lock().unwrap().push(roman.to_owned());
            inner(roman)
        }) as SearchKeyDeriver
    };
    let directory = scratch();
    let store = custom_store(&directory, recording, CustomDictionaryStore::MAX_ENTRIES);
    // 1203 rows: two full chunks of 500 and a partial third; every third row
    // shares a romanization with the one before it (same word, other hanji).
    let rows: Vec<CustomDictionaryRow> = (0..1203)
        .map(|i| {
            CustomDictionaryRow::new(
                &format!("r{}", i - (i % 3 == 2) as usize),
                &format!("字{i}"),
            )
        })
        .collect();
    let result = store.batch_import(&rows).unwrap();
    assert_eq!((result.imported, result.skipped), (1203, 0));
    assert_eq!(store.count().unwrap(), 1203);
    let distinct: std::collections::HashSet<&String> = rows.iter().map(|r| &r.roman).collect();
    assert_eq!(
        calls.lock().unwrap().len(),
        distinct.len(),
        "one derivation per distinct romanization"
    );
}

#[test]
fn an_import_whose_derivation_fails_writes_nothing() {
    let directory = scratch();
    let refusing: SearchKeyDeriver = Arc::new(|roman: &str| {
        if roman == "bad" {
            Some(Vec::new())
        } else {
            stub_deriver("")(roman)
        }
    });
    let store = custom_store(&directory, refusing, CustomDictionaryStore::MAX_ENTRIES);
    let rows = [
        CustomDictionaryRow::new("gua", "我"),
        CustomDictionaryRow::new("bad", "壞"),
    ];
    assert!(matches!(
        store.batch_import(&rows),
        Err(CustomDictionaryError::SearchKeyDerivationFailed { .. })
    ));
    assert_eq!(
        store.count().unwrap(),
        0,
        "the failure happens before the first row lands"
    );
}

#[test]
fn a_romanization_only_entry_is_stored_and_found() {
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    store
        .upsert(&CustomDictionaryRow::new("tsiah", ""))
        .unwrap();
    let found = store.rows_matching(&query_key("tsiah", "tl"), 20);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].hanji, "", "an empty 漢字 column is legitimate");
    assert_eq!(
        store.all_rows().unwrap()[0].created_at.len(),
        19,
        "yyyy-MM-dd HH:mm:ss"
    );
}

// INVARIANT_NEXTWORD_PREV_HANJI_LOOKUP (behavioral-invariants.md §24)
#[test]
fn predictions_read_the_exact_reading_first_then_untagged_then_the_others() {
    // trace: §24 tiers — prev_tl = query (0), '' (1), other (2); within a
    // tier count DESC. 重/tāng → 複 has the highest count but the wrong
    // reading, so it ranks last for a tîng query, and is still returned.
    let directory = scratch();
    let store = UserAssociationStore::new(
        paths(&directory).association,
        JournalMode::Wal,
        UserAssociationStore::shipped_capacity(),
    );
    store.open_blocking();
    for _ in 0..3 {
        store.record(&[pair("重", "tāng", "量", "liōng")]);
    }
    store.record(&[pair("重", "", "要", "iàu")]);
    store.record(&[pair("重", "tîng", "複", "hok")]);
    store.all_rows(); // flush the queued writes

    let rows = store.rows_following("重", "tîng", 10).unwrap();

    let order: Vec<&str> = rows.iter().map(|row| row.next.as_str()).collect();
    assert_eq!(order, vec!["複", "要", "量"]);
    assert_eq!(rows[2].count, 3);
    assert!(rows[0].last_used_ms > 0);
    assert_eq!(store.rows_following("重", "tîng", 1).unwrap().len(), 1);
}

#[test]
fn a_restore_fills_the_room_left_past_duplicates() {
    // trace: import_until_full — the stored row and the file's repeat are
    // skipped without using up the cap, so the later new rows still land
    // until the dictionary holds `limit`; the rest are skipped, no refusal.
    let directory = scratch();
    let store = custom_store(&directory, stub_deriver(""), 3);
    store.upsert(&CustomDictionaryRow::new("a", "甲")).unwrap();

    let rows: Vec<CustomDictionaryRow> = [
        ("a", "甲"),
        ("a", "甲"),
        ("b", "乙"),
        ("c", "丙"),
        ("d", "丁"),
    ]
    .iter()
    .map(|(roman, hanji)| CustomDictionaryRow::new(roman, hanji))
    .collect();
    let result = store.import_until_full(&rows).unwrap();

    assert_eq!(result.imported, 2);
    assert_eq!(store.count().unwrap(), 3);
    assert!(
        matches!(
            store.batch_import(&rows),
            Err(CustomDictionaryError::CapacityReached { .. })
        ),
        "a CSV over the cap is still refused whole"
    );
}

// Unicode form of the stored roman (2026-10-07: an imported dictionary held
// `li` + U+0301 while `dictionary.bin` holds `lí`, and 李 listed twice).

const DECOMPOSED_LI: &str = "li\u{301}";
const PRECOMPOSED_LI: &str = "l\u{ed}";

/// Writes a row the way a build before the NFC boundary did: straight into
/// the table, bypassing the store.
fn insert_raw_row(directory: &tempfile::TempDir, id: &str, roman: &str, hanji: &str) {
    let connection =
        rusqlite::Connection::open(directory.path().join("custom_dictionary.db")).unwrap();
    connection
        .execute(
            "INSERT INTO custom_dictionary (id, roman, hanzi, created_at, updated_at) VALUES (?, ?, ?, '2026-08-26 07:28:12', '2026-08-26 07:28:12');",
            rusqlite::params![id, roman, hanji],
        )
        .unwrap();
}

fn stored_row(store: &CustomDictionaryStore, id: &str) -> CustomDictionaryRow {
    store.row(id).unwrap().expect("row is stored")
}

#[test]
fn every_write_path_stores_the_roman_in_nfc() {
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    let upserted = CustomDictionaryRow::new(DECOMPOSED_LI, "李");
    store.upsert(&upserted).unwrap();
    assert_eq!(stored_row(&store, &upserted.id).roman, PRECOMPOSED_LI);
    // The keys come from the NFC roman too.
    assert_eq!(
        hanji_of(&store.rows_matching(&query_key(PRECOMPOSED_LI, "tl"), 20)),
        ["李"]
    );

    let added = CustomDictionaryRow::new("ta\u{302}i", "台");
    store.add_unless_stored(&added).unwrap();
    assert_eq!(stored_row(&store, &added.id).roman, "t\u{e2}i");

    // In one file, the NFD and NFC spellings of one word are one row.
    let result = store
        .batch_import(&[
            CustomDictionaryRow::new("gi\u{301}", "語"),
            CustomDictionaryRow::new("g\u{ed}", "語"),
        ])
        .unwrap();
    assert_eq!((result.imported, result.skipped), (1, 1));
    // And a file row that matches a stored word once normalised is skipped.
    let result = store
        .batch_import(&[CustomDictionaryRow::new(DECOMPOSED_LI, "李")])
        .unwrap();
    assert_eq!((result.imported, result.skipped), (0, 1));
    assert_eq!(store.count().unwrap(), 3);
}

#[test]
fn the_hanji_keeps_a_compatibility_ideograph() {
    // NFC would fold U+F900 豈 onto U+8C48 豈; the Hanji is stored as chosen.
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    let row = CustomDictionaryRow::new("khi\u{301}", "\u{f900}");
    store.upsert(&row).unwrap();
    let stored = stored_row(&store, &row.id);
    assert_eq!(stored.hanji, "\u{f900}");
    assert_eq!(stored.roman, "kh\u{ed}");
}

// A word written only in romanization has no Hanji (2026-11-07: an imported
// `lán,lán` became a two-script word beside the shipped hanzi-less `lán`), but
// a Latin spelling other than the roman is the user's chosen form (2026-11-09:
// the launch repair erased `khe-thi-bui,KTV` on upgrade from 3.8.0).

#[test]
fn every_write_path_stores_a_hanji_repeating_the_roman_as_no_hanji() {
    // trace: `stored_hanji` — roman-only (`is_roman_only_spelling`) and equal
    // to the row's stored roman once both are NFC with tone marks.
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    let upserted = CustomDictionaryRow::new("lán", "lán");
    store.upsert(&upserted).unwrap();
    assert_eq!(stored_row(&store, &upserted.id).hanji, "");

    let added = CustomDictionaryRow::new("a-lú-mih", "a-lú-mih");
    store.add_unless_stored(&added).unwrap();
    assert_eq!(stored_row(&store, &added.id).hanji, "");

    // trace: stored_roman("tsui2") = "tsuí" = stored_roman("tsuí").
    let digits = CustomDictionaryRow::new("tsui2", "tsuí");
    store.upsert(&digits).unwrap();
    let stored = stored_row(&store, &digits.id);
    assert_eq!((stored.roman.as_str(), stored.hanji.as_str()), ("tsuí", ""));

    // In one file, `ê,ê` and `ê,` are one word; a file row that matches a
    // stored word once its Hanji is blanked is skipped.
    let result = store
        .batch_import(&[
            CustomDictionaryRow::new("ê", "ê"),
            CustomDictionaryRow::new("ê", ""),
            CustomDictionaryRow::new("lán", ""),
        ])
        .unwrap();
    assert_eq!((result.imported, result.skipped), (1, 2));
    assert_eq!(store.count().unwrap(), 4);
}

#[test]
fn a_latin_hanji_other_than_the_roman_is_kept_as_written() {
    // trace: `stored_hanji` — each Hanji is roman-only but differs from the
    // stored roman (abbreviation, capitals, POJ display for a TL roman), or
    // repeats a non-Latin roman (TPS), so none is blanked.
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    for (roman, hanji) in [
        ("khe-thi-bui", "KTV"),
        ("gōo-W-tsi̍t-H", "5W1H"),
        ("tâi-lâm", "Tâi-lâm"),
        ("tsia̍h-pn̄g", "chia̍h-pn̄g"),
        ("ㄌㄢˊ", "ㄌㄢˊ"),
    ] {
        let row = CustomDictionaryRow::new(roman, hanji);
        store.upsert(&row).unwrap();
        assert_eq!(stored_row(&store, &row.id).hanji, hanji, "{roman},{hanji}");
    }

    // One file: the chosen form and the roman-only word are two words.
    let result = store
        .batch_import(&[
            CustomDictionaryRow::new("ok", "OK"),
            CustomDictionaryRow::new("ok", "ok"),
        ])
        .unwrap();
    assert_eq!((result.imported, result.skipped), (2, 0));
}

#[test]
fn a_hanji_with_an_ideograph_or_kana_is_kept_as_written() {
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    for (roman, hanji) in [
        ("pe̍h-phau-phau", "白phau-phau"),
        ("jīn-jîn", "にんじん"),
        ("tâi-gí", "台語"),
    ] {
        let row = CustomDictionaryRow::new(roman, hanji);
        store.upsert(&row).unwrap();
        assert_eq!(stored_row(&store, &row.id).hanji, hanji);
    }
}

#[test]
fn the_list_filter_finds_a_word_typed_in_either_form() {
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    store
        .upsert(&CustomDictionaryRow::new(PRECOMPOSED_LI, "李"))
        .unwrap();
    for filter in [PRECOMPOSED_LI, DECOMPOSED_LI] {
        assert_eq!(store.count_matching(filter).unwrap(), 1, "{filter:?}");
        assert_eq!(hanji_of(&store.rows(filter, 10, 0).unwrap()), ["李"]);
    }
}

#[test]
fn a_launch_rewrites_stored_nfd_romans_and_keeps_everything_else() {
    // trace: `CustomDictionaryStore::normalize_stored_rows_if_needed`,
    // driven through the launch entry point.
    let directory = scratch();
    drop(custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    ));
    insert_raw_row(&directory, "A", DECOMPOSED_LI, "李");
    // Becomes identical to "C" once normalised: both stay.
    insert_raw_row(&directory, "B", DECOMPOSED_LI, "你");
    insert_raw_row(&directory, "C", PRECOMPOSED_LI, "你");
    // Already NFC although it carries combining marks (U+030D, U+0358 have
    // no precomposed form): never rewritten.
    insert_raw_row(&directory, "D", "a\u{30d}-o\u{358}", "鴨烏");
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    store.finish_takeover();

    let a = stored_row(&store, "A");
    assert_eq!(a.roman, PRECOMPOSED_LI);
    assert_eq!(a.hanji, "李");
    assert_eq!(
        (a.created_at.as_str(), a.updated_at.as_str()),
        ("2026-08-26 07:28:12", "2026-08-26 07:28:12"),
        "a repair is not an edit"
    );
    assert_eq!(stored_row(&store, "B").roman, PRECOMPOSED_LI);
    assert_eq!(stored_row(&store, "D").roman, "a\u{30d}-o\u{358}");
    assert_eq!(store.count().unwrap(), 4, "no row is deleted");
}

#[test]
fn a_launch_clears_a_stored_hanji_repeating_the_roman_and_keeps_a_chosen_form() {
    // trace: `CustomDictionaryStore::normalize_stored_rows_if_needed` — a
    // row an older build stored as `lán,lán`, one needing both repairs, one
    // whose roman only matches once rewritten (`lan2` → `lán`), and the
    // chosen Latin forms the 3.9.0 upgrade simulation saw erased.
    let directory = scratch();
    drop(custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    ));
    insert_raw_row(&directory, "A", "lán", "lán");
    insert_raw_row(&directory, "B", "la\u{301}n", "la\u{301}n");
    insert_raw_row(&directory, "C", "pe̍h-phau-phau", "白phau-phau");
    insert_raw_row(&directory, "D", "khe-thi-bui", "KTV");
    insert_raw_row(&directory, "E", "lan2", "lán");
    insert_raw_row(&directory, "F", "tâi-lâm", "Tâi-lâm");
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    store.finish_takeover();

    let a = stored_row(&store, "A");
    assert_eq!((a.roman.as_str(), a.hanji.as_str()), ("lán", ""));
    assert_eq!(
        a.updated_at, "2026-08-26 07:28:12",
        "a repair is not an edit"
    );
    let b = stored_row(&store, "B");
    assert_eq!((b.roman.as_str(), b.hanji.as_str()), ("lán", ""));
    assert_eq!(stored_row(&store, "C").hanji, "白phau-phau");
    assert_eq!(stored_row(&store, "D").hanji, "KTV");
    let e = stored_row(&store, "E");
    assert_eq!((e.roman.as_str(), e.hanji.as_str()), ("lán", ""));
    assert_eq!(stored_row(&store, "F").hanji, "Tâi-lâm");
    assert_eq!(store.count().unwrap(), 6, "no row is deleted");
}

#[test]
fn two_processes_repairing_one_file_leave_it_normalised_once() {
    let directory = scratch();
    drop(custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    ));
    insert_raw_row(&directory, "A", DECOMPOSED_LI, "李");
    insert_raw_row(&directory, "B", "gi\u{301}", "語");
    let ime = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    let settings = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    std::thread::scope(|scope| {
        scope.spawn(|| ime.finish_takeover());
        scope.spawn(|| settings.finish_takeover());
    });
    for store in [&ime, &settings] {
        assert_eq!(stored_row(store, "A").roman, PRECOMPOSED_LI);
        assert_eq!(stored_row(store, "B").roman, "g\u{ed}");
        assert_eq!(store.count().unwrap(), 2);
    }
}

#[test]
fn the_search_keys_of_a_roman_do_not_depend_on_its_unicode_form() {
    // The keys an NFD row was stored under are the keys of its NFC form, so
    // a row written by a build before the NFC boundary stays findable until
    // the launch repair re-derives them.
    use unicode_normalization::UnicodeNormalization;
    for roman in [
        "lí",
        "tâi-gí",
        "sió-bē",
        "hô͘",
        "a̍h-á",
        "tsiūⁿ",
        "tshiū-á",
        "ńg",
        "m̄-bat",
        "khòng-sî",
        "só-sî",
        "Tâi-uân",
    ] {
        let nfc: String = roman.nfc().collect();
        let nfd: String = roman.nfd().collect();
        let keys = |text: &str| {
            derive_custom_search_keys(text).map(|keys| {
                keys.into_iter()
                    .map(|key| (key.family, key.form, key.key))
                    .collect::<Vec<_>>()
            })
        };
        assert!(keys(&nfc).is_some(), "{roman} derives keys");
        assert_eq!(keys(&nfd), keys(&nfc), "{roman}");
    }
}

// A roman saved with tone digits (`tsui2-ong5-tshut`) is stored with the
// marks the digits name: the candidate window shows the stored roman
// (2026-10-08 Linux sim: the digits reached the screen while the learning
// record held `tsuí-ông-tshut`).

#[test]
fn every_write_path_stores_tone_digits_as_marks() {
    // trace: tone_digits_to_marks — `tsui`+2 → TL `ui` marks `i` (`tsuí`),
    // `ong`+5 → `ông`, `tshut` has no digit; `goa`+2 is POJ-spelled (`oa`),
    // open syllable → mark on `o` (`góa`).
    let directory = scratch();
    let store = custom_store(
        &directory,
        Arc::new(derive_custom_search_keys),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    let upserted = CustomDictionaryRow::new("tsui2-ong5-tshut", "水旺出");
    store.upsert(&upserted).unwrap();
    assert_eq!(stored_row(&store, &upserted.id).roman, "tsuí-ông-tshut");

    let added = CustomDictionaryRow::new("goa2", "我");
    store.add_unless_stored(&added).unwrap();
    assert_eq!(stored_row(&store, &added.id).roman, "góa");

    // In one file, the digit and the marked spelling of one word are one row.
    let result = store
        .batch_import(&[
            CustomDictionaryRow::new("tai5-gi2", "台語"),
            CustomDictionaryRow::new("tâi-gí", "台語"),
        ])
        .unwrap();
    assert_eq!((result.imported, result.skipped), (1, 1));
    assert_eq!(store.count().unwrap(), 3);
}

#[test]
fn the_list_filter_finds_a_marked_word_typed_with_digits() {
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    store
        .upsert(&CustomDictionaryRow::new("tsuí-ông-tshut", "水旺出"))
        .unwrap();
    for filter in ["tsui2", "tsuí", "ong5-tshut"] {
        assert_eq!(store.count_matching(filter).unwrap(), 1, "{filter:?}");
    }
}

#[test]
fn a_launch_rewrites_stored_tone_digit_romans_and_rederives_their_keys() {
    let directory = scratch();
    let stores = UserDataStores::new(directory.path().to_path_buf());
    stores.custom_dictionary.open_blocking();
    drop(stores);
    insert_raw_row(&directory, "A", "tsui2-ong5-tshut", "水旺出");
    // A fused digit run is kept as written: splitting it would invent
    // syllable boundaries.
    insert_raw_row(&directory, "B", "tsui2ong5tshut", "水旺出");
    let store = custom_store(
        &directory,
        Arc::new(derive_custom_search_keys),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    store.finish_takeover();

    let a = stored_row(&store, "A");
    assert_eq!(a.roman, "tsuí-ông-tshut");
    assert_eq!(
        (a.created_at.as_str(), a.updated_at.as_str()),
        ("2026-08-26 07:28:12", "2026-08-26 07:28:12"),
        "a repair is not an edit"
    );
    assert_eq!(stored_row(&store, "B").roman, "tsui2ong5tshut");
    // A's keys are the marked roman's, as a fresh save would store them.
    let connection =
        rusqlite::Connection::open(directory.path().join("custom_dictionary.db")).unwrap();
    let mut statement = connection
        .prepare(
            "SELECT family, form, key FROM custom_search_key WHERE entry_id = 'A' ORDER BY family, form, key;",
        )
        .unwrap();
    let stored_keys: Vec<(String, String, String)> = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let mut fresh_keys: Vec<(String, String, String)> = derive_custom_search_keys("tsuí-ông-tshut")
        .expect("keys")
        .into_iter()
        .map(|key| (key.family.to_string(), key.form.to_string(), key.key))
        .collect();
    fresh_keys.sort();
    fresh_keys.dedup();
    assert_eq!(stored_keys, fresh_keys);
}

#[test]
fn a_repaired_poj_roman_with_reordered_marks_stays_findable() {
    // `so` + U+0358 + U+030D (tone 8 typed after the dot) is not NFC — NFC
    // puts U+030D (class 230) before U+0358 (class 232). The repair keeps the
    // keys the row was stored under; the real derivation finds it after.
    let directory = scratch();
    let stores = UserDataStores::new(directory.path().to_path_buf());
    stores.custom_dictionary.open_blocking();
    drop(stores);
    insert_raw_row(&directory, "A", "so\u{358}\u{30d}", "嗽");
    let store = custom_store(
        &directory,
        Arc::new(derive_custom_search_keys),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    store.finish_takeover();
    assert_eq!(stored_row(&store, "A").roman, "so\u{30d}\u{358}");
    let query = derive_custom_query_key("soo", "tl").expect("a query key");
    assert_eq!(hanji_of(&store.rows_matching(&query, 20)), ["嗽"]);
}

#[test]
fn custom_rows_tied_on_their_edit_time_page_in_id_order() {
    let directory = scratch();
    let store = custom_store(
        &directory,
        stub_deriver(""),
        CustomDictionaryStore::MAX_ENTRIES,
    );
    // An import stamps every row with one second.
    for (id, roman) in [("c", "gua"), ("a", "li"), ("b", "i")] {
        let mut row = CustomDictionaryRow::with_id(id, roman, "字");
        row.updated_at = "2026-11-06T00:00:00Z".to_owned();
        store.upsert(&row).unwrap();
    }

    // trace: ties break on `id`, so offset pages cut a -> b | c.
    let ids =
        |rows: Vec<CustomDictionaryRow>| rows.into_iter().map(|row| row.id).collect::<Vec<_>>();
    assert_eq!(ids(store.rows("", 2, 0).unwrap()), ["a", "b"]);
    assert_eq!(ids(store.rows("", 2, 2).unwrap()), ["c"]);
}

#[test]
fn learning_stores_normalize_pure_hanji_neutral_tones_and_keep_hanlo_and_custom_untouched() {
    let directory = scratch();
    let stores = UserDataStores::new(directory.path().to_path_buf());
    stores.frequency.open_blocking();
    stores.learned_phrases.open_blocking();
    stores.association.open_blocking();
    stores.custom_dictionary.open_blocking();

    // Frequency: write/read normalize pure-Hanji neutral tones, keep Han-Lo `--`.
    stores.frequency.record("會記--得", "ē-kì--tit");
    stores.frequency.record("記--起-來", "kì--khí-lâi");
    stores.frequency.record("邊--a", "pinn--á");
    let freq_rows = stores.frequency.all_rows().unwrap();
    assert_eq!(freq_rows.len(), 3);
    assert!(freq_rows
        .iter()
        .any(|r| r.word == "會記得" && r.tl == "ē-kì--tit" && r.count == 1));
    assert!(freq_rows
        .iter()
        .any(|r| r.word == "記起來" && r.tl == "kì--khí-lâi" && r.count == 1));
    assert!(freq_rows
        .iter()
        .any(|r| r.word == "邊--a" && r.tl == "pinn--á" && r.count == 1));

    let queried = stores
        .frequency
        .rows_for_words(&[
            "會記--得".to_owned(),
            "會記得".to_owned(),
            "邊--a".to_owned(),
        ])
        .unwrap();
    assert_eq!(
        queried.len(),
        2,
        "會記--得 & 會記得 dedupe to one query key"
    );
    assert!(queried.iter().any(|r| r.word == "會記得"));
    assert!(queried.iter().any(|r| r.word == "邊--a"));

    // Learned phrases: learn_phrase and touch_phrase normalize pure Hanji, keep Han-Lo.
    stores
        .learned_phrases
        .learn_phrase("記--起-來", "kì--khí-lâi");
    stores.learned_phrases.touch_phrase("記起來", "kì--khí-lâi");
    stores.learned_phrases.learn_phrase("邊--a", "pinn--á");
    let learned_rows = stores.learned_phrases.all_rows().unwrap();
    assert_eq!(learned_rows.len(), 2);
    assert!(learned_rows
        .iter()
        .any(|r| r.hanji == "記起來" && r.canonical_tl == "kì--khí-lâi" && r.learn_count == 2));
    assert!(learned_rows
        .iter()
        .any(|r| r.hanji == "邊--a" && r.canonical_tl == "pinn--á" && r.learn_count == 1));

    // Association: record and rows_following normalize pure Hanji, keep Han-Lo.
    stores.association.record(&[
        pair("會記--得", "ē-kì--tit", "記--起-來", "kì--khí-lâi"),
        pair("邊--a", "pinn--á", "尾--à", "bué--à"),
    ]);
    let assoc_rows = stores.association.all_rows().unwrap();
    assert_eq!(assoc_rows.len(), 2);
    assert!(assoc_rows.iter().any(|r| {
        r.pair.previous == "會記得"
            && r.pair.previous_tl == "ē-kì--tit"
            && r.pair.next == "記起來"
            && r.pair.next_tl == "kì--khí-lâi"
    }));
    assert!(assoc_rows.iter().any(|r| {
        r.pair.previous == "邊--a"
            && r.pair.previous_tl == "pinn--á"
            && r.pair.next == "尾--à"
            && r.pair.next_tl == "bué--à"
    }));
    let following = stores
        .association
        .rows_following("會記--得", "ē-kì--tit", 10)
        .unwrap();
    assert_eq!(following.len(), 1);
    assert_eq!(following[0].next, "記起來");

    // Backup import merges normalized pure Hanji and leaves custom_dictionary `--` intact.
    let backup_json = r#"{
      "version": 2,
      "exportedAt": "2026-11-14T00:00:00Z",
      "platform": "macos",
      "appVersion": "3.9.0",
      "customDictionary": [
        { "roman": "ē-kì--tit", "hanzi": "會記--得" }
      ],
      "userFrequency": [
        { "word": "會記--得", "tl": "ē-kì--tit", "count": 4, "lastUsed": "" }
      ],
      "userAssociation": [
        { "prevWord": "會記--得", "prevTl": "ē-kì--tit", "nextWord": "記--起-來", "nextTl": "kì--khí-lâi", "count": 3, "lastUsed": "" }
      ]
    }"#;
    userdata::import_backup(&stores, backup_json.as_bytes()).unwrap();

    let merged_freq = stores
        .frequency
        .rows_for_words(&["會記得".to_owned()])
        .unwrap();
    assert_eq!(merged_freq.len(), 1);
    assert_eq!(merged_freq[0].word, "會記得");
    assert_eq!(
        merged_freq[0].count, 4,
        "existing 1 and imported 4 merged on stripped key (larger count wins)"
    );

    let merged_assoc = stores
        .association
        .rows_following("會記得", "ē-kì--tit", 10)
        .unwrap();
    assert_eq!(merged_assoc.len(), 1);
    assert_eq!(merged_assoc[0].next, "記起來");
    assert_eq!(
        merged_assoc[0].count, 3,
        "existing 1 and imported 3 merged on stripped key (larger count wins)"
    );

    let custom_rows = stores.custom_dictionary.all_rows().unwrap();
    assert!(
        custom_rows
            .iter()
            .any(|r| r.roman == "ē-kì--tit" && r.hanji == "會記--得"),
        "custom_dictionary must preserve user-entered `--`: {custom_rows:?}"
    );
}

#[test]
fn lone_single_hyphen_custom_words_stay_intact_across_learning_stores() {
    let directory = scratch();
    let stores = UserDataStores::new(directory.path().to_path_buf());
    stores.frequency.open_blocking();
    stores.learned_phrases.open_blocking();
    stores.association.open_blocking();

    // A user custom entry `一-六` (`it-lio̍k`) has no `--` neutral-tone boundary;
    // recording and querying must keep the literal `-` so runtime writes, reads,
    // and SQLite `LIKE '%--%'` migrations agree on the exact key.
    stores.frequency.record("一-六", "it-lio̍k");
    stores
        .frequency
        .record("九--月 重-陽", "káu--gue̍h tiông-iông");
    assert_eq!(stores.frequency.all_rows().unwrap().len(), 2);
    let freq_rows = stores
        .frequency
        .rows_for_words(&["一-六".to_owned(), "九--月 重-陽".to_owned()])
        .unwrap();
    assert_eq!(freq_rows.len(), 2);
    assert!(freq_rows
        .iter()
        .any(|r| r.word == "一-六" && r.tl == "it-lio̍k" && r.count == 1));
    assert!(freq_rows
        .iter()
        .any(|r| r.word == "九月 重-陽" && r.tl == "káu--gue̍h tiông-iông" && r.count == 1));

    stores.learned_phrases.learn_phrase("一-六", "it-lio̍k");
    stores.learned_phrases.touch_phrase("一-六", "it-lio̍k");
    let learned = stores.learned_phrases.all_rows().unwrap();
    assert_eq!(learned.len(), 1);
    assert_eq!(learned[0].hanji, "一-六");
    assert_eq!(learned[0].learn_count, 2);

    stores
        .association
        .record(&[pair("一-六", "it-lio̍k", "轉--去", "tńg--khì")]);
    assert_eq!(stores.association.all_rows().unwrap().len(), 1);
    let following = stores
        .association
        .rows_following("一-六", "it-lio̍k", 10)
        .unwrap();
    assert_eq!(following.len(), 1);
    assert_eq!(following[0].next, "轉去");
}

#[test]
fn all_rows_and_backup_rows_wait_out_another_connections_delete_journal_lock() {
    let directory = scratch();
    let files = paths(&directory);
    let stores = UserDataStores::at(files.clone(), JournalMode::Delete);
    stores.open_blocking();
    stores.frequency.record("台灣", "tâi-uân");
    stores
        .association
        .record(&[pair("食", "tsia̍h", "飯", "pn̄g")]);
    stores.learned_phrases.learn_phrase("記起來", "kì-khí-lâi");
    assert_eq!(stores.frequency.all_rows().unwrap().len(), 1);
    assert_eq!(stores.association.all_rows().unwrap().len(), 1);
    assert_eq!(stores.learned_phrases.backup_rows().unwrap().len(), 1);

    let assert_waits_out_lock = |path: &std::path::Path, check: &dyn Fn()| {
        let holder = rusqlite::Connection::open(path).unwrap();
        holder.execute_batch("BEGIN EXCLUSIVE;").unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(60));
            holder.execute_batch("COMMIT;").unwrap();
        });
        check();
        release.join().unwrap();
    };

    assert_waits_out_lock(&files.frequency, &|| {
        assert_eq!(stores.frequency.all_rows().unwrap().len(), 1);
    });
    assert_waits_out_lock(&files.association, &|| {
        assert_eq!(stores.association.all_rows().unwrap().len(), 1);
    });
    assert_waits_out_lock(&files.learned_phrases, &|| {
        assert_eq!(stores.learned_phrases.backup_rows().unwrap().len(), 1);
        assert_eq!(stores.learned_phrases.all_rows().unwrap().len(), 1);
    });
}

#[test]
fn custom_dictionary_find_canonical_reading_handles_exact_relaxed_poj_and_polarity() {
    let directory = scratch();
    let store = custom_store(&directory, Arc::new(derive_custom_search_keys), 100);
    store
        .upsert(&CustomDictionaryRow::new("Tân-Sann", "陳三"))
        .unwrap();
    store
        .upsert(&CustomDictionaryRow::new("chhia-thâu", "車頭"))
        .unwrap();
    store
        .upsert(&CustomDictionaryRow::new("--khí-lâi", "起來"))
        .unwrap();
    store
        .upsert(&CustomDictionaryRow::new("hōo--guá", "予我"))
        .unwrap();

    // Exact canonical-TL match (stored "Tân-Sann" folds case to "tân-sann").
    assert_eq!(
        store.find_canonical_reading("陳三", "tân-sann", true, InputMode::Tl),
        Some("tân-sann".to_string())
    );
    assert_eq!(
        store.find_canonical_reading("陳三", "tân-sann", false, InputMode::Tl),
        Some("tân-sann".to_string())
    );

    // Relaxed separator match when exact_separators = false; rejected when true.
    assert_eq!(
        store.find_canonical_reading("陳三", "tân sann", false, InputMode::Tl),
        Some("tân-sann".to_string())
    );
    assert_eq!(
        store.find_canonical_reading("陳三", "tân sann", true, InputMode::Tl),
        None
    );
    assert_eq!(
        store.find_canonical_reading("予我", "hōo-guá", false, InputMode::Tl),
        Some("hōo--guá".to_string())
    );
    assert_eq!(
        store.find_canonical_reading("予我", "hōo-guá", true, InputMode::Tl),
        None
    );

    // POJ stored roman folds to canonical TL under both POJ and TL modes.
    for mode in [InputMode::Poj, InputMode::Tl, InputMode::Tps] {
        assert_eq!(
            store.find_canonical_reading("車頭", "tshia-thâu", false, mode),
            Some("tshia-thâu".to_string())
        );
        assert_eq!(
            store.find_canonical_reading("車頭", "tshia thâu", false, mode),
            Some("tshia-thâu".to_string())
        );
    }

    // Leading `--` polarity guard even when exact_separators = false.
    assert_eq!(
        store.find_canonical_reading("起來", "--khí-lâi", false, InputMode::Tl),
        Some("--khí-lâi".to_string())
    );
    assert_eq!(
        store.find_canonical_reading("起來", "khí-lâi", false, InputMode::Tl),
        None
    );
    assert_eq!(
        store.find_canonical_reading("予我", "--hōo-guá", false, InputMode::Tl),
        None
    );

    // Tone mismatch and empty inputs rejected.
    assert_eq!(
        store.find_canonical_reading("陳三", "tân-sàn", false, InputMode::Tl),
        None
    );
    assert_eq!(
        store.find_canonical_reading("", "tân-sann", false, InputMode::Tl),
        None
    );
    assert_eq!(
        store.find_canonical_reading("陳三", "", false, InputMode::Tl),
        None
    );
}
