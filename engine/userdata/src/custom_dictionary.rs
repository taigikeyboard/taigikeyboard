//! The words the user added themselves, and the keys that make them findable
//! from any romanization. Port of the former Swift `CustomDictionaryStore`;
//! SQL byte-identical apart from the keystroke order (`KEYSTROKE_ORDER`), the
//! restored times (#1032) and the other readings of a TPS key
//! (`OtherReadings`).

use crate::database::{
    deferred_transaction, has_column, immediate_transaction, is_taken_over, mark_taken_over,
    user_version, JournalMode, StoreSchema, UserDataDatabase, UserDataDatabaseError,
};
use crate::timestamp::{utc_timestamp_now, RESTORED_TIMESTAMP_SQL};
use crate::tps_readings::{exact_patterns, is_not_literal_sql, prefix_patterns, KeyPattern};
use phonetics::api::{CustomSearchKey, InputMode};
use rusqlite::{params, CachedStatement, Connection, OptionalExtension};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

const TABLE_NAME: &str = "custom_dictionary";
const SEARCH_KEY_TABLE_NAME: &str = "custom_search_key";
/// Raise it when `derive_custom_search_keys` changes:
/// `rederive_search_keys_if_needed` then rebuilds every entry's keys once.
/// v11 (2026-12-23): TL `eng` is filed under its own keys (`ㄝㄥ`, `teng`)
/// beside POJ's `ing`. The number is above every stamp in use (Android's
/// former `DATABASE_VERSION` 10, iOS 6, macOS / desktop 4; portability D5), so
/// files the engine had already taken over are rebuilt too. A file above it is
/// from a later build and stays closed.
const SCHEMA_VERSION: i64 = 11;
/// One transaction per this many accepted rows, so a large import never
/// holds the write lock for its whole run.
const IMPORT_CHUNK_SIZE: usize = 500;

/// How a stored roman becomes the keys it is findable under. Injected so a
/// test can drive the store without the engine, and because the shipped
/// implementation is an engine round-trip that must happen OUTSIDE the
/// write transaction.
pub type SearchKeyDeriver = Arc<dyn Fn(&str) -> Option<Vec<CustomSearchKey>> + Send + Sync>;

/// Why a custom-dictionary write did not happen.
#[derive(Debug, thiserror::Error)]
pub enum CustomDictionaryError {
    /// The dictionary already holds `limit` words and this would be one
    /// more. Editing an entry that is already there is never refused.
    #[error("custom dictionary is full (max {limit} entries)")]
    CapacityReached {
        /// Maximum number of entries allowed in the dictionary.
        limit: usize,
    },
    /// The engine could not derive the search keys. The row is not written:
    /// an entry with no side keys is visible in the list and unreachable
    /// from the keyboard, which is worse than a refusal.
    #[error("could not derive search keys for {roman}")]
    SearchKeyDerivationFailed {
        /// Romanization whose search keys could not be derived.
        roman: String,
    },
    /// Underlying SQLite store failure.
    #[error(transparent)]
    Database(#[from] UserDataDatabaseError),
}

impl From<rusqlite::Error> for CustomDictionaryError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(UserDataDatabaseError::Sqlite(error))
    }
}

/// What a CSV import did. `skipped` does not say why — a duplicate, the cap
/// and a rejected row all land in one bucket, as on iOS and Android.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustomDictionaryImportResult {
    /// Entries newly inserted by the import.
    pub imported: usize,
    /// Entries skipped because they were duplicates, invalid, or exceeded the cap.
    pub skipped: usize,
}

/// What makes two entries the same word to an import: the same word spelled
/// the same way (a file has no ids).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CustomDictionaryIdentity {
    /// Stored romanization spelling.
    pub roman: String,
    /// Stored Hanji spelling (empty for romanization-only entries).
    pub hanji: String,
}

/// A word the user added: the romanization as typed (TL or POJ display form —
/// the spelling is never folded; the engine canonicalises per mode), stored
/// in Unicode NFC so a decomposed import (`li` + U+0301) and a precomposed
/// keyboard `lí` are one stored form, with each syllable's tone digit written
/// as its mark (`tsui2-ong5-tshut` is stored `tsuí-ông-tshut`; `stored_roman`),
/// and the Hanji it stands for, which may be empty: a word written only in
/// romanization has none, so a Hanji column repeating the roman (`lán,lán`) is
/// stored empty, as the dictionary pipeline stores its rows; a Latin spelling
/// that differs from the roman (`khe-thi-bui,KTV`, `tâi-lâm,Tâi-lâm`) is the
/// form the user chose and is kept (`stored_hanji`). Timestamps
/// are the stored `yyyy-MM-dd HH:mm:ss` UTC text. CROSS-PLATFORM INVARIANT — the stored
/// shape is the engine's; iOS `CustomDictionaryEntry` / macOS
/// `CustomDictionaryRow` are page views of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomDictionaryRow {
    /// Stable across edits so the side table can be replaced rather than
    /// accumulated — a UUID, because editing either column keeps identity.
    pub id: String,
    /// Romanization as given; persisted in Unicode NFC with tone marks (`stored_roman`).
    pub roman: String,
    /// Hanji text as given; empty when romanization-only once persisted (`stored_hanji`).
    pub hanji: String,
    /// Creation timestamp (`yyyy-MM-dd HH:mm:ss` UTC).
    pub created_at: String,
    /// Last-update timestamp (`yyyy-MM-dd HH:mm:ss` UTC).
    pub updated_at: String,
}

impl CustomDictionaryRow {
    /// Creates a row with a freshly generated uppercase UUIDv4 identifier and current UTC timestamps.
    pub fn new(roman: &str, hanji: &str) -> Self {
        Self::with_id(
            &uuid::Uuid::new_v4().to_string().to_uppercase(),
            roman,
            hanji,
        )
    }

