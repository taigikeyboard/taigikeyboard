//! Production-lexicon regression test for neutral-tone pieces that open with
//! `--` (issue #640): offered beside the plain reading, never ahead of it.

use crate::common::{config, fetch_cells, production_lexicon_ready, Cell, Fetch};

fn fetch_tl(raw: &str) -> Vec<Cell> {
    let fetch = Fetch {
        literal_roman_candidate_disabled: true,
        ..Fetch::default()
    };
    fetch_cells(&config("tl"), raw, fetch)
}

#[test]
fn neutral_tone_piece_is_offered_below_the_plain_reading() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    for (raw, hanji, plain, piece) in [
        ("khikhi", "起去", "khí--khì", "--khí-khì"),
        ("khilai", "起來", "khí--lâi", "--khí-lâi"),
        ("lohlai", "落來", "lo̍h--lâi", "--lo̍h-lâi"),
        ("tsite", "一下", "tsi̍t-ē", "--tsi̍t-ē"),
    ] {
        let cells = fetch_tl(raw);
        let position = |roman: &str| {
            cells
                .iter()
                .position(|c| c.0.as_deref() == Some(hanji) && c.1 == roman)
                .unwrap_or_else(|| panic!("{raw}: no {roman} in {cells:?}"))
        };
        assert!(position(plain) < position(piece), "{raw}: {cells:?}");
    }
}

#[test]
fn sentence_does_not_open_with_the_neutral_tone_piece() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    let cells = fetch_tl("khi2khi3lau5ting2");
    assert_eq!(cells[0].0.as_deref(), Some("起去樓頂"), "{cells:?}");
    assert_eq!(cells[0].1, "khí--khì lâu-tíng", "{cells:?}");
}
