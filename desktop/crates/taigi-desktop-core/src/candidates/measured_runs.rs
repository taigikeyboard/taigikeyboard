//! Two-pass batch measurement adapter over [`TextMeasurer`].
//!
//! When measuring text via a batched ruler — such as Web's WASM/JS DOM
//! boundary or Linux's locked font ruler — measuring each string on demand
//! inside [`CandidateMetrics`](super::CandidateMetrics) would pay per-query
//! overhead. Instead, callers run two passes:
//! 1. Pass 1 uses [`RunRecorder`] as the [`TextMeasurer`], recording every
//!    `(text, font.size)` run queried while returning `0.0`, then appends
//!    candidate cell runs via [`RunRecorder::push_cells`] and measures the whole
//!    batch in one call.
//! 2. Pass 2 constructs [`MeasuredRuns`] from the recorded runs and measured
//!    widths, and passes it as the [`TextMeasurer`] to answer cached widths
//!    when measuring candidate cells (and, where a caller such as Web
//!    re-resolves metrics against real widths, when resolving
//!    [`CandidateMetrics`](super::CandidateMetrics)).
//!
//! Both passes share `line_height(font) = font.size * 1.2`.

use std::cell::RefCell;
use std::collections::HashMap;

use super::{CandidateMetrics, FontSpec, TextMeasurer};
use crate::composing::CandidateCellContent;

/// Matches the web panel's `line-height: 1.2` (`web/src/style.css`) as well as
/// Linux's candidate list line height.
const LINE_HEIGHT_RATIO: f32 = 1.2;

fn line_height(font: FontSpec) -> f32 {
    font.size * LINE_HEIGHT_RATIO
}

/// First-pass [`TextMeasurer`] that records `(text, font_size)` runs in query
/// order while returning `0.0` widths.
#[derive(Debug, Default)]
pub struct RunRecorder {
    runs: RefCell<Vec<(String, f32)>>,
}

impl RunRecorder {
    /// Creates an empty recorder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a `(text, font_size)` run to the batch.
    pub fn push(&self, text: impl Into<String>, font_size: f32) {
        self.runs.borrow_mut().push((text.into(), font_size));
    }

    /// Appends each candidate's primary text at `metrics.candidate_font().size`
    /// and any non-empty annotation at `metrics.annotation_font().size`.
    pub fn push_cells(&self, cells: &[CandidateCellContent], metrics: &CandidateMetrics) {
        let candidate_size = metrics.candidate_font().size;
        let annotation_size = metrics.annotation_font().size;
        for cell in cells {
            self.push(cell.text.clone(), candidate_size);
            if let Some(annotation) = cell.annotation.as_deref().filter(|text| !text.is_empty()) {
                self.push(annotation, annotation_size);
            }
        }
    }

    /// Consumes the recorder and returns the recorded runs in insertion order.
    pub fn into_runs(self) -> Vec<(String, f32)> {
        self.runs.into_inner()
    }
}

impl TextMeasurer for RunRecorder {
    fn width(&self, text: &str, font: FontSpec) -> f32 {
        self.push(text, font.size);
        0.0
    }

    fn line_height(&self, font: FontSpec) -> f32 {
        line_height(font)
    }
}

/// Second-pass [`TextMeasurer`] backed by batch-measured run widths, keyed by
/// `font.size.to_bits()` and text.
#[derive(Debug, Default)]
pub struct MeasuredRuns {
    widths: HashMap<u32, HashMap<String, f32>>,
}

impl MeasuredRuns {
    /// Builds a lookup table by pairing each `(text, font_size)` run with its
    /// measured advance width.
    pub fn from_widths(
        runs: impl IntoIterator<Item = (String, f32)>,
        widths: impl IntoIterator<Item = f32>,
    ) -> Self {
        let mut table = HashMap::<u32, HashMap<String, f32>>::new();
        for ((text, size), width) in runs.into_iter().zip(widths) {
            table.entry(size.to_bits()).or_default().insert(text, width);
        }
        Self { widths: table }
    }
}

impl TextMeasurer for MeasuredRuns {
    fn width(&self, text: &str, font: FontSpec) -> f32 {
        self.widths
            .get(&font.size.to_bits())
            .and_then(|widths| widths.get(text))
            .copied()
            .unwrap_or(0.0)
    }