    /// Creates a row with an explicit `id` and current UTC timestamps.
    pub fn with_id(id: &str, roman: &str, hanji: &str) -> Self {
        let now = utc_timestamp_now();
        Self {
            id: id.to_owned(),
            roman: roman.to_owned(),
            hanji: hanji.to_owned(),
            created_at: now.clone(),
            updated_at: now,
        }
    }

    /// Returns this row's `(roman, hanji)` import-dedup identity.
    pub fn identity(&self) -> CustomDictionaryIdentity {
        CustomDictionaryIdentity {
            roman: self.roman.clone(),
            hanji: self.hanji.clone(),
        }
    }
}

/// The user's own dictionary: reads it on the keystroke path, writes it
/// when the user asks.
pub struct CustomDictionaryStore {
    database: UserDataDatabase,
    derive_search_keys: SearchKeyDeriver,
    entry_limit: usize,
}

/// The keystroke path's order under one key: filed first, then Hanji — never
/// the per-device UUID, so homophones keep their order across a `.taigi`
/// restore, which carries `createdAt` but mints new ids (#1032).
const KEYSTROKE_ORDER: &str = "entry.roman, entry.created_at, entry.hanzi, entry.id";

/// One read's search for the other readings of TPS keys (§35). It keeps the
/// statement for the whole read: `prepare_cached` per key would put it back in
/// the cache between keys, which clears its bindings, and SQLite plans the
/// query again after that, since it looks at bound values (`family`, `form`)
/// when it plans.
struct OtherReadings<'connection> {
    connection: &'connection Connection,
    statement: Option<CachedStatement<'connection>>,
}

impl<'connection> OtherReadings<'connection> {
    fn new(connection: &'connection Connection) -> Self {
        Self {
            connection,
            statement: None,
        }
    }

    /// Prepared on first use: a key with one reading needs no statement.
    fn statement(&mut self) -> rusqlite::Result<&mut CachedStatement<'connection>> {
        let statement = match self.statement.take() {
            Some(statement) => statement,
            // `|| ''` keeps SQLite from re-planning the statement on every bind.
            None => self.connection.prepare_cached(&format!(
                "SELECT entry.id, entry.roman, entry.hanzi, entry.created_at, entry.updated_at\nFROM {TABLE_NAME} AS entry\nJOIN {SEARCH_KEY_TABLE_NAME} AS search_key ON search_key.entry_id = entry.id\nWHERE search_key.family = ?1 AND search_key.form = ?2\n  AND search_key.key >= ?3 AND search_key.key < ?4\n  AND search_key.key GLOB (?5 || '')\n  AND {}\nGROUP BY entry.id\nORDER BY MIN(length(search_key.key)), {KEYSTROKE_ORDER};",
                is_not_literal_sql("search_key.key", "?6")
            ))?,
        };
        Ok(self.statement.insert(statement))
    }

    /// Appends the entries with a `form` key under one of `patterns`, the other
    /// readings of the TPS `query_key`, that `seen` does not hold yet: shortest
    /// key first, at most `limit` new ones per pattern.
    fn push(
        &mut self,
        query_key: &CustomSearchKey,
        form: &str,
        patterns: &[KeyPattern],
        limit: usize,
        seen: &mut HashSet<String>,
        rows: &mut Vec<CustomDictionaryRow>,
    ) -> rusqlite::Result<()> {
        for pattern in patterns {
            let matched = self.statement()?.query_map(
                params![
                    query_key.family,
                    form,
                    pattern.range_start,
                    pattern.range_end,
                    pattern.glob,
                    query_key.key
                ],
                decode_row,
            )?;
            let mut added = 0;
            for row in matched {
                if added == limit {
                    break;
                }
                let row = row?;
                if seen.insert(row.id.clone()) {
                    rows.push(row);
                    added += 1;
                }
            }
        }
        Ok(())
    }
}

/// Newest edit first; `id` breaks ties (an import stamps thousands of rows with
/// one second), so pages cut by offset never skip or repeat a row.
const LISTED_ORDER: &str = "updated_at DESC, id";

impl CustomDictionaryStore {
    /// Most entries one dictionary holds, on every platform.
    pub const MAX_ENTRIES: usize = 30_000;
    /// What the keystroke path is handed — the iOS call site's 20.
    pub const KEYSTROKE_LIMIT: usize = 20;

    /// `entry_limit` is injectable ONLY so a test can reach the cap without
    /// writing 30000 rows.
    pub fn new(
        path: PathBuf,
        journal: JournalMode,
        derive_search_keys: SearchKeyDeriver,
        entry_limit: usize,
    ) -> Self {
        Self {
            database: UserDataDatabase::new(
                "CustomDictionaryStore",
                path,
                journal,
                StoreSchema {
                    apply: apply_schema,
                    max_known_version: SCHEMA_VERSION,
                    // Taken over once the keys are re-derived.
                    marks_takeover_on_open: false,
                },
            ),
            derive_search_keys,
            entry_limit,
        }
    }

    /// True once the database file is open and its schema has been applied.
    pub fn is_ready(&self) -> bool {
        self.database.is_ready()
    }

    /// Enqueues opening the database and applying its schema on the background worker.
    pub fn open(&self) {
        self.database.open();
    }

    /// Opens the database synchronously, blocking until the schema is ready.
    pub fn open_blocking(&self) {
        self.database.open_blocking();
    }

    // Keystroke path

