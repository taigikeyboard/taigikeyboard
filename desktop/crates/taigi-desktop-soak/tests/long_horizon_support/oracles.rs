//! Metamorphic equivalence oracles, long-horizon learning drift probes,
//! learning monotonicity checks, and corpus reachability / behavioral surprise
//! detectors.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use taigi_desktop_core::engine::dictionary_search::lookup;
use taigi_desktop_core::keys::ToneInputScheme;
use taigi_desktop_core::settings::{
    keys, CandidateDisplayMode, DictionarySourceToggles, InputMode, SettingsDocument,
};

use super::corpus::{CorpusSentence, EncodedWord, SentenceSegment};
use super::host::{CaretStep, HostSimulator, NavDir, SimStep, SpecialKey};
use super::{reset_transient_engine_state, sync_user_data_workers};

#[derive(Clone, Debug, Serialize)]
pub struct OracleFailure {
    pub oracle: &'static str,
    pub sentence_index: usize,
    pub sentence_tailo: String,
    pub detail: String,
    pub case: MetamorphicCase,
}

#[derive(Clone, Debug, Serialize)]
pub struct SurpriseFinding {
    pub kind: &'static str,
    pub key: String,
    pub sentence_index: usize,
    pub sentence_hanji: String,
    pub sentence_tailo: String,
    pub detail: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReachabilityStats {
    pub words_checked: u64,
    pub digit_tl_rank1: u64,
    pub digit_tl_top9: u64,
    pub digit_tl_any: u64,
    pub digit_tl_missing: u64,
    pub toneless_rank1: u64,
    pub toneless_top9: u64,
    pub toneless_any: u64,
    pub toneless_missing: u64,
    pub metamorphic_checks: u64,
    pub monotonicity_checks: u64,
}

const GOLDEN_PROBES: &[(&str, &str)] = &[
    ("tai5-uan5", "台灣/臺灣"),
    ("tai5-gi2", "台語/臺語"),
    ("tsiah8-pa2-bue7", "食飽未"),
    ("kin-a2-jit8", "今仔日"),
    ("to-sia7", "多謝"),
    ("bo5-bun7-te5", "無問題"),
    ("a-bu2", "阿母"),
    ("ho2-se3", "好勢"),
    ("an2-ne", "按呢"),
    ("sann2-mih8", "啥物"),
    ("ka-ki7", "家己"),
    ("sing-li2", "生理"),
    ("huann-hi2", "歡喜"),
    ("penn7-inn7", "病院"),
    ("hak8-hau7", "學校"),
    ("ping5-iu2", "朋友"),
    ("thinn-khi3", "天氣"),
    ("hue2-tshia", "火車"),
    ("ka-phi", "咖啡"),
    ("am3-tng3", "暗頓"),
];

#[derive(Clone, Debug)]
pub struct ProbeSnapshot {
    pub rank1_per_probe: Vec<(String, Option<String>)>,
}

pub fn standard_tl_settings() -> SettingsDocument {
    let mut doc = SettingsDocument::default();
    doc.set_choice(&keys::INPUT_MODE, InputMode::Tl);
    doc.set_choice(&keys::TONE_INPUT_SCHEME, ToneInputScheme::Standard);
    doc.set_choice(
        &keys::CANDIDATE_DISPLAY_MODE,
        CandidateDisplayMode::SideBySide,
    );
    doc.set_bool(&keys::IS_HANJI_FIRST, true);
    doc.set_bool(&keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED, false);
    doc.set_bool(&keys::IS_C_AFFRICATE_ENABLED, false);
    doc.set_bool(&keys::IS_F_HYPHEN_ENABLED, false);
    doc
}

fn roman_first_tl_settings() -> SettingsDocument {
    let mut doc = standard_tl_settings();
    doc.set_bool(&keys::IS_HANJI_FIRST, false);
    doc
}

pub fn capture_probe_snapshot(user_data_dir: &Path, dictionaries_dir: &Path) -> ProbeSnapshot {
    let _ = sync_user_data_workers();
    reset_transient_engine_state();
    let settings = standard_tl_settings();
    let mut sim = HostSimulator::new(user_data_dir, dictionaries_dir, &settings, true);
    let mut out = Vec::with_capacity(GOLDEN_PROBES.len());
    for &(reading, _) in GOLDEN_PROBES {
        for ch in reading.chars() {
            let _ = sim.step(&SimStep::KeyChar { ch, shift: false });
        }
        let top1 = sim
            .buffer
            .lookup
            .as_ref()
            .and_then(|t| t.cells.first().map(|c| c.text.clone()));
        let _ = sim.step(&SimStep::Special(SpecialKey::Escape));
        out.push((reading.to_owned(), top1));
    }
    drop(sim);
    reset_transient_engine_state();
    ProbeSnapshot {
        rank1_per_probe: out,
    }
}

pub fn diff_probe_snapshots(
    baseline: &ProbeSnapshot,
    after: &ProbeSnapshot,
    episode_id: usize,
    seen_keys: &mut BTreeSet<String>,
    surprises: &mut Vec<SurpriseFinding>,
) {
    for ((reading, base_top), (_, new_top)) in baseline
        .rank1_per_probe
        .iter()
        .zip(after.rank1_per_probe.iter())
    {
        if base_top != new_top {
            let dedup_key = format!("drift:{reading}:{base_top:?}->{new_top:?}");
            if seen_keys.insert(dedup_key.clone()) {
                surprises.push(SurpriseFinding {
                    kind: "LEARNING_RANK1_DRIFT",
                    key: dedup_key,
                    sentence_index: episode_id,
                    sentence_hanji: String::new(),
                    sentence_tailo: reading.clone(),
                    detail: format!(
                        "probe {reading:?} rank-1 shifted from {base_top:?} to {new_top:?} after long-horizon episode #{episode_id}"
                    ),
                });
            }
        }
    }
}

/// Runs four exact metamorphic equivalence checks on a clause extracted from `sentence`.
pub fn run_metamorphic_suite(
    user_data_dir: &Path,
    dictionaries_dir: &Path,
    sentence: &CorpusSentence,
    stats: &mut ReachabilityStats,
) -> Result<(), Box<OracleFailure>> {
    let words: Vec<&EncodedWord> = sentence
        .segments
        .iter()
        .filter_map(|s| match s {
            SentenceSegment::Word(w) => Some(w),
            SentenceSegment::Punct(_) => None,
        })
        .take(3)
        .collect();
    if words.is_empty() {
        return Ok(());
    }

    let raw_clause: String = words
        .iter()
        .map(|w| w.digit_tl.as_str())
        .collect::<Vec<_>>()
        .join("-");
    if raw_clause.len() < 4 {
        return Ok(());
    }

    let _ = sync_user_data_workers();
    let settings = standard_tl_settings();

    let clean_steps: Vec<SimStep> = raw_clause
        .chars()
        .map(|ch| SimStep::KeyChar { ch, shift: false })
        .collect();
    for oracle in MetamorphicOracle::ALL {
        let case = MetamorphicCase {
            oracle,
            input: clean_steps.clone(),
        };
        stats.metamorphic_checks += 1;
        check_metamorphic_case(user_data_dir, dictionaries_dir, &settings, &case).map_err(
            |mut failure| {
                failure.sentence_index = sentence.index;
                failure.sentence_tailo = sentence.tailo.clone();
                failure
            },
        )?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MetamorphicOracle {
    CaretRoundtrip,
    TypoBackspace,
    MidInsertDelete,
    EscapeCleanSlate,
}

impl MetamorphicOracle {
    pub const ALL: [Self; 4] = [
        Self::CaretRoundtrip,
        Self::TypoBackspace,
        Self::MidInsertDelete,
        Self::EscapeCleanSlate,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::CaretRoundtrip => "METAMORPHIC_CARET_ROUNDTRIP",
            Self::TypoBackspace => "METAMORPHIC_TYPO_BACKSPACE_CONFLUENCE",
            Self::MidInsertDelete => "METAMORPHIC_MID_INSERT_DELETE_CONFLUENCE",
            Self::EscapeCleanSlate => "METAMORPHIC_ESCAPE_CLEAN_SLATE",
        }
    }
}

/// The shared input and the reversible edit being tested. Shrinking the input
/// regenerates BOTH sequences, so deleting text cannot itself prove a failure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetamorphicCase {
    pub oracle: MetamorphicOracle,
    pub input: Vec<SimStep>,
}

impl MetamorphicCase {
    pub fn is_valid(&self) -> bool {
        self.input.len() >= 4
            && self
                .input
                .iter()
                .all(|s| matches!(s, SimStep::KeyChar { .. }))
    }

