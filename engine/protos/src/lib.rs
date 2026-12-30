//! Generated protobuf bindings for the Taigi engine wire types.
//!
//! Hand-written shell crate: every type is `include!`'d from the prost-build
//! output (`$OUT_DIR/taigi.engine.rs`), regenerated each build by `build.rs`
//! from `engine/protos/proto/{envelope,phonetics,composing,lexicon,nextword,
//! case}.proto`. Platform-side bindings (iOS `.pb.swift`, Android `.java`)
//! are NOT generated here — see `engine/scripts/gen-platform-protos.sh`.
//!
//! `clippy::all` + `clippy::pedantic` are silenced because the included
//! prost output lints noisily and is regenerated on every build.

#![allow(clippy::all, clippy::pedantic)]
#![warn(missing_docs)]

/// Prost-generated protobuf wire types compiled from `engine/protos/proto/*.proto`.
#[allow(missing_docs)]
pub mod engine {
    include!(concat!(env!("OUT_DIR"), "/taigi.engine.rs"));
}

impl engine::AppConfig {
    /// Whether candidate cells render romanization only (Candidate Display = Romanization Only).
    ///
    /// The single normalisation point for `candidate_display_mode`: the
    /// proto3 default `0`, an unknown value from a newer platform, and
    /// `SIDE_BY_SIDE` all answer `false` (legacy behaviour), so the two
    /// engine readers can never drift on the fallback.
    pub fn is_roman_only_display(&self) -> bool {
        // prost's accessor already maps an unknown value to `Unspecified`.
        self.candidate_display_mode() == engine::CandidateDisplayMode::RomanOnly
    }

    /// Whether every candidate cell shows ONE script (Romanization Only, or Hanji with Romanization's
    /// split cells) — the displays under which a cell that reads like an
    /// earlier one is collapsed into it (§42 / §44), so the collapsed row's
    /// identity has to survive on the survivor. For Hanji with Romanization the collapse is
    /// [`split_single_script_cells`], which keeps the FIRST roman cell — the
    /// slot-0 §34 literal — as the survivor. Pairing (and the
    /// same fallbacks as [`Self::is_roman_only_display`]) answer `false`.
    pub fn is_single_script_display(&self) -> bool {
        matches!(
            self.candidate_display_mode(),
            engine::CandidateDisplayMode::RomanOnly | engine::CandidateDisplayMode::Combined
        )
    }

    /// Whether the keyboard is on the TPS (Bopomofo) layout: `input_mode` is
    /// `"tps"` (either spelling `phonetics::api::parse_input_mode` accepts).
    /// The engine ships inside each app, so this is the only TPS wire; the
    /// two readers below apply the TPS fold to the stored swap / separator.
    pub fn is_tps_layout(&self) -> bool {
        matches!(self.input_mode.as_str(), "tps" | "TPS")
    }

    /// Whether the keyboard is on the Sok-phah shorthand layout (`"sh"`).
    pub fn is_sh_layout(&self) -> bool {
        matches!(
            self.input_mode.as_str(),
            "sh" | "SH" | "sokphah" | "sok-phah"
        )
    }

    /// Whether romanization output renders in POJ: POJ input mode, or
    /// Sok-phah shorthand when `prefer_poj_output` is set.
    pub fn renders_poj(&self) -> bool {
        matches!(self.input_mode.as_str(), "poj" | "POJ")
            || (self.is_sh_layout() && self.prefer_poj_output)
    }

    /// Whether candidate lists go out as §42 split cells
    /// ([`split_single_script_cells`]): Hanji with Romanization, off the TPS
    /// layout (TPS is Hanji-first by construction and ignores Candidate Display).
    pub fn splits_single_script_cells(&self) -> bool {
        self.candidate_display_mode() == engine::CandidateDisplayMode::Combined
            && !self.is_tps_layout()
    }

    /// Whether every dictionary word also lists its romanization as a word of
    /// its own (Hàn-Lô lām, `han_lo_mixed`): on a TL / POJ layout only — never
    /// on the TPS layout, which never shows one, nor in English input — and
    /// never where a cell already commits the romanization: Romanization Only,
    /// and Pairing led by the romanization (the swap off), whose `tsia̍h / 食`
    /// cell writes `tsia̍h` already. Hanji with Romanization lists them in either
    /// order, its cells being one script each. A TPS-glyph buffer on a roman
    /// layout is excluded by the caller, which knows the buffer's mode.
    pub fn lists_roman_twins(&self) -> bool {
        self.han_lo_mixed
            && !self.is_roman_only_display()
            && (self.is_hanji_first || self.is_single_script_display())
            && !self.is_tps_layout()
            // English input (`phonetics::api::parse_input_mode`'s spellings).
            && !matches!(self.input_mode.as_str(), "english" | "English" | "EN")
    }