    /// The entries the composition being typed may offer. Synchronous and
    /// best-effort: a store that is not open answers `[]` rather than making
    /// the keystroke wait. The query's own form matches as a prefix (the
    /// engine then keeps only the words whose final syllable the typed
    /// input reaches, `lexicon::continuous::custom_reach`); an abbreviation
    /// row matches only when it IS the query, as a dictionary abbreviation
    /// does on the keystroke path. Grouped per entry because one entry owns
    /// several side rows, shortest matched key first so `limit` is spent on
    /// the words nearest the typed input before the long extensions the
    /// engine drops — that narrows the starvation, it cannot rule it out.
    ///
    /// A TPS key's other readings (§35, `ㄍㄠㆵㄞ` → `ㄍㄠㄉㄞ`) follow, words
    /// and then abbreviations, each under its own `limit`: the store does not
    /// know where a typed space closed a syllable, so readings the engine
    /// will reject must not cost the literal key's words their place.
    pub fn keystroke_rows(
        &self,
        query_key: &CustomSearchKey,
        limit: usize,
    ) -> Vec<CustomDictionaryRow> {
        self.database
            .read(|connection| {
                let mut statement = connection.prepare_cached(&format!(
                    "SELECT entry.id, entry.roman, entry.hanzi, entry.created_at, entry.updated_at\nFROM {TABLE_NAME} AS entry\nJOIN {SEARCH_KEY_TABLE_NAME} AS search_key ON search_key.entry_id = entry.id\nWHERE search_key.family = ?1\n  AND ((search_key.form = ?2 AND search_key.key LIKE ?3 || '%')\n    OR (search_key.form = 'abbrev' AND search_key.key = ?3))\nGROUP BY entry.id\nORDER BY MIN(length(search_key.key)), {KEYSTROKE_ORDER}\nLIMIT ?4;"
                ))?;
                let mut rows = statement
                    .query_map(
                        params![query_key.family, query_key.form, query_key.key, limit as i64],
                        decode_row,
                    )?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                let words = prefix_patterns(query_key);
                let abbreviations = exact_patterns(query_key);
                let mut seen = rows.iter().map(|row| row.id.clone()).collect();
                let mut other_readings = OtherReadings::new(connection);
                other_readings.push(
                    query_key, query_key.form, &words, limit, &mut seen, &mut rows,
                )?;
                other_readings.push(
                    query_key, "abbrev", &abbreviations, limit, &mut seen, &mut rows,
                )?;
                Ok(rows)
            })
            .unwrap_or_default()
    }

    /// The entries one of whose search keys EQUALS one of `query_keys` — the
    /// toneless bodies of a walk's edges (`phonetics::api::toneless_edge_key`:
    /// a TPS conversion walk, a TL / POJ fetch's sentence walk), so a custom
    /// word anywhere in
    /// the walked text meets its edge — at most `limit` per key, each entry
    /// once, in one read: the store answers every key or none. A TPS key's
    /// other readings follow its own rows. Best-effort like
    /// [`keystroke_rows`](Self::keystroke_rows).
    pub fn rows_with_keys(
        &self,
        query_keys: &[CustomSearchKey],
        limit: usize,
    ) -> Vec<CustomDictionaryRow> {
        self.database
            .read(|connection| {
                // One transaction: a file lock per read, not per statement.
                deferred_transaction(connection, |connection| {
                    let mut statement = connection.prepare_cached(&format!(
                        "SELECT DISTINCT entry.id, entry.roman, entry.hanzi, entry.created_at, entry.updated_at\nFROM {TABLE_NAME} AS entry\nJOIN {SEARCH_KEY_TABLE_NAME} AS search_key ON search_key.entry_id = entry.id\nWHERE search_key.family = ?1 AND search_key.form = ?2 AND search_key.key = ?3\nORDER BY {KEYSTROKE_ORDER}\nLIMIT ?4;"
                    ))?;
                    let mut other_readings = OtherReadings::new(connection);
                    let mut seen = HashSet::new();
                    let mut rows = Vec::new();
                    for query_key in query_keys {
                        let matched = statement.query_map(
                            params![query_key.family, query_key.form, query_key.key, limit as i64],
                            decode_row,
                        )?;
                        for row in matched {
                            let row = row?;
                            if seen.insert(row.id.clone()) {
                                rows.push(row);
                            }
                        }
                        other_readings.push(
                            query_key,
                            query_key.form,
                            &exact_patterns(query_key),
                            limit,
                            &mut seen,
                            &mut rows,
                        )?;
                    }
                    Ok(rows)
                })
            })
            .unwrap_or_default()
    }

    /// If the custom dictionary holds an entry for `hanji` matching `canonical_tl`
    /// under `input_mode`, returns the canonical TL that entry ranks and counts
    /// under (`canonical_tl_form(roman, stored_roman_mode(roman, input_mode))`).
    ///
    /// An exact canonical-TL match always wins. When `exact_separators` is `false`,
    /// a separator-insensitive, tone-preserving match (`roman_reading_eq`, matching
    /// leading `--` polarity) also resolves to the stored entry's canonical TL
    /// (deterministic in `KEYSTROKE_ORDER`). Best-effort on the reader connection:
    /// returns `None` when the store is closed or busy.
    pub fn find_canonical_reading(
        &self,
        hanji: &str,
        canonical_tl: &str,
        exact_separators: bool,
        input_mode: InputMode,
    ) -> Option<String> {
        if hanji.is_empty() || canonical_tl.is_empty() {
            return None;
        }
        let reading_leading_khinsiann = canonical_tl.starts_with("--");
        self.database
            .read(|connection| {
                let mut statement = connection.prepare_cached(&format!(
                    "SELECT entry.roman FROM {TABLE_NAME} AS entry WHERE entry.hanzi = ? ORDER BY {KEYSTROKE_ORDER};"
                ))?;
                let romans = statement.query_map(params![hanji], |row| row.get::<_, String>(0))?;
                let mut best_relaxed: Option<String> = None;
                for roman in romans {
                    let roman = roman?;
                    let stored_tl = phonetics::api::canonical_tl_form(
                        &roman,
                        phonetics::api::stored_roman_mode(&roman, input_mode),
                    );
                    if stored_tl == canonical_tl {
                        return Ok(Some(stored_tl));
                    }
                    if !exact_separators
                        && best_relaxed.is_none()
                        && stored_tl.starts_with("--") == reading_leading_khinsiann
                        && phonetics::api::roman_reading_eq(&stored_tl, canonical_tl)
                    {
                        best_relaxed = Some(stored_tl);
                    }
                }
                Ok(best_relaxed)
            })
            .flatten()
    }