    fn line_height(&self, font: FontSpec) -> f32 {
        line_height(font)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidates::{CandidateCellArrangement, CandidateChrome, CandidateIndexLabel};
    use crate::settings::{CandidateFontChoice, CandidateFontSelection, CandidateSizeChoice};

    fn font(size: f32) -> FontSpec {
        FontSpec {
            selection: CandidateFontSelection::BuiltIn(CandidateFontChoice::System),
            size,
        }
    }

    #[test]
    fn run_recorder_records_queries_and_cells_while_skipping_empty_annotations() {
        let recorder = RunRecorder::new();
        assert_eq!(recorder.width("8", font(10.0)), 0.0);
        assert_eq!(recorder.line_height(font(15.0)), 15.0 * 1.2);
        recorder.push("custom", 12.0);

        let metrics = CandidateMetrics::resolve_with_chrome(
            CandidateSizeChoice::Standard,
            CandidateFontSelection::default(),
            CandidateCellArrangement::Inline,
            CandidateChrome::MACOS,
            false,
            &RunRecorder::new(),
        );
        let cells = [
            CandidateCellContent::new("台語", Some("tâi-gí".to_owned())),
            CandidateCellContent::new("無標註", None),
            CandidateCellContent {
                text: "空標註".to_owned(),
                annotation: Some(String::new()),
            },
        ];
        recorder.push_cells(&cells, &metrics);

        let candidate_size = metrics.candidate_font().size;
        let annotation_size = metrics.annotation_font().size;
        assert_eq!(
            recorder.into_runs(),
            vec![
                ("8".to_owned(), 10.0),
                ("custom".to_owned(), 12.0),
                ("台語".to_owned(), candidate_size),
                ("tâi-gí".to_owned(), annotation_size),
                ("無標註".to_owned(), candidate_size),
                ("空標註".to_owned(), candidate_size),
            ]
        );
    }

    #[test]
    fn measured_runs_distinguishes_font_sizes_and_defaults_missing_entries_to_zero() {
        let runs = vec![("永".to_owned(), 16.0), ("永".to_owned(), 20.0)];
        let measured = MeasuredRuns::from_widths(runs, [16.5, 21.0, 99.0]);

        assert_eq!(measured.width("永", font(16.0)), 16.5);
        assert_eq!(measured.width("永", font(20.0)), 21.0);
        assert_eq!(measured.width("永", font(18.0)), 0.0);
        assert_eq!(measured.width("absent", font(16.0)), 0.0);
        assert_eq!(measured.line_height(font(20.0)), 20.0 * 1.2);

        // Fewer widths than runs also works without panicking; unmeasured tail stays 0.0.
        let truncated =
            MeasuredRuns::from_widths(vec![("a".to_owned(), 14.0), ("b".to_owned(), 14.0)], [7.0]);
        assert_eq!(truncated.width("a", font(14.0)), 7.0);
        assert_eq!(truncated.width("b", font(14.0)), 0.0);
    }

    #[test]
    fn two_pass_round_trip_with_candidate_metrics() {
        let cells = [
            CandidateCellContent::new("台灣", Some("tâi-uân".to_owned())),
            CandidateCellContent::new("abc", None),
        ];
        let recorder = RunRecorder::new();
        let pass1 = CandidateMetrics::resolve_with_chrome(
            CandidateSizeChoice::Standard,
            CandidateFontSelection::default(),
            CandidateCellArrangement::Stacked,
            CandidateChrome::MACOS,
            false,
            &recorder,
        );
        recorder.push_cells(&cells, &pass1);
        let runs = recorder.into_runs();

        for form in &CandidateIndexLabel::widest_label_forms(false) {
            assert!(
                runs.iter()
                    .any(|(text, size)| text == form && *size == pass1.index_font().size),
                "missing index form {form}"
            );
        }
        assert!(runs
            .iter()
            .any(|(text, size)| text == "永" && *size == pass1.candidate_font().size));

        // Synthetic batch measurement: 0.75 * size per char.
        let widths: Vec<f32> = runs
            .iter()
            .map(|(text, size)| text.chars().count() as f32 * size * 0.75)
            .collect();
        let answers = MeasuredRuns::from_widths(runs, widths);

        let pass2 = CandidateMetrics::resolve_with_chrome(
            CandidateSizeChoice::Standard,
            CandidateFontSelection::default(),
            CandidateCellArrangement::Stacked,
            CandidateChrome::MACOS,
            false,
            &answers,
        );
        let candidate_size = pass2.candidate_font().size;
        let annotation_size = pass2.annotation_font().size;
        assert_eq!(
            pass2.measure_primary_width("台灣", &answers),
            (2.0 * candidate_size * 0.75).ceil()
        );
        assert_eq!(
            pass2.measure_primary_width("abc", &answers),
            (3.0 * candidate_size * 0.75).ceil()
        );
        assert_eq!(
            pass2.measure_annotation(Some("tâi-uân"), &answers),
            Some((7.0 * annotation_size * 0.75).ceil())
        );
        assert_eq!(pass2.measure_annotation(None, &answers), None);
    }
}