    /// Whether the composition renders Hanji first: the swap, or the TPS
    /// layout (which shows Hanji / Bopomofo, never the romanization).
    pub fn renders_hanji_first(&self) -> bool {
        self.is_hanji_first || self.is_tps_layout()
    }

    /// Whether each candidate cell commits plain Hanji alone (without bracketed
    /// phonetic annotation): TPS layout or TPS-typed buffer with brackets off,
    /// or Hanji-first paired display (`SideBySide`) with brackets off.
    /// `RomanOnly` and `Combined` (`is_single_script_display()`) answer `false`
    /// on roman layouts because `RomanOnly` commits romanization and `Combined`
    /// splits Hanji and romanization into separate cells.
    pub fn commits_plain_hanji(&self, is_tps_buffer: bool) -> bool {
        !self.output_both_scripts
            && ((is_tps_buffer || self.is_tps_layout())
                || (self.renders_hanji_first() && !self.is_single_script_display()))
    }

    /// What replaces the dictionary's syllable hyphen in the rendered
    /// romanization (Syllable Separator, §49): `None` keeps the romanization
    /// as it is — Hyphen, the proto default, an unknown value, and always the
    /// TPS layout, whose Bopomofo cell text (`CandidateMessage.tps_text`) the
    /// engine renders from the hyphenated `roman`; `Some("")` drops it (None);
    /// `Some(" ")` writes a space (Space). Fed to `phonetics::api::syllable_joiner_display`.
    pub fn rendered_syllable_joiner(&self) -> Option<&'static str> {
        if self.is_tps_layout() {
            return None;
        }
        // prost's accessor already maps an unknown value to `Unspecified`.
        match self.syllable_separator() {
            engine::SyllableSeparator::None => Some(""),
            engine::SyllableSeparator::Space => Some(" "),
            engine::SyllableSeparator::Unspecified | engine::SyllableSeparator::Hyphen => None,
        }
    }

    /// Whether Romanization Auto-Space (Switch 1) is effectively enabled.
    ///
    /// TPS mode (`input_mode == "tps"`) is fully exempt (D5).
    pub fn effective_auto_space(&self) -> bool {
        !self.is_tps_layout() && self.auto_space_enabled
    }

    /// Whether Han-Lo Auto-Space (Switch 2) is effectively enabled.
    ///
    /// Cascades from Switch 1 (`effective_auto_space`) and is inert under TPS (D1, D5).
    pub fn effective_han_lo_auto_space(&self) -> bool {
        self.effective_auto_space() && self.han_lo_auto_space_enabled
    }

    /// Joiner string for in-word Hanji↔Latin boundaries (D1, D2, D5).
    ///
    /// Returns `None` when Han-Lo Auto-Space is effectively off (including TPS).
    /// When on, returns `Some(" ")` if Switch 3 is off, or follows
    /// `SyllableSeparator` (`"-"` under Hyphen/Unspecified, `" "` under Space,
    /// `""` under None) when Switch 3 is on.
    pub fn effective_han_lo_in_word_joiner(&self) -> Option<&'static str> {
        if !self.effective_han_lo_auto_space() {
            return None;
        }
        if self.han_lo_in_word_hyphen_enabled {
            Some(self.rendered_syllable_joiner().unwrap_or("-"))
        } else {
            Some(" ")
        }
    }

    /// Whether Annotate in Brackets spacing is effectively enabled (D5, D11).
    ///
    /// Off under TPS and Romanization Only.
    pub fn effective_bracket_spacing(&self) -> bool {
        !self.is_tps_layout() && !self.is_roman_only_display() && self.output_both_scripts
    }

    /// Effective POJ nasal-marker casing mode (§53).
    ///
    /// When `nasal_marker_case_mode` is `Unspecified` (proto3 default or an
    /// unknown value from a newer platform), falls back to the legacy
    /// `force_lowercase_nasal_marker` bool so older callers keep their exact
    /// behaviour.
    pub fn effective_nasal_marker_case_mode(&self) -> engine::NasalMarkerCaseMode {
        match self.nasal_marker_case_mode() {
            engine::NasalMarkerCaseMode::Unspecified => {
                if self.force_lowercase_nasal_marker {
                    engine::NasalMarkerCaseMode::AlwaysLowercase
                } else {
                    engine::NasalMarkerCaseMode::FollowPreviousLetter
                }
            }
            mode => mode,
        }
    }
}