    // Settings path

    /// The entries matching `query_key` for the dictionary search page,
    /// prefix-matched on both the query's form and the abbreviation — the
    /// system dictionary search's own union (`lexicon::search`), the TL `eng`
    /// spelling of a TPS query included (`phonetics::respell_tps_eng`).
    /// `DISTINCT` because one entry owns several side rows.
    pub fn rows_matching(
        &self,
        query_key: &CustomSearchKey,
        limit: usize,
    ) -> Vec<CustomDictionaryRow> {
        let eng_key = phonetics::respell_tps_eng(&query_key.key);
        let eng_key = eng_key.as_ref().unwrap_or(&query_key.key);
        self.database
            .read(|connection| {
                let mut statement = connection.prepare_cached(&format!(
                    "SELECT DISTINCT entry.id, entry.roman, entry.hanzi, entry.created_at, entry.updated_at\nFROM {TABLE_NAME} AS entry\nJOIN {SEARCH_KEY_TABLE_NAME} AS search_key ON search_key.entry_id = entry.id\nWHERE search_key.family = ?\n  AND search_key.form IN (?, 'abbrev')\n  AND (search_key.key LIKE ? || '%' OR search_key.key LIKE ? || '%')\nORDER BY entry.roman\nLIMIT ?;"
                ))?;
                let rows = statement.query_map(
                    params![
                        query_key.family,
                        query_key.form,
                        query_key.key,
                        eng_key,
                        limit as i64
                    ],
                    decode_row,
                )?;
                rows.collect()
            })
            .unwrap_or_default()
    }

    // User-driven writes