    pub fn dirty_steps(&self) -> Vec<SimStep> {
        assert!(
            self.is_valid(),
            "metamorphic input needs at least four characters"
        );
        let split = (self.input.len() / 2).max(2);
        let typo = SimStep::KeyChar {
            ch: 'b',
            shift: false,
        };
        let edits = match self.oracle {
            MetamorphicOracle::CaretRoundtrip => vec![
                SimStep::MoveCaret(CaretStep::Left),
                SimStep::MoveCaret(CaretStep::Left),
                SimStep::MoveCaret(CaretStep::Right),
                SimStep::MoveCaret(CaretStep::Right),
                SimStep::MoveCaret(CaretStep::Home),
                SimStep::MoveCaret(CaretStep::End),
            ],
            MetamorphicOracle::TypoBackspace => vec![typo, SimStep::Special(SpecialKey::Backspace)],
            MetamorphicOracle::MidInsertDelete => vec![
                SimStep::MoveCaret(CaretStep::Left),
                typo,
                SimStep::Special(SpecialKey::Backspace),
                SimStep::MoveCaret(CaretStep::End),
            ],
            MetamorphicOracle::EscapeCleanSlate => {
                let mut steps: Vec<_> = "tsiah8"
                    .chars()
                    .map(|ch| SimStep::KeyChar { ch, shift: false })
                    .collect();
                steps.extend([
                    SimStep::Navigate(NavDir::Down),
                    SimStep::Special(SpecialKey::Escape),
                ]);
                steps.extend_from_slice(&self.input);
                return steps;
            }
        };
        let mut steps = self.input[..split].to_vec();
        steps.extend(edits);
        steps.extend_from_slice(&self.input[split..]);
        steps
    }
}

pub fn check_metamorphic_case(
    user_data_dir: &Path,
    dictionaries_dir: &Path,
    settings: &SettingsDocument,
    case: &MetamorphicCase,
) -> Result<(), Box<OracleFailure>> {
    let failure = |oracle, detail| {
        Box::new(OracleFailure {
            oracle,
            detail,
            sentence_index: 0,
            sentence_tailo: String::new(),
            case: case.clone(),
        })
    };
    let observe = |steps: &[SimStep]| {
        let mut sim = HostSimulator::new(user_data_dir, dictionaries_dir, settings, true);
        for step in steps {
            sim.step(step).map_err(|v| failure(v.code, v.message))?;
        }
        // Keep annotations, exactly as in the original oracle. The shrinker and
        // replay use this same comparison rather than a weaker text-only one.
        let cells: Vec<_> = sim
            .buffer
            .lookup
            .as_ref()
            .map(|t| t.cells.clone())
            .unwrap_or_default();
        Ok::<_, Box<OracleFailure>>((sim.buffer.preedit.clone(), cells))
    };
    let clean = observe(&case.input)?;
    let dirty = observe(&case.dirty_steps())?;
    if clean != dirty {
        return Err(failure(
            case.oracle.name(),
            format!("clean={clean:?} vs dirty={dirty:?}"),
        ));
    }
    Ok(())
}

/// Checks explicit pick promotion monotonicity: picking a candidate at slot `1`
/// four times in a row should never worsen its rank (and normally promotes it).
pub fn check_learning_monotonicity(
    user_data_dir: &Path,
    dictionaries_dir: &Path,
    reading: &str,
    sentence_idx: usize,
    stats: &mut ReachabilityStats,
    seen_keys: &mut BTreeSet<String>,
    surprises: &mut Vec<SurpriseFinding>,
) {
    let settings = standard_tl_settings();
    let mut sim = HostSimulator::new(user_data_dir, dictionaries_dir, &settings, true);

    for ch in reading.chars() {
        if sim.step(&SimStep::KeyChar { ch, shift: false }).is_err() {
            return;
        }
    }
    let Some(initial_cells) = sim.buffer.lookup.as_ref().map(|t| t.cells.clone()) else {
        return;
    };
    if initial_cells.len() < 2 {
        let _ = sim.step(&SimStep::Special(SpecialKey::Escape));
        return;
    }
    let target_text = initial_cells[1].text.clone();
    let target_ann = initial_cells[1].annotation.clone();
    let _ = sim.step(&SimStep::Special(SpecialKey::Escape));

    // Pick that exact `(text, annotation)` 4 times.
    for _ in 0..4 {
        for ch in reading.chars() {
            let _ = sim.step(&SimStep::KeyChar { ch, shift: false });
        }
        let pos = sim.buffer.lookup.as_ref().and_then(|t| {
            t.cells
                .iter()
                .position(|c| c.text == target_text && c.annotation == target_ann)
        });
        let Some(idx) = pos else {
            let _ = sim.step(&SimStep::Special(SpecialKey::Escape));
            return;
        };
        if idx < 9 {
            let _ = sim.step(&SimStep::PickSlot {
                slot: idx,
                alternate_script: false,
            });
        } else {
            let _ = sim.step(&SimStep::Special(SpecialKey::Escape));
            return;
        }
        if sim.buffer.preedit.is_some() {
            // Partial prefix pick rather than full word; cancel and skip.
            let _ = sim.step(&SimStep::Special(SpecialKey::Escape));
            return;
        }
    }

    let _ = sync_user_data_workers();
    reset_transient_engine_state();
    stats.monotonicity_checks += 1;

    for ch in reading.chars() {
        let _ = sim.step(&SimStep::KeyChar { ch, shift: false });
    }
    let after_pos = sim.buffer.lookup.as_ref().and_then(|t| {
        t.cells
            .iter()
            .position(|c| c.text == target_text && c.annotation == target_ann)
    });
    let _ = sim.step(&SimStep::Special(SpecialKey::Escape));

    match after_pos {
        Some(new_idx) if new_idx <= 1 => {
            if new_idx == 1 {
                let key = format!("mono-unpromoted:{reading}:{target_text}");
                if seen_keys.insert(key.clone()) {
                    surprises.push(SurpriseFinding {
                        kind: "LEARNING_PICK4X_STILL_RANK2",
                        key,
                        sentence_index: sentence_idx,
                        sentence_hanji: target_text,
                        sentence_tailo: reading.to_owned(),
                        detail: format!(
                            "picking slot-1 candidate 4x for {reading:?} left it at index 1 instead of promoting to rank 0"
                        ),
                    });
                }
            }
        }
        other => {
            let key = format!("mono-demoted:{reading}:{target_text}:{other:?}");
            if seen_keys.insert(key.clone()) {
                surprises.push(SurpriseFinding {
                    kind: "LEARNING_NON_MONOTONIC",
                    key,
                    sentence_index: sentence_idx,
                    sentence_hanji: target_text,
                    sentence_tailo: reading.to_owned(),
                    detail: format!(
                        "picking slot-1 candidate 4x for {reading:?} moved it from index 1 to {other:?}"
                    ),
                });
            }
        }
    }
}

/// Evaluates corpus word reachability under both `digit_tl` and `toneless_tl`
/// and checks committed text cleanliness for soft behavioral surprises.
pub fn evaluate_corpus_reachability(
    user_data_dir: &Path,
    dictionaries_dir: &Path,
    sentence: &CorpusSentence,
    stats: &mut ReachabilityStats,
    seen_keys: &mut BTreeSet<String>,
    surprises: &mut Vec<SurpriseFinding>,
) {
    let settings = standard_tl_settings();
    let mut sim = HostSimulator::new(user_data_dir, dictionaries_dir, &settings, true);

    // Extract pure CJK runs from `sentence.hanji` and match by syllable count against words.
    let hanji_clauses = extract_cjk_runs(&sentence.hanji);
    let words: Vec<&EncodedWord> = sentence
        .segments
        .iter()
        .filter_map(|s| match s {
            SentenceSegment::Word(w) => Some(w),
            SentenceSegment::Punct(_) => None,
        })
        .collect();

    // Check individual words whose Hanji substring is present in `sentence.hanji` AND in lexicon.
    for word in words.iter().take(6) {
        if word.syllables.is_empty() || word.syllables.len() > 4 {
            continue;
        }
        let syl_len = word.syllables.len();
        // Find any substring of `syl_len` characters inside `hanji_clauses` that the dictionary search's Hanji lookup knows!
        let Some(target_hanji) = find_matching_lexicon_hanji(&hanji_clauses, syl_len, word) else {
            continue;
        };

        stats.words_checked += 1;

        // 1. Query with `digit_tl`.
        let (digit_pos, top_preview) = query_reachability_position(
            &mut sim,
            user_data_dir,
            dictionaries_dir,
            &word.digit_tl,
            &target_hanji,
            &word.display_tl,
        );

        match digit_pos {
            Some(0) => {
                stats.digit_tl_rank1 += 1;
                stats.digit_tl_top9 += 1;
                stats.digit_tl_any += 1;
            }
            Some(idx) if idx < 9 => {
                stats.digit_tl_top9 += 1;
                stats.digit_tl_any += 1;
            }
            Some(idx) => {
                stats.digit_tl_any += 1;
                if idx >= 27 {
                    let key = format!("crowded:{}:{target_hanji}", word.digit_tl);
                    if seen_keys.insert(key.clone()) {
                        surprises.push(SurpriseFinding {
                            kind: "LEXICON_WORD_BURIED_PAST_PAGE3",
                            key,
                            sentence_index: sentence.index,
                            sentence_hanji: sentence.hanji.clone(),
                            sentence_tailo: sentence.tailo.clone(),
                            detail: format!(
                                "in-lexicon word {target_hanji:?} ({:?} -> {:?}) ranked at index {idx} (top5={top_preview:?})",
                                word.display_tl, word.digit_tl
                            ),
                        });
                    }
                }
            }
            None => {
                stats.digit_tl_missing += 1;
                let key = format!("missing-digit:{}:{target_hanji}", word.digit_tl);
                if seen_keys.insert(key.clone()) {
                    surprises.push(SurpriseFinding {
                        kind: "LEXICON_WORD_UNREACHABLE_BY_DIGIT_TL",
                        key,
                        sentence_index: sentence.index,
                        sentence_hanji: sentence.hanji.clone(),
                        sentence_tailo: sentence.tailo.clone(),
                        detail: format!(
                            "in-lexicon word {target_hanji:?} ({:?} -> {:?}) missing from candidates (top5={top_preview:?}, url={})",
                            word.display_tl, word.digit_tl, sentence.dic_url
                        ),
                    });
                }
            }
        }

        // 2. Query with continuous toneless TL (no hyphens, no digits).
        let toneless: String = word
            .syllables
            .iter()
            .map(|s| s.toneless_tl.as_str())
            .collect();
        let (toneless_pos, _) = query_reachability_position(
            &mut sim,
            user_data_dir,
            dictionaries_dir,
            &toneless,
            &target_hanji,
            &word.display_tl,
        );

        match toneless_pos {
            Some(0) => {
                stats.toneless_rank1 += 1;
                stats.toneless_top9 += 1;
                stats.toneless_any += 1;
            }
            Some(idx) if idx < 9 => {
                stats.toneless_top9 += 1;
                stats.toneless_any += 1;
            }
            Some(_) => {
                stats.toneless_any += 1;
            }
            None => {
                stats.toneless_missing += 1;
            }
        }
    }
}

pub fn check_committed_output_surprises(
    committed: &str,
    persona_name: &str,
    sentence: &CorpusSentence,
    seen_keys: &mut BTreeSet<String>,
    surprises: &mut Vec<SurpriseFinding>,
) {
    if committed.contains('\u{FFFD}') {
        let key = format!(" replacement-char:{persona_name}:{}", sentence.index);
        if seen_keys.insert(key.clone()) {
            surprises.push(SurpriseFinding {
                kind: "REPLACEMENT_CHAR_IN_OUTPUT",
                key,
                sentence_index: sentence.index,
                sentence_hanji: sentence.hanji.clone(),
                sentence_tailo: sentence.tailo.clone(),
                detail: format!("U+FFFD appeared in committed text: {committed:?}"),
            });
        }
    }
    if committed.contains("  ") {
        let key = format!("double-space:{persona_name}");
        if seen_keys.insert(key.clone()) {
            surprises.push(SurpriseFinding {
                kind: "DOUBLE_SPACE_IN_COMMITTED_TEXT",
                key,
                sentence_index: sentence.index,
                sentence_hanji: sentence.hanji.clone(),
                sentence_tailo: sentence.tailo.clone(),
                detail: format!(
                    "persona {persona_name} produced consecutive spaces in committed text: {committed:?}"
                ),
            });
        }
    }
}

fn extract_cjk_runs(text: &str) -> Vec<Vec<char>> {
    let mut runs = Vec::new();
    let mut cur = Vec::new();
    for ch in text.chars() {
        if is_cjk(ch) {
            cur.push(ch);
        } else if !cur.is_empty() {
            runs.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        runs.push(cur);
    }
    runs
}

fn is_cjk(ch: char) -> bool {
    let code = ch as u32;
    (0x3400..=0x9FFF).contains(&code) || (0x20000..=0x323AF).contains(&code)
}

fn find_matching_lexicon_hanji(
    runs: &[Vec<char>],
    syl_len: usize,
    word: &EncodedWord,
) -> Option<String> {
    let toggles = DictionarySourceToggles::default();
    let target_tl_lower = word.display_tl.to_lowercase();
    for run in runs {
        if run.len() < syl_len {
            continue;
        }
        for win in run.windows(syl_len) {
            let candidate: String = win.iter().collect();
            // A Hanji query: dictionary rows only, TL romanization.
            let rows = lookup(&candidate, InputMode::Tl, &toggles, false, 16);
            if rows.iter().any(|r| {
                r.hanji.as_deref() == Some(candidate.as_str())
                    && r.lookup_tl.to_lowercase() == target_tl_lower
            }) {
                return Some(candidate);
            }
        }
    }
    None
}

// Resolve the presented cell back to its engine identity; annotations are display
// strings and may omit or restyle the reading (AGENTS.md Core Principle 6).
fn word_position(sim: &HostSimulator, hanji: &str, canonical_tl: &str) -> Option<usize> {
    (0..sim.state.candidates.len()).find(|&index| {
        sim.state
            .candidates
            .resolve(index, false)
            .is_some_and(|(candidate, _)| {
                candidate.hanji.as_deref() == Some(hanji)
                    && candidate.canonical_tl.to_lowercase() == canonical_tl.to_lowercase()
            })
    })
}

fn hanji_position(sim: &HostSimulator, hanji: &str) -> Option<usize> {
    (0..sim.state.candidates.len()).find(|&index| {
        sim.state
            .candidates
            .resolve(index, false)
            .is_some_and(|(candidate, _)| candidate.hanji.as_deref() == Some(hanji))
    })
}

/// Checks whether the exact `(hanji, canonical_tl)` pair exists under Roman-first mode,
/// where identical-Hanji candidates are not merged (#911).
///
/// MUST only be called after the outer simulator has closed its active composition
/// (`Escape`), because `HostSimulator::new` resets the process-wide composing singleton.
fn roman_first_has_exact_word(
    user_data_dir: &Path,
    dictionaries_dir: &Path,
    input: &str,
    hanji: &str,
    canonical_tl: &str,
) -> bool {
    let settings = roman_first_tl_settings();
    let mut roman_sim = HostSimulator::new(user_data_dir, dictionaries_dir, &settings, true);
    for ch in input.chars() {
        let _ = roman_sim.step(&SimStep::KeyChar { ch, shift: false });
    }
    let found = roman_sim
        .buffer
        .lookup
        .as_ref()
        .is_some_and(|_| word_position(&roman_sim, hanji, canonical_tl).is_some());
    let _ = roman_sim.step(&SimStep::Special(SpecialKey::Escape));
    drop(roman_sim);
    reset_transient_engine_state();
    found
}

fn query_reachability_position(
    sim: &mut HostSimulator,
    user_data_dir: &Path,
    dictionaries_dir: &Path,
    input: &str,
    hanji: &str,
    canonical_tl: &str,
) -> (Option<usize>, Vec<String>) {
    for ch in input.chars() {
        let _ = sim.step(&SimStep::KeyChar { ch, shift: false });
    }
    let exact_pos = sim
        .buffer
        .lookup
        .as_ref()
        .and_then(|_| word_position(sim, hanji, canonical_tl));
    let merged_hanji_pos = if exact_pos.is_none() {
        sim.buffer
            .lookup
            .as_ref()
            .and_then(|_| hanji_position(sim, hanji))
    } else {
        None
    };
    let top_preview: Vec<String> = sim
        .buffer
        .lookup
        .as_ref()
        .map(|t| t.cells.iter().take(5).map(|c| c.text.clone()).collect())
        .unwrap_or_default();
    let _ = sim.step(&SimStep::Special(SpecialKey::Escape));

    let pos = exact_pos.or_else(|| {
        merged_hanji_pos.filter(|_| {
            roman_first_has_exact_word(user_data_dir, dictionaries_dir, input, hanji, canonical_tl)
        })
    });
    (pos, top_preview)
}

#[cfg(test)]
mod regression_tests {
    use super::super::corpus::SyllableSpec;
    use super::super::host::SimulatedClock;
    use super::*;

    #[test]
    fn reachability_distinguishes_same_hanji_with_different_readings() {
        let env = super::super::acquire_process_env();
        super::super::reset_all_persistent_state();
        let mut settings = standard_tl_settings();
        // Under Hanji-first (#911), candidates committing identical Hanji text (`代`) merge into one row.
        let mut hanji_first_sim =
            HostSimulator::new(env.user_data_dir, env.dictionaries_dir, &settings, true);
        for ch in "tai".chars() {
            hanji_first_sim
                .step(&SimStep::KeyChar { ch, shift: false })
                .expect("type reading");
        }
        let hanji_count = (0..hanji_first_sim.state.candidates.len())
            .filter(|&index| {
                hanji_first_sim
                    .state
                    .candidates
                    .resolve(index, false)
                    .is_some_and(|(c, _)| c.hanji.as_deref() == Some("代"))
            })
            .count();
        assert_eq!(hanji_count, 1, "Hanji-first merges same-Hanji candidates");
        drop(hanji_first_sim);

        // Under Roman-first, `代/tāi` and `代/tài` commit distinct text so both stay separate.
        settings.set_bool(&keys::IS_HANJI_FIRST, false);
        let mut sim = HostSimulator::new(env.user_data_dir, env.dictionaries_dir, &settings, true);
        for ch in "tai".chars() {
            sim.step(&SimStep::KeyChar { ch, shift: false })
                .expect("type reading");
        }
        let tai7 = word_position(&sim, "代", "tāi").expect("dictionary has 代/tāi");
        let tai3 = word_position(&sim, "代", "tài").expect("dictionary has 代/tài");
        assert_ne!(tai7, tai3);
        assert_eq!(word_position(&sim, "代", "tái"), None);
    }

    #[test]
    fn reachability_accommodates_hanji_first_merge_when_roman_first_has_exact_pair() {
        let env = super::super::acquire_process_env();
        super::super::reset_all_persistent_state();
        let settings = standard_tl_settings();
        let mut sim = HostSimulator::new(env.user_data_dir, env.dictionaries_dir, &settings, true);

        let (ehng_pos, _) = query_reachability_position(
            &mut sim,
            env.user_data_dir,
            env.dictionaries_dir,
            "e-hng",
            "下昏",
            "e-hng",
        );
        assert_eq!(ehng_pos, Some(0));

        let (siann_pos, _) = query_reachability_position(
            &mut sim,
            env.user_data_dir,
            env.dictionaries_dir,
            "siann2-mih",
            "啥物",
            "siánn-mih",
        );
        assert_eq!(siann_pos, Some(0));

        // Non-existent (hanji, canonical_tl) pair must remain missing even when Hanji appears under another reading.
        let (bad_tai_pos, _) = query_reachability_position(
            &mut sim,
            env.user_data_dir,
            env.dictionaries_dir,
            "tai",
            "代",
            "tái",
        );
        assert_eq!(bad_tai_pos, None);

        let sentence = CorpusSentence {
            index: 0,
            hanji: "今仔日下昏食啥物？".to_owned(),
            tailo: "Kin-á-ji̍t e-hng tsia̍h siánn-mih?".to_owned(),
            dic_url: "synthetic://hanji-merge".to_owned(),
            segments: vec![
                SentenceSegment::Word(EncodedWord {
                    display_tl: "e-hng".to_owned(),
                    digit_tl: "e-hng".to_owned(),
                    syllables: vec![
                        SyllableSpec {
                            toneless_tl: "e".to_owned(),
                            toneless_poj: "e".to_owned(),
                            tone_digit: None,
                            khinsiann_before: false,
                        },
                        SyllableSpec {
                            toneless_tl: "hng".to_owned(),
                            toneless_poj: "hng".to_owned(),
                            tone_digit: None,
                            khinsiann_before: false,
                        },
                    ],
                    tps_keys: Vec::new(),
                }),
                SentenceSegment::Word(EncodedWord {
                    display_tl: "siánn-mih".to_owned(),
                    digit_tl: "siann2-mih".to_owned(),
                    syllables: vec![
                        SyllableSpec {
                            toneless_tl: "siann".to_owned(),
                            toneless_poj: "siann".to_owned(),
                            tone_digit: Some(2),
                            khinsiann_before: false,
                        },
                        SyllableSpec {
                            toneless_tl: "mih".to_owned(),
                            toneless_poj: "mih".to_owned(),
                            tone_digit: None,
                            khinsiann_before: false,
                        },
                    ],
                    tps_keys: Vec::new(),
                }),
            ],
        };

        let mut stats = ReachabilityStats::default();
        let mut seen_keys = BTreeSet::new();
        let mut surprises = Vec::new();
        evaluate_corpus_reachability(
            env.user_data_dir,
            env.dictionaries_dir,
            &sentence,
            &mut stats,
            &mut seen_keys,
            &mut surprises,
        );
        assert!(stats.words_checked >= 2);
        assert_eq!(stats.digit_tl_missing, 0);
        assert!(surprises.is_empty(), "unexpected surprises: {surprises:?}");
    }

    #[test]
    fn learning_monotonicity_promotes_slot1_from_clean_state() {
        let env = super::super::acquire_process_env();
        super::super::reset_all_persistent_state();

        let clock = SimulatedClock::from_wall_clock();
        let t0 = clock.get_ms();
        clock.advance_ms(60_000);
        assert!(clock.get_ms() >= t0 + 60_000);

        let mut stats = ReachabilityStats::default();
        let mut seen_keys = BTreeSet::new();
        let mut surprises = Vec::new();
        for reading in ["ho2", "ki5"] {
            check_learning_monotonicity(
                env.user_data_dir,
                env.dictionaries_dir,
                reading,
                0,
                &mut stats,
                &mut seen_keys,
                &mut surprises,
            );
        }
        assert_eq!(stats.monotonicity_checks, 2);
        assert!(
            surprises.is_empty(),
            "expected slot-1 picks to promote cleanly: {surprises:?}"
        );
    }
}
