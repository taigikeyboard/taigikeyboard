//! Single write gate for all composing learning (`Applied.learning`).
//!
//! Every composing commit path (`CommitContinuous`, `CommitAsShown`,
//! `ConfirmCompositionThenInsert`, `CommitPrediction`) flows through
//! [`record_composing_learning`] so phrase-learning deduplication and frequency
//! accounting behave identically regardless of how the composition finished.

use composing::{ComposingLearning, LearnedComposition};
use lexicon::{dictionary_reader::Filter, find_dictionary_reading, EngineHandle as LexiconHandle};
use protos::engine::AppConfig;
use userdata::UserDataStores;

#[derive(Debug, PartialEq, Eq)]
enum LearningOutcome {
    /// An identical `(hanji, reading)` already exists in an enabled dictionary
    /// or custom dictionary: count frequency toward that existing entry's
    /// canonical TL instead of creating a duplicate learned phrase.
    ExistingEntry { hanji: String, canonical_tl: String },
    /// No enabled dictionary or custom dictionary carries this `(hanji,
    /// reading)`: store it in `learned_phrases.db`, and count frequency once
    /// when `counts_as_picked` is set (Hàn-Lô lām mixed phrase, §50).
    NewPhrase {
        hanji: String,
        canonical_tl: String,
        counts_as_picked: bool,
    },
}

/// Resolves whether `composition` matches an existing entry in the custom
/// dictionary (when enabled) or an enabled bundled dictionary under `config`,
/// or should be learned as a new phrase.
fn resolve_composition(
    stores: &UserDataStores,
    config: &AppConfig,
    composition: LearnedComposition,
) -> LearningOutcome {
    let hanji = composition.entry.hanji;
    let canonical_tl = composition.entry.canonical_tl;
    let exact_separators = composition.has_explicit_separator;
    let input_mode = phonetics::api::parse_input_mode(&config.input_mode);

    let custom = (!config.custom_dictionary_disabled)
        .then(|| {
            stores.custom_dictionary.find_canonical_reading(
                &hanji,
                &canonical_tl,
                exact_separators,
                input_mode,
            )
        })
        .flatten();
    if custom.as_deref() == Some(canonical_tl.as_str()) {
        return LearningOutcome::ExistingEntry {
            hanji,
            canonical_tl,
        };
    }

    let filter = Filter::from_enabled_bitmask(lexicon::api::source_filter_bitmask(config));
    let dict = LexiconHandle::with_state(|state| {
        Ok(
            match (state.prefix_index.as_ref(), state.dictionary.as_ref()) {
                (Some(prefix), Some(dict)) => find_dictionary_reading(
                    &hanji,
                    &canonical_tl,
                    exact_separators,
                    &filter,
                    prefix,
                    dict,
                ),
                _ => None,
            },
        )
    })
    .ok()
    .flatten();
    if dict.as_deref() == Some(canonical_tl.as_str()) {
        return LearningOutcome::ExistingEntry {
            hanji,
            canonical_tl,
        };
    }

    if let Some(matched_tl) = custom.or(dict) {
        return LearningOutcome::ExistingEntry {
            hanji,
            canonical_tl: matched_tl,
        };
    }

    LearningOutcome::NewPhrase {
        hanji,
        canonical_tl,
        counts_as_picked: composition.counts_as_picked,
    }
}

/// Persists every learning side-effect of one composing transition into
/// `stores`.
pub(crate) fn record_composing_learning(
    stores: &UserDataStores,
    config: &AppConfig,
    learning: ComposingLearning,
) {
    if config.learning_paused {
        return;
    }
    if let Some(composition) = learning.composition {
        match resolve_composition(stores, config, composition) {
            LearningOutcome::ExistingEntry {
                hanji,
                canonical_tl,
            } => {
                stores.frequency.record(&hanji, &canonical_tl);
            }
            LearningOutcome::NewPhrase {
                hanji,
                canonical_tl,
                counts_as_picked,
            } => {
                stores.learned_phrases.learn_phrase(&hanji, &canonical_tl);
                if counts_as_picked {
                    stores.frequency.record(&hanji, &canonical_tl);
                }
            }
        }
    }
    if let Some(usage) = learning.usage {
        stores.record_usage(
            &usage.display_text,
            &usage.canonical_tl,
            usage.hanji.as_deref(),
            usage.abbreviation,
        );
    }
}