    /// Every entry, newest edit first — the order the settings list shows.
    /// Unbounded, for the export.
    pub fn all_rows(&self) -> Result<Vec<CustomDictionaryRow>, CustomDictionaryError> {
        self.database.perform::<_, CustomDictionaryError>(|connection| {
            let mut statement = connection.prepare(&format!(
                "SELECT id, roman, hanzi, created_at, updated_at\nFROM {TABLE_NAME}\nORDER BY updated_at DESC;"
            ))?;
            let rows = statement.query_map([], decode_row)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// A page of entries for the settings list in `LISTED_ORDER`. The filter
    /// and the limit are both SQL. `LIKE` is case-insensitive for
    /// ASCII, which is the romanization; Hanji have no case to fold.
    pub fn rows(
        &self,
        filter: &str,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<CustomDictionaryRow>, CustomDictionaryError> {
        let trimmed = filter.trim().to_owned();
        self.database.perform::<_, CustomDictionaryError>(move |connection| {
            if trimmed.is_empty() {
                let mut statement = connection.prepare(&format!(
                    "SELECT id, roman, hanzi, created_at, updated_at\nFROM {TABLE_NAME}\nORDER BY {LISTED_ORDER}\nLIMIT ? OFFSET ?;"
                ))?;
                let rows = statement.query_map(params![limit as i64, offset as i64], decode_row)?;
                return Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?);
            }
            let (roman_pattern, hanji_pattern) = filter_patterns(&trimmed);
            let mut statement = connection.prepare(&format!(
                "SELECT id, roman, hanzi, created_at, updated_at\nFROM {TABLE_NAME}\nWHERE roman LIKE ? ESCAPE '\\' OR hanzi LIKE ? ESCAPE '\\'\nORDER BY {LISTED_ORDER}\nLIMIT ? OFFSET ?;"
            ))?;
            let rows = statement.query_map(params![roman_pattern, hanji_pattern, limit as i64, offset as i64], decode_row)?;
            Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
        })
    }

    /// The stored row with `id`, times included — what an edit page shows
    /// after a save.
    pub fn row(&self, id: &str) -> Result<Option<CustomDictionaryRow>, CustomDictionaryError> {
        let id = id.to_owned();
        self.database.perform::<_, CustomDictionaryError>(move |connection| {
            Ok(connection
                .query_row(
                    &format!(
                        "SELECT id, roman, hanzi, created_at, updated_at\nFROM {TABLE_NAME}\nWHERE id = ?;"
                    ),
                    [id],
                    decode_row,
                )
                .optional()?)
        })
    }

    /// Returns the total number of custom-dictionary entries stored.
    pub fn count(&self) -> Result<usize, CustomDictionaryError> {
        self.database
            .perform::<_, CustomDictionaryError>(|connection| Ok(entry_count(connection)?))
    }

    /// How many entries `filter` matches — the number the pager divides
    /// into pages. The same two predicates `rows` filters on.
    pub fn count_matching(&self, filter: &str) -> Result<usize, CustomDictionaryError> {
        let trimmed = filter.trim();
        if trimmed.is_empty() {
            return self.count();
        }
        let (roman_pattern, hanji_pattern) = filter_patterns(trimmed);
        self.database.perform::<_, CustomDictionaryError>(move |connection| {
            let count: i64 = connection.query_row(
                &format!("SELECT COUNT(*)\nFROM {TABLE_NAME}\nWHERE roman LIKE ? ESCAPE '\\' OR hanzi LIKE ? ESCAPE '\\';"),
                params![roman_pattern, hanji_pattern],
                |row| row.get(0),
            )?;
            Ok(count as usize)
        })
    }

    /// Adds `row`, or replaces the one that already carries its id. The
    /// search keys are derived first, outside the transaction.
    pub fn upsert(&self, row: &CustomDictionaryRow) -> Result<(), CustomDictionaryError> {
        let row = stored_row(row);
        let search_keys = self.derived_keys(&row.roman)?;
        let limit = self.entry_limit;
        self.database
            .perform::<_, CustomDictionaryError>(move |connection| {
                immediate_transaction(connection, |connection| {
                    if !entry_exists(connection, &row.id)? && entry_count(connection)? >= limit {
                        return Err(CustomDictionaryError::CapacityReached { limit });
                    }
                    write_row(connection, &row, &search_keys)
                })
            })
    }

    /// Adds `row` unless the dictionary already holds its word: the same
    /// Hanji with the same canonical TL, whichever spelling the stored roman
    /// was typed in (Core Principle #6 — a stored `góa / 我` is `guá / 我`).
    /// The check, the cap and the write share one transaction, and a word
    /// already stored is no refusal even when the dictionary is full.
    pub fn add_unless_stored(
        &self,
        row: &CustomDictionaryRow,
    ) -> Result<(), CustomDictionaryError> {
        let row = stored_row(row);
        let search_keys = self.derived_keys(&row.roman)?;
        let limit = self.entry_limit;
        self.database
            .perform::<_, CustomDictionaryError>(move |connection| {
                immediate_transaction(connection, |connection| {
                    if word_stored(connection, &row)? {
                        return Ok(());
                    }
                    if entry_count(connection)? >= limit {
                        return Err(CustomDictionaryError::CapacityReached { limit });
                    }
                    write_row(connection, &row, &search_keys)
                })
            })
    }

    /// Removes one entry. `false` means there was nothing with that id.
    pub fn delete(&self, id: &str) -> Result<bool, CustomDictionaryError> {
        let id = id.to_owned();
        self.database
            .perform::<_, CustomDictionaryError>(move |connection| {
                immediate_transaction(connection, |connection| {
                    let existed = entry_exists(connection, &id)?;
                    connection.execute(
                        &format!("DELETE FROM {TABLE_NAME} WHERE id = ?;"),
                        params![id],
                    )?;
                    delete_search_keys(connection, &id)?;
                    Ok(existed)
                })
            })
    }

    /// Empties the dictionary.
    pub fn delete_all(&self) -> Result<(), CustomDictionaryError> {
        self.database
            .perform::<_, CustomDictionaryError>(|connection| {
                immediate_transaction::<_, CustomDictionaryError>(connection, |connection| {
                    connection.execute(&format!("DELETE FROM {TABLE_NAME};"), [])?;
                    connection.execute(&format!("DELETE FROM {SEARCH_KEY_TABLE_NAME};"), [])?;
                    Ok(())
                })?;
                // Outside the transaction, best-effort: a file that stays large
                // is not a failed clear.
                connection.execute("VACUUM;", []).ok();
                Ok(())
            })
    }

    /// Rebuilds every entry's search keys when the stored database predates
    /// the current derivation (`user_version` below `SCHEMA_VERSION`) or the
    /// engine has not taken the file over yet, then records the shape and the
    /// takeover. An older build refuses the raised stamp and leaves the file
    /// closed and intact (user-data-engine-roadmap U8). An entry whose roman
    /// will not derive keeps its keys.
    pub fn rederive_search_keys_if_needed(&self) -> Result<(), CustomDictionaryError> {
        let stored: Option<Vec<(String, String)>> = self
            .database
            .perform::<_, CustomDictionaryError>(|connection| {
                let version = user_version(connection)?;
                if version >= SCHEMA_VERSION && is_taken_over(connection)? {
                    return Ok(None);
                }
                Ok(Some(entry_romans(connection)?))
            })?;
        let Some(stored) = stored else {
            return Ok(());
        };
        // Derived and written per chunk, so a full dictionary's keys are never
        // all in memory (the iOS keyboard extension's cap) nor under one write
        // lock. The stamp goes last: a process killed partway starts over.
        for chunk in stored.chunks(IMPORT_CHUNK_SIZE) {
            let rebuilt: Vec<(String, String, Vec<CustomSearchKey>)> = chunk
                .iter()
                .filter_map(|(id, roman)| {
                    let keys = (self.derive_search_keys)(roman).filter(|keys| !keys.is_empty())?;
                    Some((id.clone(), roman.clone(), keys))
                })
                .collect();
            self.database
                .perform::<_, CustomDictionaryError>(move |connection| {
                    immediate_transaction(connection, |connection| {
                        for (id, roman, keys) in &rebuilt {
                            // An edit since the snapshot already left current
                            // keys behind.
                            if entry_has_roman(connection, id, roman)? {
                                replace_search_keys(connection, id, keys)?;
                            }
                        }
                        Ok(())
                    })
                })?;
        }
        self.database
            .perform::<_, CustomDictionaryError>(move |connection| {
                immediate_transaction(connection, |connection| {
                    let version = user_version(connection)?;
                    connection.pragma_update(None, "user_version", version.max(SCHEMA_VERSION))?;
                    mark_taken_over(connection)?;
                    Ok(())
                })
            })
    }

    /// What every launch runs once the file is open: the takeover's key
    /// re-derivation, then the repair of stored rows to their stored form.
    /// Blocks (it goes through `perform`), so never on a UI thread or a store
    /// worker. A failure is logged and the store stays usable.
    pub fn finish_takeover(&self) {
        // The re-derivation is part of the takeover: another process taking
        // over the same file is waited out as long as the open waits.
        self.database.wait_long_for_locks(true);
        if let Err(error) = self.rederive_search_keys_if_needed() {
            log::error!("custom_dictionary.rederive_failed error={error}");
        }
        if let Err(error) = self.normalize_stored_rows_if_needed() {
            log::error!("custom_dictionary.normalize_failed error={error}");
        }
        self.database.wait_long_for_locks(false);
    }

    /// Rewrites every stored row that is not in the stored form
    /// (`stored_row`) into it — the rows written before the write boundary
    /// normalised: a decomposed CSV import (NFD), a roman saved with tone
    /// digits (`tsui2-ong5-tshut`), a roman-only word saved with its roman
    /// repeated in the Hanji column (`lán,lán`). No marker: the
    /// stamp says which derivation the keys came from and `application_id` is
    /// the takeover, so the scan is the gate — a file with nothing to fix
    /// costs one read that keeps no rows. The search keys are derived again from the rewritten roman and
    /// replaced with it. Ids and timestamps are kept; two rows that become
    /// identical both stay (a repair never deletes a word). Each rewrite is
    /// conditional on the row still being the one read, so an edit made in
    /// between — or another process that already normalised — wins.
    fn normalize_stored_rows_if_needed(&self) -> Result<(), CustomDictionaryError> {
        type Columns = (String, String);
        let stale: Vec<(String, Columns, Columns)> = self
            .database
            .perform::<_, CustomDictionaryError>(|connection| {
                let mut statement =
                    connection.prepare(&format!("SELECT id, roman, hanzi FROM {TABLE_NAME};"))?;
                let rows = statement.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                })?;
                let mut stale = Vec::new();
                for row in rows {
                    let (id, roman, hanji) = row?;
                    let normalized = stored_columns(&roman, &hanji);
                    if normalized != (roman.clone(), hanji.clone()) {
                        stale.push((id, (roman, hanji), normalized));
                    }
                }
                Ok(stale)
            })?;
        if stale.is_empty() {
            return Ok(());
        }
        let mut rewrites = Vec::with_capacity(stale.len());
        for (id, read, normalized) in stale {
            let search_keys = self.derived_keys(&normalized.0)?;
            rewrites.push((id, read, normalized, search_keys));
        }
        // One transaction per chunk, as an import: the write lock is never
        // held for the whole repair (a rollback-journal file blocks the
        // keystroke reader while it commits), and a process killed partway
        // keeps the chunks it finished — each UPDATE is idempotent.
        let mut rewritten = 0;
        for chunk in rewrites.chunks(IMPORT_CHUNK_SIZE) {
            let chunk = chunk.to_vec();
            rewritten += self
                .database
                .perform::<_, CustomDictionaryError>(move |connection| {
                    immediate_transaction(connection, |connection| {
                        let mut rewritten = 0;
                        for (id, (roman, hanji), (new_roman, new_hanji), search_keys) in &chunk {
                            let updated = connection.execute(
                                &format!(
                                    "UPDATE {TABLE_NAME} SET roman = ?, hanzi = ? WHERE id = ? AND roman = ? AND hanzi = ?;"
                                ),
                                params![new_roman, new_hanji, id, roman, hanji],
                            )?;
                            if updated > 0 {
                                replace_search_keys(connection, id, search_keys)?;
                            }
                            rewritten += updated;
                        }
                        Ok(rewritten)
                    })
                })?;
        }
        log::info!("custom_dictionary.normalized_rows count={rewritten}");
        Ok(())
    }

    /// Imports parsed rows, skipping the ones already stored and stopping at
    /// the cap. Reaching the cap partway is not an error; a file whose own
    /// row count is over the cap is refused before anything is written. Both
    /// the cap and the duplicate check happen INSIDE each chunk's transaction.
    pub fn batch_import(
        &self,
        rows: &[CustomDictionaryRow],
    ) -> Result<CustomDictionaryImportResult, CustomDictionaryError> {
        let limit = self.entry_limit;
        if rows.len() > limit {
            return Err(CustomDictionaryError::CapacityReached { limit });
        }
        self.import_until_full(rows)
    }

    /// Imports rows until the dictionary is full, however many the source
    /// holds — a `.taigi` restore, which (as Android's did) fills the space
    /// left rather than refusing a large backup. Stored and repeated rows
    /// are skipped as in [`Self::batch_import`].
    pub fn import_until_full(
        &self,
        rows: &[CustomDictionaryRow],
    ) -> Result<CustomDictionaryImportResult, CustomDictionaryError> {
        let limit = self.entry_limit;
        if rows.is_empty() {
            return Ok(CustomDictionaryImportResult {
                imported: 0,
                skipped: 0,
            });
        }
        let mut seen_in_file = HashSet::new();
        let candidates: Vec<CustomDictionaryRow> = rows
            .iter()
            .map(stored_row)
            .filter(|row| seen_in_file.insert(row.identity()))
            .collect();
        let mut derived_by_roman: HashMap<&str, Vec<CustomSearchKey>> = HashMap::new();
        for row in &candidates {
            if !derived_by_roman.contains_key(row.roman.as_str()) {
                derived_by_roman.insert(&row.roman, self.derived_keys(&row.roman)?);
            }
        }
        let mut imported = 0;
        for chunk in candidates.chunks(IMPORT_CHUNK_SIZE) {
            // Paired here, owned: the worker runs this after the loop's
            // borrow of the file has to be over.
            let chunk: Vec<(CustomDictionaryRow, Vec<CustomSearchKey>)> = chunk
                .iter()
                .map(|row| (row.clone(), derived_by_roman[row.roman.as_str()].clone()))
                .collect();
            imported += self
                .database
                .perform::<_, CustomDictionaryError>(move |connection| {
                    immediate_transaction(connection, |connection| {
                        let mut stored_count = entry_count(connection)?;
                        let mut written = 0;
                        for (row, search_keys) in &chunk {
                            if stored_count >= limit {
                                break;
                            }
                            if row_exists(connection, &row.identity())? {
                                continue;
                            }
                            write_row(connection, row, search_keys)?;
                            stored_count += 1;
                            written += 1;
                        }
                        Ok(written)
                    })
                })?;
        }
        Ok(CustomDictionaryImportResult {
            imported,
            skipped: rows.len() - imported,
        })
    }

    fn derived_keys(&self, roman: &str) -> Result<Vec<CustomSearchKey>, CustomDictionaryError> {
        (self.derive_search_keys)(roman)
            .filter(|keys| !keys.is_empty())
            .ok_or_else(|| CustomDictionaryError::SearchKeyDerivationFailed {
                roman: roman.to_owned(),
            })
    }
}

/// The one stored form of a roman, whatever the source composed: Unicode NFC
/// (`li` + U+0301 from an import and `lí` from a keyboard are one form) with
/// each syllable's tone digit written as its mark (`tsui2-ong5-tshut` →
/// `tsuí-ông-tshut`) — the candidate window shows the stored roman, so a
/// digit kept here is a digit on screen. The letters stay as typed.
fn stored_roman(roman: &str) -> String {
    phonetics::api::tone_digits_to_marks(roman)
}

/// The one stored form of a Hanji column, given the row's stored roman: empty
/// when it is roman-only and, normalised like the roman, equal to it — the
/// shipped dictionary's hanzi-less shape (`dictionary/common/cleanup.py`
/// `blank_roman_only_hanzi`); otherwise as typed (examples on
/// [`CustomDictionaryRow`]). The roman-only guard keeps a TPS repeat
/// (`ㄌㄢˊ`). Never NFC-normalised when kept: NFC would fold a CJK
/// compatibility ideograph onto its unified twin.
fn stored_hanji<'a>(hanji: &'a str, stored_roman_form: &str) -> &'a str {
    let repeats_roman =
        phonetics::api::is_roman_only_spelling(hanji) && stored_roman(hanji) == stored_roman_form;
    if repeats_roman {
        ""
    } else {
        hanji
    }
}

