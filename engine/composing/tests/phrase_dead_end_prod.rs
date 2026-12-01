//! Production-lexicon regression for guard (f): a left-anchored phrase span
//! whose end cannot reach the farthest lattice offset, before a tone-closed
//! remainder, is not listed (`tsioksiunn7` must not list 祝壽 `tsiok-siū`,
//! whose pick would write `nn7` raw).

use crate::common::{fetch_hanji, production_lexicon_ready, Fetch};

fn hanji(raw: &str, mode: &str) -> Vec<String> {
    fetch_hanji(raw, mode, Fetch::default())
}

fn has(got: &[String], word: &str) -> bool {
    got.iter().any(|h| h == word)
}

#[test]
fn phrase_ending_inside_a_closed_syllable_is_not_listed() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    // Each word's reading stops inside the last typed syllable, and the
    // typed tone closes what is left (`nn7`, `nn1`, `n2`).
    let cases = [
        ("tl", "tsioksiunn7", "祝壽"),
        ("tl", "sisiunn7", "時時"),
        ("tl", "huikiunn1", "飛機"),
        ("tl", "kantann2", "簡單"),
        ("poj", "chioksiunn7", "祝壽"),
        // TPS: closed by the tone marks (`ㄒㄧㆵ` = sit, cut after `ㄒㄧ`).
        ("tps", "ㄒㄧㄠ ㄒㄧㆵ ㄍㄠ˪ㄨㄧ˫", "小時"),
    ];
    for (mode, raw, word) in cases {
        let got = hanji(raw, mode);
        assert!(
            !has(&got, word),
            "{mode} {raw}: {word} must not be listed; got {got:?}"
        );
    }
}

#[test]
fn phrase_stays_while_open_whole_or_before_a_mistyped_tail() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    let cases = [
        // The whole buffer.
        ("tsioksiu7", "祝壽"),
        // Toneless: `nn` is still an open tail.
        ("tsioksiunn", "祝壽"),
        // A mistyped tail with no syllable: the phrase reaches the farthest
        // offset and stays (behavioral-invariants §18).
        ("tai5gi2boh7", "台語"),
        ("taigixoh7", "台語"),
        ("kantanxoh7", "簡單"),
    ];
    for (raw, word) in cases {
        let got = hanji(raw, "tl");
        assert!(has(&got, word), "{raw}: {word} missing; got {got:?}");
    }
    // TPS control: 小時 typed whole.
    let got = hanji("ㄒㄧㄠˋㄒㄧˊ", "tps");
    assert!(has(&got, "小時"), "ㄒㄧㄠˋㄒㄧˊ: 小時 missing; got {got:?}");
}