/// The §42 split (Candidate Display = Hanji with Romanization): each row
/// becomes a Hanji cell (when `hanji_of` is non-empty) then a romanization
/// cell (when `roman_of` is non-empty), each a clone of the row marked by
/// `mark` with its [`engine::CellScript`]. Each script dedupes on the text its
/// cell shows, first-seen wins: a one-script cell carries nothing that could
/// tell it from an earlier cell reading the same (USER 2026-09-03: "the same
/// Hanji or romanization must not appear twice"), so 重/tîng and 重/tāng draw
/// ONE 重 cell and keep both roman cells, and the §34 literal leading the list
/// absorbs a later row's same roman. The Continuous list
/// (`composing::requests`) and NextWord predictions (`nextword::filter`)
/// differ only in the projections.
pub fn split_single_script_cells<T: Clone>(
    rows: Vec<T>,
    hanji_of: impl Fn(&T) -> &str,
    roman_of: impl Fn(&T) -> &str,
    mark: impl Fn(&mut T, engine::CellScript),
) -> Vec<T> {
    let mut cells = Vec::with_capacity(rows.len() * 2);
    let mut seen_hanji = std::collections::HashSet::with_capacity(rows.len());
    let mut seen_roman = std::collections::HashSet::with_capacity(rows.len());
    // `contains` before `insert`: a duplicate allocates no owned key.
    for row in rows {
        let hanji = hanji_of(&row);
        let shows_hanji =
            !hanji.is_empty() && !seen_hanji.contains(hanji) && seen_hanji.insert(hanji.to_owned());
        let roman = roman_of(&row);
        let shows_roman =
            !roman.is_empty() && !seen_roman.contains(roman) && seen_roman.insert(roman.to_owned());
        // The row is cloned only when it yields both cells.
        match (shows_hanji, shows_roman) {
            (true, true) => {
                let mut hanji_cell = row.clone();
                mark(&mut hanji_cell, engine::CellScript::Hanji);
                cells.push(hanji_cell);
                let mut roman_cell = row;
                mark(&mut roman_cell, engine::CellScript::Roman);
                cells.push(roman_cell);
            }
            (true, false) | (false, true) => {
                let mut cell = row;
                let script = if shows_hanji {
                    engine::CellScript::Hanji
                } else {
                    engine::CellScript::Roman
                };
                mark(&mut cell, script);
                cells.push(cell);
            }
            (false, false) => {}
        }
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::engine::{AppConfig, CandidateDisplayMode, NasalMarkerCaseMode, SyllableSeparator};

    fn config(input_mode: &str, swapped: bool) -> AppConfig {
        AppConfig {
            input_mode: input_mode.to_owned(),
            is_hanji_first: swapped,
            ..AppConfig::default()
        }
    }

    fn separated(input_mode: &str, separator: SyllableSeparator) -> AppConfig {
        AppConfig {
            syllable_separator: separator as i32,
            ..config(input_mode, false)
        }
    }

    #[test]
    fn tps_layout_is_the_tps_input_mode_only() {
        assert!(config("tps", false).is_tps_layout());
        assert!(config("TPS", false).is_tps_layout());
        for mode in ["tl", "poj", "english", "", "Tps"] {
            assert!(!config(mode, false).is_tps_layout(), "{mode:?}");
        }
    }

    #[test]
    fn roman_twins_list_on_a_tl_or_poj_layout_only() {
        let han_lo = |mode: &str| AppConfig {
            han_lo_mixed: true,
            ..config(mode, true)
        };
        assert!(han_lo("tl").lists_roman_twins());
        assert!(han_lo("poj").lists_roman_twins());
        for mode in ["tps", "english", "English", "EN"] {
            assert!(!han_lo(mode).lists_roman_twins(), "{mode:?}");
        }
        assert!(!config("tl", true).lists_roman_twins());
        // Pairing led by the romanization: its cell already writes it.
        let roman_first = |display: CandidateDisplayMode| AppConfig {
            han_lo_mixed: true,
            candidate_display_mode: display as i32,
            ..config("tl", false)
        };
        assert!(!roman_first(CandidateDisplayMode::SideBySide).lists_roman_twins());
        assert!(roman_first(CandidateDisplayMode::Combined).lists_roman_twins());
    }

    #[test]
    fn tps_layout_renders_hanji_first_whatever_the_stored_swap() {
        assert!(config("tps", false).renders_hanji_first());
        assert!(config("tps", true).renders_hanji_first());
        assert!(config("tl", true).renders_hanji_first());
        assert!(!config("tl", false).renders_hanji_first());
        assert!(!config("poj", false).renders_hanji_first());
    }

    #[test]
    fn syllable_joiner_follows_the_separator_off_the_tps_layout() {
        for mode in ["tl", "poj"] {
            assert_eq!(
                separated(mode, SyllableSeparator::None).rendered_syllable_joiner(),
                Some("")
            );
            assert_eq!(
                separated(mode, SyllableSeparator::Space).rendered_syllable_joiner(),
                Some(" ")
            );
            assert_eq!(
                separated(mode, SyllableSeparator::Hyphen).rendered_syllable_joiner(),
                None
            );
            assert_eq!(
                config(mode, false).rendered_syllable_joiner(),
                None,
                "proto default"
            );
        }
        let mut unknown = config("tl", false);
        unknown.syllable_separator = 99;
        assert_eq!(unknown.rendered_syllable_joiner(), None, "unknown value");
    }

    #[test]
    fn auto_space_cascade_and_in_word_joiner_respect_tps_and_separator() {
        let mk = |mode: &str, s1: bool, s2: bool, s3: bool, sep: SyllableSeparator| AppConfig {
            input_mode: mode.to_owned(),
            auto_space_enabled: s1,
            han_lo_auto_space_enabled: s2,
            han_lo_in_word_hyphen_enabled: s3,
            syllable_separator: sep as i32,
            ..AppConfig::default()
        };

        // (OFF, *, *)
        let off = mk("tl", false, true, true, SyllableSeparator::Hyphen);
        assert!(!off.effective_auto_space());
        assert!(!off.effective_han_lo_auto_space());
        assert_eq!(off.effective_han_lo_in_word_joiner(), None);

        // (ON, OFF, *)
        let s1_only = mk("tl", true, false, true, SyllableSeparator::Hyphen);
        assert!(s1_only.effective_auto_space());
        assert!(!s1_only.effective_han_lo_auto_space());
        assert_eq!(s1_only.effective_han_lo_in_word_joiner(), None);

        // (ON, ON, OFF)
        let s12 = mk("tl", true, true, false, SyllableSeparator::Hyphen);
        assert!(s12.effective_han_lo_auto_space());
        assert_eq!(s12.effective_han_lo_in_word_joiner(), Some(" "));

        // (ON, ON, ON) follows SyllableSeparator (D2)
        assert_eq!(
            mk("tl", true, true, true, SyllableSeparator::Hyphen).effective_han_lo_in_word_joiner(),
            Some("-")
        );
        assert_eq!(
            mk("poj", true, true, true, SyllableSeparator::Unspecified)
                .effective_han_lo_in_word_joiner(),
            Some("-")
        );
        assert_eq!(
            mk("tl", true, true, true, SyllableSeparator::Space).effective_han_lo_in_word_joiner(),
            Some(" ")
        );
        assert_eq!(
            mk("tl", true, true, true, SyllableSeparator::None).effective_han_lo_in_word_joiner(),
            Some("")
        );

        // TPS exemption (D5)
        let tps = AppConfig {
            output_both_scripts: true,
            ..mk("tps", true, true, true, SyllableSeparator::Hyphen)
        };
        assert!(!tps.effective_auto_space());
        assert!(!tps.effective_han_lo_auto_space());
        assert_eq!(tps.effective_han_lo_in_word_joiner(), None);
        assert!(!tps.effective_bracket_spacing());

        // Bracket spacing off under RomanOnly, on under SideBySide/Combined
        assert!(AppConfig {
            input_mode: "tl".to_owned(),
            output_both_scripts: true,
            candidate_display_mode: CandidateDisplayMode::SideBySide as i32,
            ..AppConfig::default()
        }
        .effective_bracket_spacing());
        assert!(!AppConfig {
            input_mode: "tl".to_owned(),
            output_both_scripts: true,
            candidate_display_mode: CandidateDisplayMode::RomanOnly as i32,
            ..AppConfig::default()
        }
        .effective_bracket_spacing());
    }

    #[test]
    fn tps_layout_never_rewrites_the_syllable_hyphen() {
        for separator in [SyllableSeparator::None, SyllableSeparator::Space] {
            assert_eq!(separated("tps", separator).rendered_syllable_joiner(), None);
        }
    }

    #[test]
    fn effective_nasal_marker_case_mode_falls_back_to_legacy_bool() {
        assert_eq!(
            AppConfig::default().effective_nasal_marker_case_mode(),
            NasalMarkerCaseMode::FollowPreviousLetter
        );
        let legacy_lower = AppConfig {
            force_lowercase_nasal_marker: true,
            ..AppConfig::default()
        };
        assert_eq!(
            legacy_lower.effective_nasal_marker_case_mode(),
            NasalMarkerCaseMode::AlwaysLowercase
        );
        let first_n = AppConfig {
            force_lowercase_nasal_marker: true,
            nasal_marker_case_mode: NasalMarkerCaseMode::FollowFirstN as i32,
            ..AppConfig::default()
        };
        assert_eq!(
            first_n.effective_nasal_marker_case_mode(),
            NasalMarkerCaseMode::FollowFirstN
        );
    }

    #[test]
    fn commits_plain_hanji_requires_brackets_off_and_paired_hanji_or_tps() {
        let mk =
            |mode: &str, swapped: bool, brackets: bool, disp: CandidateDisplayMode| AppConfig {
                input_mode: mode.to_owned(),
                is_hanji_first: swapped,
                output_both_scripts: brackets,
                candidate_display_mode: disp as i32,
                ..AppConfig::default()
            };
        assert!(mk("tl", true, false, CandidateDisplayMode::SideBySide).commits_plain_hanji(false));
        assert!(!mk("tl", true, true, CandidateDisplayMode::SideBySide).commits_plain_hanji(false));
        assert!(
            !mk("tl", false, false, CandidateDisplayMode::SideBySide).commits_plain_hanji(false)
        );
        assert!(!mk("tl", true, false, CandidateDisplayMode::Combined).commits_plain_hanji(false));
        assert!(!mk("tl", true, false, CandidateDisplayMode::RomanOnly).commits_plain_hanji(false));
        assert!(mk("tps", false, false, CandidateDisplayMode::Combined).commits_plain_hanji(false));
        assert!(mk("tl", false, false, CandidateDisplayMode::SideBySide).commits_plain_hanji(true));
        assert!(!mk("tps", false, true, CandidateDisplayMode::SideBySide).commits_plain_hanji(true));
    }

    #[test]
    fn only_hanji_with_romanization_off_the_tps_layout_splits() {
        let display = |input_mode: &str, mode: CandidateDisplayMode| AppConfig {
            candidate_display_mode: mode as i32,
            ..config(input_mode, false)
        };
        assert!(display("tl", CandidateDisplayMode::Combined).splits_single_script_cells());
        assert!(display("poj", CandidateDisplayMode::Combined).splits_single_script_cells());
        assert!(!display("tps", CandidateDisplayMode::Combined).splits_single_script_cells());
        for mode in [
            CandidateDisplayMode::SideBySide,
            CandidateDisplayMode::RomanOnly,
            CandidateDisplayMode::Unspecified,
        ] {
            assert!(
                !display("tl", mode).splits_single_script_cells(),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn split_lists_hanji_then_roman_cells_deduped_per_script_first_seen() {
        use super::engine::CellScript;
        // trace: literal tâi (hanji-less) → one roman cell and absorbs 台's
        // roman; 重 tîng / 重 tāng draw ONE 重 cell and keep both roman cells;
        // 食 / 𤆬 keep both hanji cells and share one tsia̍h; a repeated 食
        // (another span) adds nothing.
        let rows = vec![
            ("", "tâi", 0),
            ("台", "tâi", 1),
            ("重", "tîng", 2),
            ("重", "tāng", 3),
            ("食", "tsia̍h", 4),
            ("𤆬", "tsia̍h", 5),
            ("食", "tsia̍h", 6),
        ];
        let cells = super::split_single_script_cells(
            rows.into_iter()
                .map(|(hanji, roman, id)| (hanji, roman, id, CellScript::Paired))
                .collect(),
            |row| row.0,
            |row| row.1,
            |row, script| row.3 = script,
        );
        let shown: Vec<(usize, CellScript)> = cells.iter().map(|c| (c.2, c.3)).collect();
        assert_eq!(
            shown,
            vec![
                (0, CellScript::Roman),
                (1, CellScript::Hanji),
                (2, CellScript::Hanji),
                (2, CellScript::Roman),
                (3, CellScript::Roman),
                (4, CellScript::Hanji),
                (4, CellScript::Roman),
                (5, CellScript::Hanji),
            ]
        );
    }
}