/// A row's `(roman, hanji)` columns in the stored form — the roman by
/// [`stored_roman`], then the Hanji by [`stored_hanji`] against that roman.
fn stored_columns(roman: &str, hanji: &str) -> (String, String) {
    let roman = stored_roman(roman);
    let hanji = stored_hanji(hanji, &roman).to_owned();
    (roman, hanji)
}

/// `row` in the stored form ([`stored_columns`]). The one write boundary: an
/// add, an edit, an import and a restore all store through it.
fn stored_row(row: &CustomDictionaryRow) -> CustomDictionaryRow {
    let (roman, hanji) = stored_columns(&row.roman, &row.hanji);
    CustomDictionaryRow {
        roman,
        hanji,
        ..row.clone()
    }
}

/// The settings-list filter as two `LIKE` patterns: the stored form for the
/// roman column (`tsui2` finds the stored `tsuí`), as typed for the Hanji one.
fn filter_patterns(filter: &str) -> (String, String) {
    let pattern = |text: &str| format!("%{}%", escaped_for_like(text));
    (pattern(&stored_roman(filter)), pattern(filter))
}

/// `%` / `_` / `\` in user text, made literal for a `LIKE … ESCAPE '\'`.
pub(crate) fn escaped_for_like(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn row_exists(
    connection: &Connection,
    identity: &CustomDictionaryIdentity,
) -> rusqlite::Result<bool> {
    // Cached, as every per-row statement of an import is: a restore runs
    // them once per row, up to the dictionary's cap.
    connection
        .prepare_cached(&format!(
            "SELECT 1 FROM {TABLE_NAME} WHERE roman = ? AND hanzi = ? LIMIT 1;"
        ))?
        .query_row(params![identity.roman, identity.hanji], |_| Ok(()))
        .optional()
        .map(|found| found.is_some())
}

/// Whether an entry with `row`'s Hanji reads as `row`'s roman once both
/// romans are folded to canonical TL. Only that Hanji's entries are read.
fn word_stored(connection: &Connection, row: &CustomDictionaryRow) -> rusqlite::Result<bool> {
    let canonical = |roman: &str| phonetics::api::canonical_tl_form(roman, InputMode::Tl);
    let wanted = canonical(&row.roman);
    let mut statement =
        connection.prepare(&format!("SELECT roman FROM {TABLE_NAME} WHERE hanzi = ?;"))?;
    let romans = statement.query_map(params![row.hanji], |stored| stored.get::<_, String>(0))?;
    for roman in romans {
        if canonical(&roman?) == wanted {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The entry and its search keys, written together. Must be called inside
/// a transaction.
fn write_row(
    connection: &Connection,
    row: &CustomDictionaryRow,
    search_keys: &[CustomSearchKey],
) -> Result<(), CustomDictionaryError> {
    // The times go through the restore's normalisation: a `.taigi` file's
    // text lands in the one sortable form; a time this process minted is
    // already in it.
    connection
        .prepare_cached(&format!(
            "INSERT INTO {TABLE_NAME} (id, roman, hanzi, created_at, updated_at)\nVALUES (?, ?, ?, {RESTORED_TIMESTAMP_SQL}, {RESTORED_TIMESTAMP_SQL})\nON CONFLICT(id) DO UPDATE SET\n    roman = excluded.roman,\n    hanzi = excluded.hanzi,\n    updated_at = excluded.updated_at;"
        ))?
        .execute(params![row.id, row.roman, row.hanji, row.created_at, row.updated_at])?;
    // Replace rather than add: an edited roman must not stay findable under
    // the keys of the roman it replaced.
    replace_search_keys(connection, &row.id, search_keys)
}

fn replace_search_keys(
    connection: &Connection,
    entry_id: &str,
    search_keys: &[CustomSearchKey],
) -> Result<(), CustomDictionaryError> {
    delete_search_keys(connection, entry_id)?;
    let mut insert = connection.prepare_cached(&format!(
        "INSERT INTO {SEARCH_KEY_TABLE_NAME} (entry_id, family, form, key)\nVALUES (?, ?, ?, ?);"
    ))?;
    for search_key in search_keys {
        insert.execute(params![
            entry_id,
            search_key.family,
            search_key.form,
            search_key.key
        ])?;
    }
    Ok(())
}

fn delete_search_keys(connection: &Connection, entry_id: &str) -> rusqlite::Result<()> {
    connection
        .prepare_cached(&format!(
            "DELETE FROM {SEARCH_KEY_TABLE_NAME} WHERE entry_id = ?;"
        ))?
        .execute(params![entry_id])?;
    Ok(())
}

fn entry_romans(connection: &Connection) -> rusqlite::Result<Vec<(String, String)>> {
    let mut statement = connection.prepare(&format!("SELECT id, roman FROM {TABLE_NAME};"))?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

fn entry_count(connection: &Connection) -> rusqlite::Result<usize> {
    let count: i64 =
        connection.query_row(&format!("SELECT COUNT(*) FROM {TABLE_NAME};"), [], |row| {
            row.get(0)
        })?;
    Ok(count as usize)
}

fn entry_exists(connection: &Connection, id: &str) -> rusqlite::Result<bool> {
    connection
        .query_row(
            &format!("SELECT 1 FROM {TABLE_NAME} WHERE id = ? LIMIT 1;"),
            params![id],
            |_| Ok(()),
        )
        .optional()
        .map(|found| found.is_some())
}

/// Whether entry `id` is still there with the `roman` a caller read earlier.
fn entry_has_roman(connection: &Connection, id: &str, roman: &str) -> rusqlite::Result<bool> {
    connection
        .query_row(
            &format!("SELECT 1 FROM {TABLE_NAME} WHERE id = ? AND roman = ? LIMIT 1;"),
            params![id, roman],
            |_| Ok(()),
        )
        .optional()
        .map(|found| found.is_some())
}

fn decode_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CustomDictionaryRow> {
    Ok(CustomDictionaryRow {
        id: row.get(0)?,
        roman: row.get(1)?,
        hanji: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

/// The current shape, created directly. Deliberately does NOT stamp
/// `user_version`: creating tables says nothing about whether the ROWS were
/// derived by the current logic — `rederive_search_keys_if_needed` records
/// the shape once it has made the data match it.
fn apply_schema(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS {TABLE_NAME} (\n    id TEXT PRIMARY KEY,\n    roman TEXT NOT NULL,\n    hanzi TEXT NOT NULL,\n    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,\n    updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP\n);\nCREATE INDEX IF NOT EXISTS idx_custom_roman ON {TABLE_NAME}(roman);\nCREATE INDEX IF NOT EXISTS idx_custom_hanzi ON {TABLE_NAME}(hanzi);\nCREATE TABLE IF NOT EXISTS {SEARCH_KEY_TABLE_NAME} (\n    entry_id TEXT NOT NULL,\n    family   TEXT NOT NULL,\n    form     TEXT NOT NULL,\n    key      TEXT NOT NULL\n);\nCREATE INDEX IF NOT EXISTS idx_csk_lookup ON {SEARCH_KEY_TABLE_NAME}(family, form, key);\nCREATE INDEX IF NOT EXISTS idx_csk_entry ON {SEARCH_KEY_TABLE_NAME}(entry_id);"
    ))?;
    drop_learned_rows_if_present(connection)
}

/// The §50 leftovers of the unreleased 2026-09-20 shape (learned phrases
/// parked in this table under `origin` / `learn_count` + a partial unique
/// index; they live in `learned_phrases.db` since 2026-09-21): the index
/// goes, the rows the column marked as learned go with their side keys,
/// then the two columns themselves (the bundled SQLite has `DROP COLUMN` on
/// every platform, so an Android v10 file that reached v9 loses the inert
/// pair its own 3.22 could not drop) — after which the gate is false and
/// this is two read-only pragmas on every later open. A database that never
/// had the shape (every released one) runs nothing else. The branch is one
/// immediate transaction, as the IME and the settings app open the same
/// file; every statement in it is idempotent, so two processes both taking
/// it is harmless.
fn drop_learned_rows_if_present(connection: &Connection) -> rusqlite::Result<()> {
    if !has_column(connection, TABLE_NAME, "origin")?
        && !has_column(connection, TABLE_NAME, "learn_count")?
    {
        return Ok(());
    }
    immediate_transaction::<_, rusqlite::Error>(connection, |connection| {
        // Each column checked on its own: a file can carry one without the
        // other (a hand-edited or half-written v9), and `DROP COLUMN` on an
        // absent column fails the whole open.
        connection.execute_batch("DROP INDEX IF EXISTS idx_custom_learned_pair;")?;
        if has_column(connection, TABLE_NAME, "origin")? {
            connection.execute_batch(&format!(
                "DELETE FROM {SEARCH_KEY_TABLE_NAME} WHERE entry_id IN (SELECT id FROM {TABLE_NAME} WHERE origin = 1);\nDELETE FROM {TABLE_NAME} WHERE origin = 1;\nALTER TABLE {TABLE_NAME} DROP COLUMN origin;"
            ))?;
        }
        if has_column(connection, TABLE_NAME, "learn_count")? {
            connection.execute_batch(&format!(
                "ALTER TABLE {TABLE_NAME} DROP COLUMN learn_count;"
            ))?;
        }
        Ok(())
    })
}
