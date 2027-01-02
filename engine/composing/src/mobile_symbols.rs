//! Mobile-only presentation. The ordered dictionary results keep their spans and
//! identities. A symbol is a single Hanji-side cell, never a learned reading.
use phonetics::InputMode;
use protos::engine::{CandidateMessage as Cell, CellScript};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

type Index = HashMap<(&'static str, &'static str), Vec<&'static str>>;
static INDEX: LazyLock<Index> = LazyLock::new(|| {
    let mut table = Index::new();
    for line in include_str!("mobile_symbols.tsv").lines() {
        let mut fields = line.split('\t');
        if let (Some(kind), Some(key)) = (fields.next(), fields.next()) {
            table.entry((kind, key)).or_default().extend(fields);
        }
    }
    table
});

fn key(raw: &str) -> String {
    phonetics::normalize_input(raw)
        .chars()
        .filter(char::is_ascii_alphabetic)
        .collect()
}

pub(crate) fn suggestions(raw: &str, mode: InputMode, end: u32, cells: &[Cell]) -> Vec<Cell> {
    if mode == InputMode::English || raw.is_empty() {
        return vec![];
    }
    let body = if mode == InputMode::Tps {
        key(&phonetics::tps_to_tl(raw))
    } else {
        key(raw)
    };
    if body.is_empty() {
        return vec![];
    }
    let mut seen: HashSet<&str> = cells
        .iter()
        .flat_map(|c| [c.display_text.as_str(), c.hanji.as_deref().unwrap_or("")])
        .collect();
    let mut result = Vec::new();
    let mut matched = false;
    let mut add = |values: &[&'static str], first: bool| {
        for &v in values {
            if result.len() == 8 {
                break;
            }
            if seen.insert(v) {
                result.push(Cell {
                    display_text: v.into(),
                    hanji: Some(v.into()),
                    tps_text: v.into(),
                    cell_script: CellScript::Hanji as i32,
                    consumed_span_end: end,
                    ..Default::default()
                });
                if !first {
                    break;
                }
            }
        }
    };
    let mut words = HashSet::new();
    for c in cells.iter().take(8) {
        let Some(word) = c.hanji.as_deref() else {
            continue;
        };
        let Some(values) = INDEX.get(&("word", word)) else {
            continue;
        };
        let reading = if mode == InputMode::Tps {
            &c.canonical_tl
        } else {
            &c.roman
        };
        if c.consumed_span_end != end || key(reading) != body || !words.insert(word) {
            continue;
        }
        add(values, !matched);
        matched = true;
    }
    if !matched && !raw.chars().any(|v| v.is_ascii_digit()) {
        for kind in ["common", if mode == InputMode::Poj { "poj" } else { "tl" }] {
            if let Some(keys) = INDEX.get(&(kind, &body)) {
                for &word in keys {
                    if let Some(values) = INDEX.get(&("word", word)) {
                        add(values, !matched);
                        matched = true;
                    }
                }
                if matched {
                    break;
                }
            }
        }
    }
    result
}

// Keep the lead candidate in place and distribute overflow through the
// existing variable-width row layout. Never add more than two near the front.
pub(crate) fn insert(mut cells: Vec<Cell>, symbols: Vec<Cell>) -> Vec<Cell> {
    for (i, symbol) in symbols.into_iter().enumerate() {
        cells.insert([1, 3, 10, 12, 14, 16, 18, 20][i].min(cells.len()), symbol);
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn taigi_keywords_and_whole_sequences() {
        for (word, symbol) in [
            ("王梨", "🍍"),
            ("鳥鼠", "🐭"),
            ("掣一趒", "😱"),
            ("老師", "🧑‍🏫"),
            ("日頭", "☀️"),
        ] {
            assert!(INDEX[&("word", word)].contains(&symbol));
        }
        assert!(!INDEX[&("word", "月")].contains(&"🈷️"));
        assert!(suggestions("tingbin", InputMode::Poj, 7, &[]).is_empty());
    }

    #[test]
    fn expressive_keywords_are_reachable() {
        for (code, symbol) in [
            ("paithok", "🥺"),
            ("kamtong", "🥹"),
            ("pehbak", "🙄"),
            ("kooi", "😇"),
            ("hotshio", "🤣"),
            ("lihai", "🤩"),
            ("aisim", "🤍"),
        ] {
            let picks = suggestions(code, InputMode::Tl, code.len() as u32, &[]);
            assert!(picks.iter().any(|c| c.display_text == symbol), "{code}");
        }
        let picks = suggestions("hochhio", InputMode::Poj, 7, &[]);
        assert_eq!(picks[0].display_text, "🤣");
        assert!(!INDEX.contains_key(&("word", "台灣")));
        assert!(!INDEX.contains_key(&("word", "臺灣")));
    }

    #[test]
    fn text_arrows_and_pairs_are_single_candidates() {
        for (raw, mode, expected) in [
            ("tsinnthau", InputMode::Tl, "↑"),
            ("chìⁿ-thâu", InputMode::Poj, "↗︎"),
            ("ㄐㆪㄊㄠ", InputMode::Tps, "↗︎"),
            ("tuasia", InputMode::Tl, "⇧"),
            ("toasia", InputMode::Poj, "⇧"),
            ("ㄉㄨㄚㄒㄧㄚ", InputMode::Tps, "⇧"),
            ("kuat-hō", InputMode::Tl, "（）"),
            ("koatho", InputMode::Poj, "（）"),
            ("ㄍㄨㄚㆵㄏㄛ", InputMode::Tps, "（）"),
            ("inho", InputMode::Tl, "「」"),
            ("soohak", InputMode::Tl, "∞"),
        ] {
            let end = raw.len() as u32;
            let picks = suggestions(raw, mode, end, &[]);
            assert!(
                picks.iter().any(|p| p.display_text == expected
                    && p.hanji.as_deref() == Some(expected)
                    && p.consumed_span_end == end),
                "{raw}: {expected}"
            );
        }
        let cells = vec![Cell {
            display_text: "箭頭".into(),
            hanji: Some("箭頭".into()),
            roman: "tsìnn-thâu".into(),
            consumed_span_end: 9,
            ..Default::default()
        }];
        let picks = suggestions("tsinnthau", InputMode::Tl, 9, &cells);
        assert_eq!(picks.len(), 8);
        assert_eq!(insert(cells, picks)[0].display_text, "箭頭");
        assert!(suggestions("kuatho", InputMode::English, 6, &[]).is_empty());
    }

    #[test]
    fn match_and_preserve_ids() {
        for (raw, mode) in [
            ("huannhi", InputMode::Tl),
            ("hoaⁿ-hí", InputMode::Poj),
            ("tingbin", InputMode::Tl),
            ("tengbin", InputMode::Poj),
            ("khatahtshia", InputMode::Tl),
            ("khatahchhia", InputMode::Poj),
            ("siannmih", InputMode::Tl),
            ("hó", InputMode::Tl),
            ("ㄏㄛˋ", InputMode::Tps),
        ] {
            let picks = suggestions(raw, mode, raw.len() as u32, &[]);
            assert!(!picks.is_empty(), "{raw}");
            assert!(picks
                .iter()
                .all(|p| p.roman.is_empty() && p.consumed_span_end == raw.len() as u32));
        }
        let mut list: Vec<_> = (0..30)
            .map(|i| Cell {
                display_text: i.to_string(),
                ..Default::default()
            })
            .collect();
        list[0] = Cell {
            display_text: "好".into(),
            roman: "hó".into(),
            hanji: Some("好".into()),
            consumed_span_end: 3,
            ..Default::default()
        };
        list[1].display_text = "👍".into();
        let extras = suggestions("ho2", InputMode::Tl, 3, &list);
        assert!(!extras.is_empty());
        assert!(!extras.iter().any(|c| c.display_text == "👍"));
        let reordered = insert(list.clone(), extras);
        assert_eq!(
            reordered
                .into_iter()
                .filter(|c| c.cell_script == 0)
                .collect::<Vec<_>>(),
            list
        );
        assert!(suggestions("ho2", InputMode::Tl, 3, &[]).is_empty());
        assert!(suggestions("foo", InputMode::Tl, 3, &list).is_empty());
        assert_eq!(key("o͘-ⁿ"), "oonn");
    }
}
