//! GoodTaigi flicks. Slot zero is a tap, then clockwise from east.
//! Relative coordinates keep device pixels out of the decoder. Host document text stays out too, but
//! for the end of it that ↻ repeats (`repeat_committed`).
mod layers;
use crate::case_transform::{
    apply_nasal_marker_case, raise_case, LetterCase, NasalMarkerCaseMode, NASAL_UPPER,
};
use protos::engine::{
    GoodTaigiResult as Output, GoodTaigiStroke as Stroke, LetterCase as ProtoCase,
};

/// How long a finger rests on the center of a key before its hold acts, in milliseconds. The vowels
/// and the keys with a second bank (tones, 斷, punctuation) keep the pace of the GoodTaigi web
/// version. The hosts' hold timers (`GoodTaigiGrid`) draw the layer just after.
fn hold_ms(key: i32) -> i32 {
    match key {
        7 | 8 | 11..=13 => 190,
        16..=18 => 260,
        _ => 300,
    }
}

/// How long an initial rests before it opens `ng`, in milliseconds: on the center of its key, and on a
/// slot the finger has flicked to. Both are the pace of the GoodTaigi web version; the hosts draw the
/// change just after, as for `hold_ms`.
const NG_PAUSE_CENTER_MS: i32 = 185;
const NG_PAUSE_FLICKED_MS: i32 = 120;
/// How long a flicked `ng` rests at its landing before a second touch there adds `h`, in milliseconds,
/// the pace of the GoodTaigi web version. For `m` it is `NG_PAUSE_FLICKED_MS`.
const NG_REST_MS: i32 = 155;

const QUICK: [&str; 18] = [
    "斷候選",
    "lâi",
    "mài",
    "bô",
    "bē",
    "khì",
    "hó",
    "tio̍h",
    "beh",
    "↻",
    "lán",
    "bián",
    "guá",
    "sái",
    "gún",
    "--lah",
    "lí",
    "kám",
];
const MARKS: [&str; 18] = [
    "-", "!", "、", ",", "/", ".", "⋯", "?", "~", ":", "《》", ">", "「」", "<", "〈〉", "@",
    "（）", "&",
];
const DIR: [(i32, i32); 9] = [
    (0, 0),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];
type Row<'a> = [&'a str; 9];

fn quick(s: &Stroke, layer: usize) -> Row<'_> {
    std::array::from_fn(|i| {
        let n = layer * 9 + i;
        s.shortcuts.get(n).map_or(QUICK[n], String::as_str)
    })
}
/// `raw` without the tone of its last syllable.
fn untoned(raw: &str) -> &str {
    raw.trim_end_matches(|c: char| c.is_ascii_digit() || crate::tps::is_tps_tone_mark(c))
}
fn checked(raw: &str) -> bool {
    let r = untoned(raw);
    r.ends_with(['p', 't', 'k', 'h', 'ㆴ', 'ㆵ', 'ㆶ', 'ㆷ', 'ㆻ'])
        && !["ph", "th", "kh", "ch", "sh"]
            .iter()
            .any(|v| r.ends_with(v))
}
fn marks(s: &Stroke, layer: usize) -> Row<'_> {
    std::array::from_fn(|i| {
        let n = layer * 9 + i;
        if s.mode == "tps" && s.marks.is_empty() && matches!(n, 0 | 3) {
            return if n == 0 { "，" } else { "—" };
        }
        sized(
            s.hanji || s.mode == "tps",
            s.marks.get(n).map_or(MARKS[n], String::as_str),
        )
    })
}
/// A punctuation mark in the keyboard's punctuation width; other text unchanged.
fn sized(is_full_width: bool, value: &str) -> &str {
    match (is_full_width, value) {
        (true, "/") => "／",
        (false, "／") => "/",
        (true, "...") => "⋯",
        (false, "⋯") => "...",
        (true, "@") => "＠",
        (false, "＠") => "@",
        (true, "&") => "＆",
        (false, "＆") => "&",
        (true, ">") => "＞",
        (false, "＞") => ">",
        (true, "<") => "＜",
        (false, "＜") => "<",
        (true, "()") => "（）",
        (false, "（）") => "()",
        (true, "””") => "《》",
        (false, "《》") => "””",
        (true, "’’") => "〈〉",
        (false, "〈〉") => "’’",
        (true, "\"\"") => "「」",
        (false, "「」") => "\"\"",
        (true, "!") => "！",
        (true, "?") => "？",
        (true, ".") => "。",
        (true, ",") => "，",
        (true, ":") => "：",
        (true, ";") => "；",
        (true, "(") => "（",
        (true, ")") => "）",
        (true, "~") => "～",
        (false, "！") => "!",
        (false, "？") => "?",
        (false, "。") => ".",
        (false, "，") => ",",
        (false, "：") => ":",
        (false, "；") => ";",
        (false, "（") => "(",
        (false, "）") => ")",
        (false, "～") => "~",
        _ => value,
    }
}

fn row(s: &Stroke, key: i32) -> Row<'_> {
    let mut r = base_row(s, key);
    let poj = s.mode == "poj";
    if key == if poj { 11 } else { 8 } {
        if s.keep_en {
            if poj {
                r[6] = "oai";
            }
            r[8] = "en";
        }
        if s.hide_triples {
            for slot in &mut r {
                if matches!(*slot, "uai" | "oai" | "iau") {
                    *slot = "";
                }
            }
        }
    }
    if s.mode == "tps" {
        let d = s.dialect;
        match key {
            0 => return ["ABC", "", "", "", "", "", "", "", ""],
            1 => return ["p", "", "ㆬ", "m", "", "b", "ㆴ", "ph", ""],
            2 => return ["t", "", "ㄣ", "n", "", "l", "ㆵ", "th", ""],
            3 => return ["k", "h", "ㆭ", "ㄫ", "ㄥ", "g", "ㆻ", "kh", "ㆷ"],
            5 => return ["ts", "s", "", "", "", "j", "", "tsh", ""],
            6 => return ["ㄐ", "ㄒ", "", "", "", "ㆢ", "", "ㄑ", ""],
            10 if s.digits => return ["1", "4", "5", "6", "7", "8", "9", "2", "3"],
            10 => return ["123", "", "", "", "", "", "", "", ""],
            8 => {
                r[6] = "";
                r[7] = "";
            }
            11 => {
                r[2] = if d { "ere" } else { "" };
            }
            12 => {
                r[3] = "";
            }
            13 if d => r[3] = "ir",
            _ => {}
        }
    }
    if s.direct_nn {
        match (poj, key) {
            (_, 7) => r[7] = "ann",
            (false, 8) if r[7].is_empty() => r[7] = "enn",
            (false, 12) if r[3].is_empty() => r[3] = "inn",
            (false, 11) if r[3].is_empty() => r[3] = "onn",
            (true, 8) if r[7].is_empty() => r[7] = "inn",
            (true, 11) if r[3].is_empty() => r[3] = "enn",
            (true, 12) if r[3].is_empty() => r[3] = "onn",
            _ => {}
        }
    }
    if s.direct_m && matches!(r[0], "a" | "i" | "o") {
        let slot = if poj { 8 } else { 6 };
        if r[slot].is_empty() {
            r[slot] = match r[0] {
                "a" => "am",
                "i" => "im",
                _ => "om",
            };
        }
    }
    if s.direct_ng {
        match (poj, key) {
            (_, 7) => r[4] = "ang",
            (false, 12) => r[4] = "ing",
            (false, 11) => {
                r[4] = "ong";
                r[8] = "";
            }
            (true, 11) => {
                r[2] = r[4];
                r[4] = "eng";
            }
            (true, 12) => r[4] = "ong",
            _ => {}
        }
    }
    r
}

fn space_label(s: &Stroke) -> &'static str {
    if s.raw.is_empty() {
        "␣"
    } else {
        "⇥"
    }
}

fn base_row(s: &Stroke, key: i32) -> Row<'_> {
    let poj = s.mode == "poj";
    let d = s.dialect;
    let mut r = [""; 9];
    match key {
        0 if s.letters => return ["r", "q", "y", "w", "z", "f", "v", "d", "c"],
        0 => r[0] = "ABC",
        1 => return ["p", "", "", "m", "", "b", "", "ph", ""],
        2 => return ["t", "n", "", "nn", "", "l", "", "th", ""],
        3 => return ["k", "h", "", "ng", "", "g", "", "kh", ""],
        4 => r[0] = "⌫",
        5 if s.digits => return ["1", "4", "5", "6", "7", "8", "9", "2", "3"],
        5 => r[0] = "123",
        6 => {
            return [
                if poj { "ch" } else { "ts" },
                "s",
                "",
                "",
                "",
                "j",
                "",
                if poj { "chh" } else { "tsh" },
                "",
            ];
        }
        7 if poj => return ["a", "ai", "au", "", "", "", "an", "", ""],
        8 if poj => {
            return [
                "i",
                if d { "ioo" } else { "" },
                "",
                "iu",
                "io",
                "ia",
                "in",
                if d { "ir" } else { "" },
                if d { "ior" } else { "" },
            ];
        }
        11 if poj => {
            return [
                "e",
                "iau",
                "",
                if d { "er" } else { "" },
                if d { "ere" } else { "" },
                if d { "ee" } else { "" },
                "ian",
                "",
                "oai",
            ];
        }
        12 if poj => {
            return [
                "o",
                "oo",
                "",
                if d { "or" } else { "" },
                "",
                "oe",
                "",
                "oa",
                "",
            ];
        }
        13 if poj => return ["u", "", "", "", "", "", "un", "ui", ""],
        7 => return ["a", "", "au", "ai", "", "", "", "", "an"],
        8 => {
            return [
                "e",
                if d { "ee" } else { "" },
                "",
                "iau",
                "uai",
                "",
                if d { "ere" } else { "" },
                if d { "er" } else { "" },
                "ian",
            ];
        }
        9 => r[0] = if s.hanji { "漢" } else { "lô" },
        10 => r[0] = "⇧",
        11 => return ["o", "", "", if d { "or" } else { "" }, "", "", "", "oo", ""],
        12 => {
            return [
                "i",
                "iu",
                if d { "ior" } else { "" },
                if d { "ir" } else { "" },
                "",
                "io",
                if d { "ioo" } else { "" },
                "ia",
                "in",
            ];
        }
        13 => return ["u", "", "", "", "", "ui", "ua", "ue", "un"],
        14 => r[0] = space_label(s),
        15 => r[0] = "☺",
        16 => return layers::tones(s, checked(&s.raw), false),
        17 => return quick(s, 0),
        18 => return marks(s, 0),
        19 => {
            r[0] = "↵";
            r[7] = "⤴"
        }
        _ => {}
    };
    r
}
// A downward turn replaces the pending n, never a bare initial or nasalization.
fn nasal_stem(base: &str) -> Option<&str> {
    base.strip_suffix('n')
        .filter(|v| matches!(*v, "a" | "e" | "i" | "u" | "ia" | "ua" | "oa" | "ir"))
}
// The TL e shortcut may be spelled ian, but only the ng turn keeps the converted stem.
// A real ia + n reached from i still allows both iann and iam.
fn coda_stem<'a>(base: &'a str, tail: &str, e_shortcut: bool) -> Option<&'a str> {
    if e_shortcut && tail == "nn" {
        Some("e")
    } else {
        nasal_stem(base)
    }
}

fn tails<'a>(s: &Stroke, base: &str) -> Option<Row<'a>> {
    if base == "m" {
        return Some(["h", "", "ng", "h", "", "-á", "", "", ""]);
    }
    let valid = match base {
        "i" if s.mode == "poj" => "h nn n m p t",
        "e" if s.mode == "poj" => "h nn ng n k",
        "a" | "i" | "ia" => "h nn ng n m p t k",
        "e" => "h nn ng n",
        "o" => "h nn ng m p k",
        "u" => "h n t",
        "ua" | "oa" => "h nn ng n t k",
        "io" => "h nn ng k",
        "iu" | "ai" | "au" | "ui" | "ue" | "oe" | "iau" | "uai" | "oai" => "h nn",
        "ir" => "h p t k m n ng",
        "er" => "h k m",
        "ioo" => return None,
        "oo" | "ere" | "or" | "ior" | "ee" | "ng" | "nn" => "h",
        _ => match nasal_stem(base) {
            Some(stem) => {
                let allowed = tails(s, stem)?;
                return Some(std::array::from_fn(|i| {
                    if matches!(i, 0 | 1) {
                        ""
                    } else {
                        allowed[i]
                    }
                }));
            }

            None if ["m", "ng", "nn"].iter().any(|v| base.ends_with(v)) => "h",
            None => return None,
        },
    };
    Some(["h", "n", "ng", "nn", "m", "-á", "p", "t", "k"].map(|t| {
        if t == "-á" || valid.split_whitespace().any(|v| v == t) {
            t
        } else {
            ""
        }
    }))
}
fn nearest(row: Row<'_>, x: i32, y: i32) -> usize {
    if x * x + y * y < 18 * 18 {
        return 0;
    }
    (1..9)
        .filter(|&i| !row[i].is_empty())
        .max_by_key(|&i| {
            let (a, b) = DIR[i];
            (x * a + y * b) * if a * b == 0 { 100 } else { 71 }
        })
        .unwrap_or(0)
}
// Shortcuts are stored as readings, but the preedit takes keystrokes.
fn shortcut(s: &Stroke, t: &str) -> String {
    match (s.mode.as_str(), t) {
        ("tps", "n") => "ㄣ".into(),
        ("tps", _) if t.chars().any(crate::tps::is_tps_char) => t.into(),
        ("tps", _) => crate::tps::tps_num_from_tl(t),
        ("poj", _) => crate::external_lookup::digit_tone_form(
            &crate::display_rewrite::tl_display_to_poj_display(t),
        )
        .replace("--", if s.poj_dot { "·" } else { "--" }),
        _ => crate::external_lookup::digit_tone_form(t),
    }
}

fn repeat_last(s: &Stroke) -> String {
    use std::sync::LazyLock;
    static LAST: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
    r"(?i)(?:tsh|chh|ts|ch|ph|kh|th|ng|[pbmtlnkgjsh])?(?:[aeiou͘]+(?:r[aeiou]*)?(?:ng|nn|ⁿ|[mn])?[hptk]?|(?:ng|m)h?)[1-9]?$"
    ).expect("fixed syllable pattern")
    });
    if s.mode == "tps" {
        let last = s.raw.rsplit(['-', ' ']).next().unwrap_or_default();
        if last.is_empty() {
            return String::new();
        }
        return format!("-{last}");
    }
    LAST.find(&s.raw)
        .map_or_else(String::new, |m| format!("-{}", m.as_str()))
}

/// The romanization that ends right at the caret, with the hyphen that joins its repetition; empty
/// after Hanji, Bopomofo, a space or a mark. The host commits it as it is.
fn repeat_committed(s: &Stroke) -> String {
    let is_romanization = |c: char| {
        matches!(c, 'a'..='z' | 'A'..='Z' | 'ⁿ' | '\u{300}'..='\u{36F}')
            || c == NASAL_UPPER
            || c.is_alphabetic() && matches!(c, '\u{C0}'..='\u{24F}' | '\u{1E00}'..='\u{1EFF}')
    };
    let head = s.committed.trim_end_matches(is_romanization);
    match &s.committed[head.len()..] {
        "" => String::new(),
        last => format!("-{last}"),
    }
}

fn encode(s: &Stroke, t: &str) -> String {
    if s.mode == "tps" && t.ends_with("--e5") {
        return format!("{}--ㆤˊ", encode(s, t.trim_end_matches("--e5")));
    }
    if let ("tps", Some((head, tail))) = (s.mode.as_str(), t.split_once("--")) {
        return format!("{}--{}", encode(s, head), encode(s, tail));
    }
    if let ("tps", Some(d)) = (
        s.mode.as_str(),
        t.chars()
            .last()
            .filter(|c| c.is_ascii_digit() && t.len() > 1 && !t.contains('-')),
    ) {
        return format!(
            "{}{}",
            encode(s, &t[..t.len() - 1]),
            encode(s, &d.to_string())
        );
    }
    if let ("tps", Some((head, tail))) = (s.mode.as_str(), t.split_once('-')) {
        return format!(
            "{}-{}",
            encode(s, head),
            match tail {
                "a2" | "á" => "ㄚˋ",
                "e5" | "ê" => "ㆤˊ",
                _ => tail,
            }
        );
    }
    if s.mode == "poj" {
        return t
            .replace("oo", "o͘")
            .replace("nn", "ⁿ")
            .replace("--", if s.poj_dot { "·" } else { "--" });
    }
    if s.mode != "tps" {
        return t.to_owned();
    }
    match t {
        "o" => "ㆦ",
        "oo" => "ㄛ",
        "ioo" => "ㄧㆦ",
        "ir" => "ㆨ",
        "or" | "er" => "ㄜ",
        "ere" => "ㄜㆤ",
        "ior" => "ㄧㄜ",
        "ee" => "ㄝ",
        "p" => "ㄅ",
        "ph" => "ㄆ",
        "b" => "ㆠ",
        "m" => "ㄇ",
        "t" => "ㄉ",
        "th" => "ㄊ",
        "n" => "ㄋ",
        "l" => "ㄌ",
        "k" => "ㄍ",
        "kh" => "ㄎ",
        "g" => "ㆣ",
        "ng" => "ㆭ",
        "h" => "ㄏ",
        "ts" => "ㄗ",
        "tsh" => "ㄘ",
        "s" => "ㄙ",
        "j" => "ㆡ",
        "nn" => "ㆩ",
        "1" => "",
        "2" => "ˋ",
        "3" => "˪",
        "4" => "",
        "mh" => "ㆬㆷ",
        "ngh" => "ㆭㆷ",
        "nnh" => "ㆩㆷ",
        _ if t.ends_with("ng") && !t.starts_with(['a', 'e', 'i', 'o', 'u']) => {
            return format!("{}ㆭ", encode(s, &t[..t.len() - 2]));
        }
        "5" => "ˊ",
        "7" => "˫",
        "8" => "˙",
        "6" => "ˇ",
        "9" => "ˆ",
        _ if t.starts_with(['a', 'e', 'i', 'o', 'u']) => {
            return crate::tps::to_zhuyin(
                &format!("{t}{}", if checked(t) { 4 } else { 1 }),
                false,
                true,
            )
            .trim_end()
            .to_owned();
        }
        _ => t,
    }
    .to_owned()
}
/// Whether the action is a key's own function. It types nothing to preview, so no bubble shows, as
/// on the other layouts. The upward flick on Return (`direct`) is a choice and keeps its preview.
fn is_function(action: &str) -> bool {
    matches!(
        action,
        "abc"
            | "numbers"
            | "delete"
            | "translate"
            | "shift"
            | "emoji"
            | "enter"
            | "space"
            | "next"
            | "cursor"
            | "choose"
    )
}

fn legend(s: &Stroke, key: i32, t: &str) -> String {
    if key == 17 && t == "斷候選" {
        return "斷".into();
    }
    if key == 16 {
        return layers::label(s, t);
    }
    if key == 17 && !t.is_empty() && t != "↻" {
        if s.mode == "tps" {
            return shortcut(s, t);
        }
        if s.mode == "poj" {
            return crate::display_rewrite::tl_display_to_poj_display(t)
                .replace("--", if s.poj_dot { "·" } else { "--" });
        }
    }
    if s.mode == "tps" {
        match (key, t) {
            (10, _) => return t.into(),
            (17, "n") => return "ㄣ".into(),
            (9, "lô") => return "ㄗ".into(),
            // The number-page key, not three tone digits.
            (5, "123") => return t.into(),
            (16 | 18, _) => return t.into(),
            _ => {}
        }
    }
    encode(s, t)
}

// Require three ordered landings, including the return to the starting cell.
// Once closed, the remaining samples describe a coda relative to that cell.
fn triangle(s: &Stroke) -> Option<(&'static str, usize)> {
    if !s.triangle || !s.previous.is_empty() {
        return None;
    }
    let (word, corners) = match (s.mode == "poj", s.key) {
        (false, 12) => ("iau", [(0, -100), (100, 0), (0, 0)]),
        (false, 13) => ("uai", [(-100, -100), (-100, 0), (0, 0)]),
        (true, 8) => ("iau", [(-100, 0), (0, 100), (0, 0)]),
        (true, 12) => ("oai", [(0, -100), (100, -100), (0, 0)]),
        _ => return None,
    };
    // A pause at a corner gives control back to the regular coda path.
    let mut mark = None;
    let mut path = s
        .path
        .as_chunks::<3>()
        .0
        .iter()
        .take(512)
        .take_while(|p| {
            if let Some((x, y, t)) = mark {
                if p[2].saturating_sub(t) >= 125 {
                    return false;
                }
                if p[0].abs_diff(x).max(p[1].abs_diff(y)) <= 12 {
                    return true;
                }
            }
            mark = Some((p[0], p[1], p[2]));
            true
        })
        .enumerate();
    let mut end = 0;
    for (x, y) in corners {
        end = path
            .find(|(_, p)| p[0].abs_diff(x) <= 40 && p[1].abs_diff(y) <= 40)?
            .0
            + 1;
    }
    Some((word, end))
}

// Coordinates are percentages of a key. Require a hooked stem or an
// enclosed loop, with both axes moving, before taking over an ordinary flick.
fn drawn(s: &Stroke) -> Option<(&'static str, usize)> {
    if !s.rime_gestures || s.mode == "tps" || !s.previous.is_empty() {
        return None;
    }
    let key = base_row(s, s.key)[0];
    if !matches!(key, "i" | "o" | "e") {
        return None;
    }
    let path = s.path.as_chunks::<3>().0;
    let mut origin = (0, 0);
    let mut low = (0, 0);
    let mut via = false;
    let mut hook = None;
    let mut right = (0, 0);
    let mut top = None;
    let mut left = 0;
    let mut foot = None;
    for (i, p) in path.iter().take(512).enumerate() {
        let (x, y) = (p[0].clamp(-800, 800), p[1].clamp(-800, 800));
        if key == "i"
            && !via
            && hook.is_none()
            && (x + 100).abs() < 42
            && (y - if s.mode == "poj" { 100 } else { 0 }).abs() < 47
        {
            via = true;
            origin = (x, y);
            low = (0, 0);
            right = (0, 0);
            continue;
        }
        let (u, v) = (x - origin.0, y - origin.1);
        if u.abs().max(v.abs()) > 85 {
            if key == "i" && !via && hook.is_none() && x < 0 {
                continue;
            }
            break;
        }
        if hook.is_none() {
            if v > low.1 {
                low = (u, v);
            }
            if low.1 >= 10
                && low.1 - v >= 10
                && u - low.0 >= 7
                && u >= 8
                && low.0 >= -13
                && low.0 * 3 < low.1 * 4
            {
                if key != "e" {
                    return Some((
                        if via {
                            "ior"
                        } else if key == "i" {
                            "ir"
                        } else {
                            "or"
                        },
                        i + 1,
                    ));
                }
                hook = Some(("er", i + 1));
                right = (u, v);
                top = None;
                foot = None;
                continue;
            }
        }
        if key != "e" && !via {
            continue;
        }
        if top.is_none() {
            if u > right.0 {
                right = (u, v);
            }
            if right.0 >= 8 && right.0 - u >= 4 && right.1 - v >= 3 {
                top = Some(v);
                left = u;
            }
        }
        if let Some(peak) = top {
            left = left.min(u);
            top = Some(peak.min(v));
            if right.0 - left >= 10
                && v - peak >= 10
                && v >= right.1 - 2
                && foot.is_none_or(|(_, fy)| v > fy + 3)
            {
                foot = Some((u, v));
            }
            if let Some((fx, fy)) = foot {
                if u - left >= 9 && u - fx >= 2 && v <= fy + 3 {
                    return Some((
                        if via {
                            "ioo"
                        } else if hook.is_some() {
                            "ere"
                        } else {
                            "ee"
                        },
                        i + 1,
                    ));
                }
            }
        }
    }
    hook
}

fn trace(s: &Stroke, out: &mut Output) -> String {
    let keys = row(s, s.key);
    let mut base = String::new();
    let mut anchor = (0, 0);
    let mut last = 0;
    let mut prev = (0i32, 0i32);
    // When the finger came to the center; `None` while it is away. A roll inside is no departure.
    let mut centered_since = Some(0);
    let mut held = false;
    // The slot an initial rests on, open for `ng`, and where it rests.
    let mut paused: Option<(usize, i32, i32)> = None;
    let mut peak = None;
    let mut left_center = false;
    let mut keep_stop = false;
    // The finger points where the base has no final.
    let mut is_astray = false;
    let mut slot = 0;
    let mut candidate = String::new();
    let mut layer = false;
    if tails(s, &s.previous).is_some() {
        base.clone_from(&s.previous);
        layer = true;
    }
    let mut corner = None;
    let mut last_coda = None;
    let mut e_shortcut = false;
    let coda_row = |word: &str, shortcut: bool| {
        let mut options = tails(s, word)?;
        if shortcut {
            options[4] = ""; // No em. Leave this sector empty, including on the wheel.
        }
        Some(options)
    };
    let mut skip = 0;
    if let Some((word, end)) = triangle(s).or_else(|| drawn(s)) {
        if !matches!(word, "iau" | "uai" | "oai") {
            let p = &s.path[(end - 1) * 3..];
            anchor = (p[0], p[1]);
            last_coda = Some((word.into(), 0, false));
        }
        base = word.into();
        candidate.clone_from(&base);
        layer = true;
        skip = end;
    }
    // Retain the release even when a long contact fills the sample budget.
    let samples = s.path.as_chunks::<3>().0;
    let end = samples.len().saturating_sub(1);
    for p in samples[..end.min(511)]
        .iter()
        .chain(samples.get(end))
        .skip(skip)
    {
        let (x, y) = (p[0].clamp(-800, 800), p[1].clamp(-800, 800));
        let time = p[2].clamp(0, 60000);
        if let Some((cx, cy)) = corner {
            let release = samples[end];
            return layers::ring(
                s,
                out,
                &candidate,
                checked(&candidate),
                release[0].clamp(-800, 800) - cx,
                release[1].clamp(-800, 800) - cy,
            );
        }

        // A bent stroke selects the aspirate even if there was no dwell.
        // Measure the diagonal from the turning point, not the starting key.
        if !layer && matches!(s.key, 1..=3 | 6) {
            if paused.is_none()
                && y <= -28
                && x.abs() * 5 <= -y * 4
                && peak.is_none_or(|(_, py)| y < py)
            {
                peak = Some((x, y));
                paused = None;
            }
            if let Some((a, b)) = peak {
                let (dx, dy) = (x - a, y - b);
                if dx > 26 && dy > 29 && dx * 4 < dy * 9 && dy * 4 < dx * 9 {
                    base = format!("{}ng", keys[7]);
                    candidate.clone_from(&base);
                    anchor = (x.max(a + 83), y.max(b + 83));
                    layer = true;
                    paused = None;
                    continue;
                }
                if dx < -36 || dy > 68 || dx > 85 {
                    peak = None;
                }
            }
        }
        let pause_ms = if slot == 0 {
            NG_PAUSE_CENTER_MS
        } else {
            NG_PAUSE_FLICKED_MS
        };
        let opens_pause = match paused {
            None => true,
            // The initial right of a rested center rests in turn, clear of the center's own turn to ng.
            Some((0, a, _)) => slot == 1 && prev.0 - a > 48,
            Some(_) => false,
        };
        if time - last >= pause_ms
            && opens_pause
            && !layer
            && matches!(s.key, 1..=3 | 6)
            && "p ph m t th n k kh ts tsh s h ch chh"
                .split_whitespace()
                .any(|v| v == keys[slot])
        {
            paused = Some((slot, prev.0, prev.1));
        }
        if !layer
            && centered_since.is_some_and(|since| time - since >= hold_ms(s.key))
            && tails(s, keys[0]).is_some()
        {
            held = true;
            layer = true;
            base = keys[0].into();
        }
        centered_since = if x.abs().max(y.abs()) < 18 {
            centered_since.or(Some(time))
        } else {
            None
        };
        if layer
            && base == "m"
            && !held
            && s.previous.is_empty()
            && time - last >= NG_PAUSE_FLICKED_MS
        {
            held = true;
            anchor = prev;
        }
        if (x - prev.0).abs() > 13 || (y - prev.1).abs() > 13 {
            last = time;
            prev = (x, y);
        }
        if let Some((rested, a, b)) = paused {
            let initial = keys[rested];
            if initial == "m" {
                held = true;
                anchor = (a, b);
                base = initial.into();
                layer = true;
                paused = None;
            } else if y - b > 52
                && (if initial == "h" {
                    (x - a).abs() < 46
                } else {
                    x - a > 48 && (x - a) * 10 < (y - b) * 21 && (y - b) * 10 < (x - a) * 21
                })
            {
                base = format!("{initial}ng");
                candidate.clone_from(&base);
                anchor = (x, y);
                layer = true;
                paused = None;
                continue;
            }
        }
        if let Some((rested, a, b)) = paused {
            let (dx, dy) = (x - a, y - b);
            // From the center, a flick up or left is one as soon as it leaves the center.
            let (left, up) = if rested == 0 { (-18, -18) } else { (-36, -42) };
            if (up..=150).contains(&dy)
                && (left..=156).contains(&dx)
                && (dy <= 72 || dx >= 20 || keys[rested] == "h")
            {
                // A rest on the center does not take the flick to the right away.
                if rested == 0 && !keys[1].is_empty() && dx > dy.abs() && nearest(keys, dx, dy) == 1
                {
                    slot = 1;
                }
                candidate = keys[slot].into();
                continue;
            }
            paused = None;
        }
        if !layer {
            let j = nearest(keys, x, y);
            if j != 0 || slot == 0 {
                slot = j
            }
            candidate = keys[slot].to_string();
            if slot != 0 && tails(s, &candidate).is_some() {
                let (dx, dy) = DIR[slot];
                if (dx == 0 || x * dx >= 65) && (dy == 0 || y * dy >= 65) {
                    // A continuous downward sweep crosses the upper edge of
                    // the next key before reaching the intended m landing.
                    anchor = (dx * 100, dy * 100);
                    e_shortcut = s.mode != "poj"
                        && keys[0] == "e"
                        && slot == 8
                        && matches!(candidate.as_str(), "ian" | "en");
                    base.clone_from(&candidate);
                    layer = true;
                }
            }
            if !layer {
                continue;
            }
        }
        // A long diagonal may overshoot the key. Measure the turn from its tip.
        if e_shortcut && x >= anchor.0 && y <= anchor.1 {
            anchor = (x, y);
        }
        let (u, v) = (x - anchor.0, y - anchor.1);
        let distance = u.abs().max(v.abs());
        candidate.clone_from(&base);
        last_coda = Some((base.clone(), 0, e_shortcut));
        is_astray = false;
        if distance
            < if held && base == "m" || skip == 0 && anchor == (0, 0) {
                18
            } else {
                56
            }
        {
            continue;
        }
        if base == "m" && u > 0 && v > 0 && u * 10 < v * 24 && v * 10 < u * 24 {
            candidate.push_str("ng");
            base.clone_from(&candidate);
            anchor = (x, y);
            last_coda = Some((base.clone(), 0, e_shortcut));
            continue;
        }
        if base == "m" && !(u < 0 && v.abs() < -u) && v <= u.abs() {
            is_astray = true;
            continue;
        }
        if matches!(base.as_str(), "m" | "ng" | "nn") && v > u.abs() {
            candidate.push('h');
            continue;
        }
        let Some(options) = coda_row(&base, e_shortcut) else {
            continue;
        };
        // Find the direction first: a turn toward one without a final adds nothing, rather than the
        // final of a neighbor.
        let j = nearest(["x"; 9], u, v);
        if j == 0 {
            continue;
        }
        // The second contact owns its coda until lift. Only the first
        // departure from the centre decides between -á and h-á.
        if !left_center {
            left_center = true;
            keep_stop = base == s.previous && options[0] == "h" && time >= 85;
        }
        if options[j].is_empty() {
            is_astray = true;
            continue;
        }
        if keep_stop && j == 5 {
            candidate.push('h');
        }
        if j == 5 {
            let cx = anchor.0 - 100;
            if distance >= 70 {
                corner = Some((cx, anchor.1));
            }
            if corner.is_none() {
                candidate.push_str("-á");
            }
            continue;
        }
        last_coda = Some((base.clone(), j, e_shortcut));
        if let Some(stem) = coda_stem(&base, options[j], e_shortcut) {
            candidate.clear();
            candidate.push_str(stem);
        }
        candidate.push_str(options[j]);
        if candidate == "en" && !s.keep_en {
            candidate = "ian".into()
        }
        if distance >= 80 && tails(s, &candidate).is_some() {
            anchor = (x, y);
            e_shortcut = false;
            base.clone_from(&candidate);
            if nasal_stem(&base).is_some() {
                last_coda = Some((base.clone(), 0, e_shortcut));
            }
        }
    }
    if corner.is_some() || candidate.ends_with("-á") {
        let base = candidate.trim_end_matches("-á");
        return layers::ring(s, out, base, checked(base), 0, 0);
    }
    if let Some((rested, _, _)) = paused {
        // The other flicks still work from the center, so the wheel goes on showing them.
        let hints = if rested == 0 { keys } else { [""; 9] };
        layers::display(out, s, s.key, hints, if rested == 0 { slot } else { 0 });
        out.labels[if keys[rested] == "h" { 3 } else { 2 }] = cased_tail(s, encode(s, "ng"));
    }
    if let Some((word, slot, e_shortcut)) = last_coda {
        if let Some(options) = coda_row(&word, e_shortcut) {
            layers::coda(out, s, &word, options, slot, e_shortcut)
        }
    }
    if !held
        && !is_astray
        && !s.previous.is_empty()
        && candidate == s.previous
        && tails(s, &base).is_some_and(|t| t[0] == "h")
    {
        candidate.push('h')
    }
    candidate
}
// A short hold before leaving the center selects the second bank.
// Return the untouched suffix so the host can insert a boundary through
// MoveCaret + AppendHyphen without restarting composition or losing nailed words.
fn split_candidate(s: &Stroke, out: &mut Output) {
    out.action = "split".into();
    out.preview = "斷".into();
    let tail = s.raw.rsplit(['-', ' ', '·']).next().unwrap_or_default();
    let valid = |word: &str| match s.mode.as_str() {
        "tps" => crate::is_valid_syllable(&crate::tps_to_tl(word)),
        "poj" => crate::canonicalize_poj_syllable(word).is_some(),
        _ => crate::is_valid_syllable(word),
    };
    let is_shortcut = s.key == 17;
    if is_shortcut {
        out.endpoint = "@again".into();
    }
    for (at, c) in tail.char_indices().skip(1).take(16) {
        // A tone, or the dot of POJ o͘, stays with the letter before it.
        if c.is_ascii_digit()
            || c == '\u{358}'
            || crate::tps::is_tps_tone_mark(c)
            || !valid(&tail[..at])
        {
            continue;
        }
        let rest = &tail[at..];
        if s.mode != "tps"
            && !rest
                .to_ascii_lowercase()
                .contains(['a', 'e', 'i', 'o', 'u', 'm'])
            && !rest.to_ascii_lowercase().contains("ng")
        {
            continue;
        }
        out.tokens.push(rest.into());
        if is_shortcut {
            // A quick second press uses the pre-split text, regardless of its length.
            out.endpoint = "@quick".into();
        }
        return;
    }
}

/// Whether `t` is a nasal initial flicked without a rest at its landing: the next touch there starts a
/// vowel (`ng`, then `e` right below), rather than adding a final. A rest makes `m` and `ng` syllables
/// of their own, `nn` never is one.
fn is_quick_nasal(s: &Stroke, t: &str) -> bool {
    let rest_ms = match t {
        _ if tails(s, &s.previous).is_some() => return false,
        "m" => NG_PAUSE_FLICKED_MS,
        "ng" => NG_REST_MS,
        "nn" => return true,
        _ => return false,
    };
    let path = s.path.as_chunks::<3>().0;
    let Some(&[x, y, _]) = path.last() else {
        return true;
    };
    // The longest rest at the landing, so that a roll of the finger as it lifts does not end it.
    let mut rested_from: Option<&[i32; 3]> = None;
    !path
        .iter()
        .filter(|p| p[0].abs_diff(x).max(p[1].abs_diff(y)) <= 40)
        .any(|p| match rested_from {
            Some(from) if p[0].abs_diff(from[0]).max(p[1].abs_diff(from[1])) <= 13 => {
                p[2] - from[2] >= rest_ms
            }
            _ => {
                rested_from = Some(p);
                false
            }
        })
}

fn held_center(s: &Stroke) -> bool {
    s.path
        .as_chunks::<3>()
        .0
        .iter()
        .find(|p| p[0].unsigned_abs().max(p[1].unsigned_abs()) >= if s.key == 14 { 16 } else { 18 })
        .or_else(|| s.path.as_chunks::<3>().0.last())
        .is_some_and(|p| p[2] >= hold_ms(s.key))
}

/// What the space key does: candidates are chosen from a hold, the caret follows a slide.
fn space_action(s: &Stroke, elapsed: i32) -> &'static str {
    let slid = || {
        s.path
            .as_chunks::<3>()
            .0
            .iter()
            .any(|p| p[0].unsigned_abs() >= 16 && p[0].unsigned_abs() > p[1].unsigned_abs())
    };
    match s.raw.is_empty() {
        false if held_center(s) => "choose",
        _ if elapsed > 340 || slid() => "cursor",
        true => "space",
        false => "next",
    }
}

fn replaces_first_tap(s: &Stroke) -> bool {
    s.previous == "@quick"
}

/// The shortcut bank a stroke reads: the second one after a hold or a double tap.
fn shortcut_bank(s: &Stroke) -> Row<'_> {
    let is_second = replaces_first_tap(s) || s.previous == "@again" || held_center(s);
    quick(s, usize::from(is_second))
}

// After reaching a shortcut, measure the suffix from that landing. A
// separate touch at the landing uses the same path relative to (0, 0).
fn quick_turn(s: &Stroke, out: &mut Output, previous: Option<&str>) -> bool {
    let q = shortcut_bank(s);
    let path = s.path.as_chunks::<3>().0;
    let Some(end) = path.last() else { return false };
    let mut target = previous.map(|v| (v, 0, 0));
    let mut left = false;
    for p in path.iter().take(512) {
        let x = p[0].clamp(-800, 800);
        let y = p[1].clamp(-800, 800);
        if let Some((_, cx, cy)) = target {
            if x - cx <= -65 && (y - cy).abs() < 42 {
                left = true;
                break;
            }
        } else {
            let j = nearest(q, x, y);
            let (a, b) = DIR[j];
            if j != 0 && (x - a * 100).abs() < 36 && (y - b * 100).abs() < 36 {
                target = Some((q[j], a * 100, b * 100));
            }
        }
    }
    let Some((word, cx, cy)) = target else {
        return false;
    };
    let x = end[0].clamp(-800, 800) - cx;
    let y = end[1].clamp(-800, 800) - cy;
    let threshold = if previous.is_some() { 20 } else { 50 };
    let mut token = shortcut(s, word);
    let mut shown = legend(s, 17, word);
    if left || (x <= -threshold && x.abs() > y.abs()) {
        let suffix = layers::ring(
            s,
            out,
            "",
            checked(&token),
            if left { x + 100 } else { 0 },
            if left { y } else { 0 },
        );
        // A tone from the wheel takes the place of the shortcut's own.
        if s.tone_ring && matches!(suffix.as_bytes(), [b'1'..=b'9']) {
            token.truncate(untoned(&token).len());
            shown.clone_from(&token);
        }
        token.push_str(&encode(s, &suffix.replace("-á", "-a2")));
        if s.tone_ring && s.mode == "tps" {
            shown.push_str(&layers::toned(s, &suffix));
        } else {
            shown.push_str(&suffix);
        }
    } else if x >= threshold && x > y.abs() {
        shown.push('n');
        if s.mode == "tps" {
            token = shortcut(s, &format!("{word}n"));
        } else {
            let pos = token.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            token.insert(pos, 'n');
        }
    } else if y <= -threshold && -y > x.abs() {
        out.literal = " ".into();
    } else {
        return false;
    }
    out.preview = shown + &out.literal;
    out.replace = previous.is_some() || replaces_first_tap(s);
    if !token.is_empty() {
        out.tokens.push(token)
    }
    true
}

/// `text` as the Shift state types it at the start of a word: one Shift raises its first letter.
fn cased(s: &Stroke, text: String) -> String {
    let case = match s.letter_case() {
        ProtoCase::CapsLocked => LetterCase::CapsLocked,
        ProtoCase::Uppercased => LetterCase::Uppercased,
        ProtoCase::Lowercased | ProtoCase::Unspecified => return text,
    };
    let raised = raise_case(&text, case);
    // A marker follows the letter before it, or the Shift state when it is a label of its own (§53).
    if !s.force_lowercase_nasal_marker && raised.chars().eq([NASAL_UPPER]) {
        return raised;
    }
    let mode = if s.force_lowercase_nasal_marker {
        NasalMarkerCaseMode::AlwaysLowercase
    } else {
        NasalMarkerCaseMode::FollowPreviousLetter
    };
    apply_nasal_marker_case(&raised, mode).into_owned()
}

/// `text` as the Shift state types it after other letters: one Shift is spent by then.
fn cased_tail(s: &Stroke, text: String) -> String {
    if s.letter_case() == ProtoCase::CapsLocked {
        cased(s, text)
    } else {
        text
    }
}

pub(super) fn resolve(s: &Stroke) -> Output {
    let mut out = decode(s);
    // A mark is typed as previewed, and a literal suffix is committed as it is.
    if out.action.is_empty() {
        let end = out.preview.len()
            - if out.preview.ends_with(&out.literal) {
                out.literal.len()
            } else {
                0
            };
        let literal = out.preview.split_off(end);
        out.preview = cased(s, std::mem::take(&mut out.preview)) + &literal;
    }
    out
}

fn decode(s: &Stroke) -> Output {
    // The endpoint is an opaque value passed back by the host.
    // A prompt outward stroke after a glide can start another syllable.
    let mut contact;
    let s = if let Some(base) = s.previous.strip_prefix("@swipe:") {
        let depart = s.path.as_chunks::<3>().0.iter().take(512).find(|p| {
            p[0].unsigned_abs().max(p[1].unsigned_abs()) >= if s.key == 14 { 16 } else { 18 }
        });
        contact = s.clone();
        contact.previous = if depart.is_some_and(|p| p[2] < 85) {
            String::new()
        } else {
            base.into()
        };
        &contact
    } else {
        s
    };
    let mut out = Output::default();
    if s.key == -1 {
        out.defaults = QUICK.into_iter().chain(MARKS).map(str::to_string).collect();
        for bank in [layers::OPEN, layers::STOP, layers::RING] {
            out.defaults.extend(bank.map(str::to_owned));
            if bank != layers::RING {
                out.defaults.extend((0..9).map(|_| String::new()));
            }
        }
        for k in 0..20 {
            out.labels
                .extend(row(s, k).map(|t| cased(s, legend(s, k, t))))
        }
        return out;
    }
    let Some(p) = s.path.as_chunks::<3>().0.last() else {
        return out;
    };
    let (x, y) = (p[0].clamp(-800, 800), p[1].clamp(-800, 800));
    let keys = row(s, s.key);
    let j = nearest(keys, x, y);
    let tap = x.abs().max(y.abs()) < 18;
    layers::display(&mut out, s, s.key, keys, j);
    let mut t = keys[j].to_owned();
    let repeat = tap && s.previous == "@double";
    if let Some(word) = s.previous.strip_prefix("@q:") {
        if quick_turn(s, &mut out, Some(word)) {
            return out;
        }
    }
    if s.previous == "@h"
        && s.path
            .as_chunks::<3>()
            .0
            .iter()
            .any(|p| p[0] <= -20 && p[1].unsigned_abs() < p[0].unsigned_abs())
    {
        t = layers::ring(s, &mut out, "", true, (x + 100).min(0), y);
    } else if tails(s, &s.previous).is_some() {
        t = trace(s, &mut out);
        out.replace = true;
    } else {
        let action = match s.key {
            0 if !s.letters || s.mode == "tps" => "abc",
            0 if held_center(s) && tap => "abc",
            0 if repeat => {
                t = "x".into();
                out.replace = true;
                ""
            }
            4 => "delete",
            5 if s.mode == "tps" => "",
            5 | 10 if (s.key == 5 || s.mode == "tps") && (!s.digits || held_center(s) && tap) => {
                "numbers"
            }
            5 | 10 if repeat && (s.key == 5 || s.mode == "tps") => {
                t = "0".into();
                ""
            }
            5 => "",
            9 => "translate",
            10 if s.mode == "tps" => "",
            10 => "shift",
            14 => space_action(s, p[2]),
            15 => "emoji",
            16 => {
                layers::tone(s, &mut out, x, y, held_center(s));
                return out;
            }
            17 => {
                let q = shortcut_bank(s);
                layers::display(&mut out, s, 17, q, nearest(q, x, y));
                out.replace = replaces_first_tap(s);
                if quick_turn(s, &mut out, None) {
                    return out;
                }
                t = q[nearest(q, x, y)].into();
                if t == "斷候選" {
                    split_candidate(s, &mut out);
                    return out;
                }
                if t == "↻" || t == "重拍" {
                    "repeat"
                } else {
                    ""
                }
            }
            18 => {
                let bank = marks(s, 1);
                if tap && s.previous == "@mark" && keys[0] == "-" && !held_center(s) {
                    t = "--".into();
                } else if (held_center(s) || s.previous == "@mark")
                    && bank.iter().any(|v| !v.is_empty())
                {
                    layers::display(&mut out, s, 18, bank, nearest(bank, x, y));
                    t = bank[nearest(bank, x, y)].into();
                }
                if matches!(t.as_str(), "-" | "--" | "") {
                    ""
                } else {
                    "punctuation"
                }
            }
            19 if y < -22 => "direct",
            19 => "enter",
            1..=3 | 6..=8 | 11..=13 => {
                t = trace(s, &mut out);
                ""
            }
            _ => "",
        };
        out.action = action.into()
    }
    if s.key == (if s.mode == "tps" { 10 } else { 5 })
        && s.digits
        && out.action.is_empty()
        && !out.replace
        && t.chars().all(|c| c.is_ascii_digit())
    {
        out.endpoint = if tap && !repeat {
            "@double".into()
        } else {
            String::new()
        };
        out.preview = t.clone();
        out.literal = t;
        return out;
    }
    if out.action.is_empty() && !t.is_empty() {
        out.endpoint = if out.replace
            && t.strip_suffix('h') == Some(s.previous.as_str())
            && !s.previous.is_empty()
        {
            "@h".into()
        } else if t.ends_with("-á") || !out.literal.is_empty() {
            String::new()
        } else if s.key == 17 && !tap && !t.starts_with("@q:") {
            format!("@q:{t}")
        } else if s.key == 17 && tap && !out.replace {
            "@quick".into()
        } else if ((s.key == 5 && s.mode != "tps") || s.key == 0) && tap && !out.replace {
            "@double".into()
        } else if tails(s, &t).is_some() && !is_quick_nasal(s, &t) {
            if !tap && s.previous.is_empty() && matches!(s.key, 7 | 8 | 11..=13) {
                format!("@swipe:{t}")
            } else {
                t.clone()
            }
        } else {
            String::new()
        };
        let token = if s.key == 17 && (!out.replace || replaces_first_tap(s)) && s.previous != "@h"
        {
            shortcut(s, &t)
        } else {
            encode(s, &t.replace("-á", "-a2").replace("-ê", "-e5"))
        };
        // Keep a separately tapped coda as its own undo group. Recompose only
        // when the spelling changes (e+n -> ian, TPS fused vowels).
        let mut commit = token.as_str();
        if out.replace && tails(s, &s.previous).is_some() {
            if let Some(rest) = token.strip_prefix(&encode(s, &s.previous)) {
                out.replace = false;
                commit = rest;
            }
        }
        if !commit.is_empty() {
            out.tokens.push(commit.into())
        }
    }
    let mut repeated = String::new();
    if out.action == "repeat" {
        if s.raw.is_empty() {
            repeated = repeat_committed(s);
        } else {
            let last = repeat_last(s);
            if !last.is_empty() {
                out.tokens.push(last)
            }
        }
    }
    if out.tokens.is_empty() && out.action.is_empty() {
        out.replace = false;
    }
    if !is_function(&out.action) {
        out.preview = if s.tone_ring && s.mode == "tps" && !matches!(s.key, 16..=18) {
            if matches!(t.as_bytes(), [b'1'..=b'9']) {
                // A pick after a tapped h has no letter to carry its mark: as the wheel shows it.
                layers::label(s, &t)
            } else {
                layers::toned(s, &t)
            }
        } else {
            legend(s, s.key, &t)
        };
        out.preview.push_str(&out.literal);
    }
    // The bubble keeps the key's ↻, as it does while composing.
    if !repeated.is_empty() {
        out.literal = repeated;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_function_key_has_no_preview() {
        let tap = |key, y| {
            resolve(&Stroke {
                key,
                mode: "tl".into(),
                path: vec![0, y, 60],
                ..Default::default()
            })
        };
        for key in [0, 4, 5, 9, 10, 14, 15, 19] {
            let out = tap(key, 0);
            assert_eq!(out.preview, "", "key {key} {}", out.action);
            assert_ne!(out.action, "");
        }
        let out = tap(19, -60);
        assert_eq!((out.action.as_str(), out.preview.as_str()), ("direct", "⤴"));
        assert!(!tap(1, 0).preview.is_empty());
    }

    #[test]
    fn upward_shortcut_inserts_a_separate_word_unless_customized() {
        let mut s = Stroke {
            key: 7,
            previous: "a".into(),
            path: vec![0, 0, 0, -80, 0, 105, -100, 0, 150, -100, -90, 220],
            ..Default::default()
        };
        for mode in ["tl", "poj", "tps"] {
            s.mode = mode.into();
            let result = resolve(&s);
            assert_eq!(result.literal, " teh");
            assert_eq!(result.picked, 7);
        }
        s.ring = layers::RING.map(str::to_owned).to_vec();
        s.ring[7] = " ".into();
        assert_eq!(resolve(&s).literal, " ");
    }

    #[test]
    fn native_options_and_follow_through() {
        let mut s = Stroke {
            key: 16,
            path: vec![0, 0, 0, 100, 0, 50, 0, 100, 110],
            ..Default::default()
        };
        assert_eq!(resolve(&s).tokens, ["--be7"]);
        s.path = vec![0, 100, 50];
        assert_eq!(resolve(&s).tokens, ["6"]);
        s.raw = "ah".into();
        assert_eq!(resolve(&s).tokens, ["8"]);
        s.tones = vec![String::new(); 36];
        s.tones[27] = "@42".into();
        s.path = vec![0, 0, 350];
        assert_eq!(resolve(&s).literal, "42");
        s.tones.clear();
        s.key = 5;
        s.digits = true;
        s.path = vec![0, 0, 5];
        assert_eq!(resolve(&s).literal, "1");
        s.previous = "@double".into();
        assert_eq!(resolve(&s).literal, "0");
        s.previous.clear();
        s.path = vec![0, -95, 52];
        assert_eq!(resolve(&s).literal, "2");
        s.key = 7;
        s.previous = "a".into();
        s.path = vec![0, 0, 0, -80, 0, 105, -100, 0, 150, -15, 0, 220];
        assert_eq!(resolve(&s).literal, " ê");
        s.ring = layers::RING.map(str::to_owned).to_vec();
        s.ring[1] = "  x ".into();
        assert_eq!(resolve(&s).literal, "  x ");
        s.tone_ring = true;
        s.path = vec![0, 0, 0, -80, 0, 125, -100, 95, 230];
        assert_eq!(resolve(&s).tokens, ["h8"]);
        s.tone_ring = false;
        s.mode = "poj".into();
        assert_eq!(resolve(&s).tokens, ["h--a2"]);
        s.poj_dot = true;
        assert_eq!(resolve(&s).tokens, ["h·a2"]);
    }

    #[test]
    fn sustained_endpoint_keeps_h_and_can_turn_left() {
        for mode in ["tl", "poj", "tps"] {
            for (key, base) in [(7, "a"), (if mode == "poj" { 8 } else { 12 }, "ui")] {
                let mut s = Stroke {
                    key,
                    mode: mode.into(),
                    previous: base.into(),
                    path: vec![0, 0, 0, 2, -3, 5000],
                    ..Default::default()
                };
                let held = resolve(&s);
                assert_eq!(held.preview, encode(&s, &format!("{base}h")));
                s.path.extend([-86, 2, 5100]);
                let turn = resolve(&s);
                assert_eq!(turn.preview, encode(&s, &format!("{base}h-á")));
                assert_eq!(turn.tokens, [if mode == "tps" { "ㆷ-ㄚˋ" } else { "h-a2" }]);
                assert!(!turn.replace);
            }
        }
        assert_eq!(flick(7, &[0, 0, 0, -85, 0, 60], "a").preview, "a-á");
        assert_eq!(flick(7, &[0, 0, 0, 0, -90, 300], "a").preview, "at");
        let tap = flick(7, &[0, 0, 0], "a");
        let suffix = flick(7, &[-90, 0, 55], &tap.endpoint);
        assert_eq!(suffix.tokens, ["-a2"]);
        assert!(!suffix.replace);
    }

    #[test]
    fn endpoint_flick_and_late_turn() {
        let ui = flick(13, &[-95, 0, 60], "");
        assert_eq!(ui.tokens, ["ui"]);
        let next = flick(12, &[0, 0, 0, 0, -100, 55], &ui.endpoint);
        assert_eq!(next.tokens, ["ia"]);
        assert!(!next.replace);
        let mut long = vec![0, 0, 0];
        for ms in 1..600 {
            long.extend([1, -2, ms * 10]);
        }
        long.extend([-90, 0, 6100]);
        assert_eq!(flick(12, &long, &ui.endpoint).tokens, ["h-a2"]);
        assert_eq!(flick(12, &[0, 0, 550], &ui.endpoint).tokens, ["h"]);
        assert_eq!(flick(14, &[-50, 0, 50, 0, 0, 80], "").action, "cursor");
        let mut s = Stroke {
            key: 12,
            triangle: true,
            path: vec![0, 0, 0, 0, -100, 60, 100, 0, 130, 0, 0, 300],
            ..Default::default()
        };
        assert_eq!(resolve(&s).preview, "iang-á");
        s.path[11] = 195;
        assert_eq!(resolve(&s).preview, "iau");
    }

    #[test]
    fn held_initial_wheel() {
        for (key, initial) in [(1, "ph"), (2, "th"), (3, "kh"), (6, "tsh")] {
            let held = flick(key, &[0, 0, 0, 0, -80, 50, 0, -80, 200], "");
            assert_eq!(held.preview, initial);
            assert_eq!(held.labels[2], "ng");
            assert_eq!(held.picked, 0);
            assert_eq!(
                flick(key, &[0, 0, 0, 0, -80, 50, 0, -80, 200, 85, 0, 260], "").preview,
                format!("{initial}ng")
            );
        }
        let across = [0, 0, 0, 0, 40, 35, 0, 68, 58, 0, 98, 88, 0, 98, 230];
        assert_eq!(flick(1, &across, "").preview, "m");
        assert_eq!(
            flick(1, &[&across[..], &[35, 132, 270]].concat(), "").preview,
            "mng"
        );
        let held = flick(1, &[0, 40, 50, 0, 40, 200], "");
        assert_eq!(held.labels[2], "ng");
        assert_eq!(held.labels[3], "h");
        assert_eq!(held.labels[5], "-á");
        for (x, y, word) in [(40, 80, "mng"), (0, 90, "mh"), (-60, 40, "m-á")] {
            assert_eq!(
                flick(1, &[0, 40, 50, 0, 40, 200, x, y, 300], "").preview,
                word
            );
        }
        assert_eq!(flick(3, &[90, 0, 40, 90, 0, 200], "").labels[3], "ng");
        assert_eq!(
            flick(3, &[90, 0, 40, 90, 0, 200, 90, 90, 300], "").preview,
            "hng"
        );
        assert_eq!(flick(3, &[0, 0, 200], "").labels[2], "ng");
    }

    #[test]
    fn a_rested_initial_still_flicks_right() {
        for (key, center, right) in [(2, "t", "n"), (3, "k", "h"), (6, "ts", "s")] {
            for rest in [0, 100, 150, 200, 600] {
                let path = [0, 0, 0, 1, 0, rest, 60, 5, rest + 20, 95, 5, rest + 40];
                let out = flick(key, &path, "");
                assert_eq!((out.preview.as_str(), out.picked), (right, 1), "{rest}");
                // ng stays down and to the right of a rest.
                let path = [0, 0, 0, 1, 0, rest, 50, 50, rest + 20, 90, 90, rest + 40];
                let turned = flick(key, &path, "").preview;
                assert_eq!(turned == format!("{center}ng"), rest >= 200, "{rest}");
            }
        }
        // A roll that is not to the right keeps the center; key 6 has no slot below to claim it.
        for (x, y) in [(1, 20), (3, 25), (10, 45), (30, 35)] {
            assert_eq!(flick(6, &[0, 0, 0, 1, 0, 250, x, y, 280], "").preview, "ts");
        }
        for (x, y, word) in [(0, -30, "kh"), (-30, 0, "g"), (30, 0, "h")] {
            assert_eq!(flick(3, &[0, 0, 0, 1, 0, 250, x, y, 280], "").preview, word);
        }
        // Resting on the right in turn opens ng below it.
        let path = [0, 0, 0, 1, 0, 300, 95, 0, 330, 95, 0, 460];
        let rested = flick(3, &path, "");
        assert_eq!(
            (rested.preview.as_str(), rested.labels[3].as_str()),
            ("h", "ng")
        );
        assert_eq!(
            flick(3, &[&path[..], &[95, 90, 490]].concat(), "").preview,
            "hng"
        );
    }

    #[test]
    fn ng_opens_after_the_pause() {
        let label = |path: &[i32]| flick(3, path, "").labels[2].clone();
        assert_eq!(label(&[0, 0, 0, 0, 0, NG_PAUSE_CENTER_MS - 1]), "");
        assert_eq!(label(&[0, 0, 0, 0, 0, NG_PAUSE_CENTER_MS]), "ng");
        let flicked = |ms| label(&[0, 0, 0, 0, -90, 40, 0, -90, 40 + ms]);
        assert_eq!(flicked(NG_PAUSE_FLICKED_MS - 1), "");
        assert_eq!(flicked(NG_PAUSE_FLICKED_MS), "ng");
        // The other directions stay on the wheel.
        let held = flick(3, &[0, 0, 200], "");
        assert_eq!(
            (held.labels[1].as_str(), held.labels[7].as_str()),
            ("h", "kh")
        );
    }
    #[test]
    fn aspirate_corner_without_dwell() {
        for (key, onset) in [(1, "ph"), (2, "th"), (3, "kh"), (6, "tsh")] {
            for path in [&[0, -40, 45, 36, 0, 90], &[0, -90, 40, 92, 0, 180]] {
                assert_eq!(flick(key, path, "").preview, format!("{onset}ng"));
            }
            assert_eq!(flick(key, &[0, -90, 50], "").preview, onset);
            assert_ne!(
                flick(key, &[0, -90, 40, 0, 0, 60], "").preview,
                format!("{onset}ng")
            );
        }
    }
    use super::*;
    fn flick(key: i32, path: &[i32], previous: &str) -> Output {
        resolve(&Stroke {
            key,
            path: path.to_vec(),
            previous: previous.into(),
            ..Default::default()
        })
    }
    #[test]
    fn a_nasal_initial_takes_a_second_touch_only_after_a_rest() {
        let endpoint = |key, rest: i32| {
            flick(key, &[0, 0, 0, 0, 50, 40, 0, 95, 80, 0, 96, 80 + rest], "").endpoint
        };
        // p, t and k flicked down: m, nn and ng, over the keys ts, a and e.
        for (key, quick, rested) in [(1, 100, 130), (3, 140, 170)] {
            assert_eq!(endpoint(key, quick), "");
            assert_ne!(endpoint(key, rested), "");
        }
        assert_eq!(endpoint(2, 400), "");
        // A roll of the finger as it lifts keeps the rest; a rest before the flick is none.
        let rolled = [0, 0, 0, 0, 50, 40, 0, 95, 80, 0, 95, 380, 0, 110, 390];
        assert_eq!(flick(1, &rolled, "").endpoint, "m");
        assert_eq!(flick(1, &[0, 0, 0, 0, 0, 170, 0, 95, 250], "").endpoint, "");
        // An `h` typed by its own tap is no syllable the flick goes on from.
        assert_eq!(flick(3, &[0, 0, 0, 0, 95, 80], "@h").endpoint, "");
        // A vowel keeps its second touch, and so does a nasal final.
        assert_eq!(flick(7, &[0, 0, 0, 0, 0, 40], "").endpoint, "a");
        assert_eq!(flick(7, &[0, 0, 0, 0, 90, 90], "a").endpoint, "ann");
    }
    #[test]
    fn a_turn_toward_a_direction_without_a_final_adds_nothing() {
        // `tails`: u takes h n t; ai, iu and oo no plain nasal or stop. None has a final where these end.
        let from_center = |x, y| flick(13, &[0, 0, 0, 0, 0, 230, x, y, 300], "");
        for (x, y) in [(100, 100), (0, 100), (-100, 100), (-100, -100), (100, -100)] {
            let out = from_center(x, y);
            assert_eq!(
                (out.tokens, out.literal),
                (vec!["u".to_owned()], String::new())
            );
        }
        for (key, path, word) in [
            (7, [0, 100, 90, -100, 0, 180], "ai"),
            (12, [100, 0, 90, 200, 0, 180], "iu"),
            (11, [0, -100, 90, 100, -100, 180], "oo"),
        ] {
            let out = flick(key, &path, "");
            assert_eq!(
                (out.tokens, out.literal),
                (vec![word.to_owned()], String::new())
            );
        }
        // The finals of u stay where they are.
        for (x, y, word) in [(100, 0, "un"), (0, -100, "ut"), (-100, 0, "u-a2")] {
            assert_eq!(from_center(x, y).tokens, [word]);
        }
        // Crossing a direction without a final does not lose the one after it.
        let crossing = flick(13, &[0, 0, 0, 0, 0, 230, 100, -100, 300, 100, 0, 360], "");
        assert_eq!(crossing.tokens, ["un"]);
    }
    #[test]
    fn a_second_touch_toward_a_direction_without_a_final_types_nothing() {
        let out = flick(13, &[0, 0, 0, 0, 90, 90], "u");
        assert!(out.tokens.is_empty() && !out.replace, "{:?}", out.tokens);
        for (x, y) in [(90, 0), (0, -90)] {
            assert!(flick(11, &[0, 0, 0, x, y, 90], "m").tokens.is_empty());
        }
        assert_eq!(flick(13, &[0, 0, 40], "u").tokens, ["h"]);
        assert_eq!(flick(11, &[0, 0, 40], "m").tokens, ["h"]);
        // Back on the center it is a tap again.
        assert_eq!(
            flick(13, &[0, 0, 0, 0, 90, 60, 0, 0, 120], "u").tokens,
            ["h"]
        );
    }
    #[test]
    fn replace_pending_n_in_one_stroke() {
        for (dx, word) in [(-100, "am"), (0, "ann"), (100, "ang")] {
            let out = flick(7, &[100, -100, 60, 100 + dx, 0, 115], "");
            assert_eq!(out.tokens, [word]);
        }
        assert_eq!(
            flick(12, &[0, -100, 60, 100, -100, 120, 100, 0, 180], "").tokens,
            ["iann"]
        );
        assert_eq!(
            flick(13, &[-100, -100, 60, 0, -100, 120, 100, 0, 180], "").tokens,
            ["uang"]
        );
        assert_eq!(flick(7, &[100, -100, 60], "").labels[3], "nn");
        assert_eq!(
            flick(12, &[0, -100, 60, 0, 0, 120, 0, 100, 180], "").tokens,
            ["iann"]
        );
    }

    #[test]
    fn neutral_shortcut_preserves_the_poj_preference() {
        let mut s = Stroke {
            mode: "poj".into(),
            poj_dot: true,
            ..Default::default()
        };
        assert_eq!(shortcut(&s, "--lah"), "·lah");
        assert_eq!(legend(&s, 17, "--lah"), "·lah");
        s.poj_dot = false;
        assert_eq!(shortcut(&s, "--lah"), "--lah");
    }
    #[test]
    fn tps_digits_are_literal_and_separate_from_tones() {
        let mut s = Stroke {
            mode: "tps".into(),
            digits: true,
            letters: true,
            key: 10,
            path: vec![0, 0, 30],
            ..Default::default()
        };
        assert_eq!(resolve(&s).literal, "1");
        s.previous = "@double".into();
        assert_eq!(resolve(&s).literal, "0");
        s.previous.clear();
        s.key = 5;
        assert_eq!(resolve(&s).tokens, ["ㄗ"]);
        s.key = 6;
        assert_eq!(resolve(&s).tokens, ["ㄐ"]);
        s.key = 18;
        assert_eq!(resolve(&s).preview, "，");
        s.key = 11;
        assert_eq!(resolve(&s).tokens, ["ㆦ"]);
        s.path = vec![0, -95, 40];
        assert_eq!(resolve(&s).tokens, ["ㄛ"]);
    }
    #[test]
    fn nasal_and_checked_turns() {
        for (x, word) in [(-100, "ap"), (0, "at"), (100, "ak")] {
            assert_eq!(
                flick(7, &[100, -100, 40, 100 + x, -200, 80], "").tokens,
                [word]
            );
        }
        for (mode, k, nn, m) in [("tl", 12, 3, 6), ("poj", 8, 7, 8)] {
            let s = Stroke {
                mode: mode.into(),
                direct_nn: true,
                direct_m: true,
                ..Default::default()
            };
            assert_eq!(row(&s, k)[nn], "inn");
            assert_eq!(row(&s, k)[m], "im");
        }
    }
    #[test]
    fn loop_and_hook_paths_are_script_specific() {
        let loop_path = [20, 0, 10, 5, -18, 20, -10, 4, 30, 12, 5, 40];
        let hook = [0, 20, 10, 20, -2, 20];
        for (key, path, expected) in [
            (8, loop_path.to_vec(), "ee"),
            (
                8,
                [
                    hook.as_slice(),
                    &[27, -2, 25, 14, -20, 30, 2, 4, 40, 23, 5, 50],
                ]
                .concat(),
                "ere",
            ),
            (8, [hook.as_slice(), &[120, -102, 40]].concat(), "erk"),
            (12, vec![-100, 0, 10, -100, 25, 20, -80, -2, 30], "ior"),
            (
                12,
                vec![
                    -100, 0, 10, -80, 0, 20, -95, -18, 30, -110, 4, 40, -88, 5, 50,
                ],
                "ioo",
            ),
        ] {
            let mut s = Stroke {
                key,
                path,
                rime_gestures: true,
                ..Default::default()
            };
            assert_eq!(resolve(&s).tokens, [expected]);
            s.mode = "tps".into();
            assert_eq!(drawn(&s), None);
        }
    }
    #[test]
    fn rime_drawings() {
        for speed in [10, 45] {
            for (k, word) in [(12, "ir"), (11, "or"), (8, "er")] {
                let s = Stroke {
                    key: k,
                    rime_gestures: true,
                    path: vec![0, 20, speed, 0, -22, 2 * speed, 27, -15, 3 * speed],
                    ..Default::default()
                };
                assert_eq!(resolve(&s).tokens, [word]);
            }
        }
    }
    #[test]
    fn i_flicks_reach_ioo_in_every_script() {
        for (mode, key, ioo, io) in [("tl", 12, 6, 5), ("tps", 12, 6, 5), ("poj", 8, 1, 4)] {
            for dialect in [false, true] {
                for direct_ng in [false, true] {
                    let s = Stroke {
                        mode: mode.into(),
                        dialect,
                        direct_ng,
                        ..Default::default()
                    };
                    let choices = row(&s, key);
                    assert_eq!(choices[ioo], if dialect { "ioo" } else { "" }, "{mode}");
                    assert_eq!(choices[io], "io", "{mode}");
                }
            }
        }
    }

    #[test]
    fn a_saved_mark_without_a_half_width_form_types_itself() {
        let mut s = Stroke {
            key: 18,
            path: vec![0, 0, 30],
            ..Default::default()
        };
        s.marks = vec![String::new(); 18];
        s.marks[0] = "、".into();
        for hanji in [false, true] {
            s.hanji = hanji;
            assert_eq!(resolve(&s).preview, "、");
        }
    }

    #[test]
    fn coda() {
        assert_eq!(flick(12, &[0, -110, 90], "").preview, "ia");
        assert_eq!(flick(12, &[0, -100, 90, 0, 0, 180], "").preview, "iann");
        assert_eq!(flick(7, &[0, 0, 0], "ia").preview, "iah");
        assert_eq!(flick(12, &[0, 0, 0], "iann").preview, "iannh");
        assert_eq!(flick(8, &[80, 0, 0], "e").preview, "ian");
        assert_eq!(flick(6, &[0, -100, 40, 100, 0, 100], "").preview, "tshng");
        assert_eq!(flick(3, &[0, 0, 110, 95, 95, 230], "").preview, "kng");
        assert_eq!(flick(12, &[0, 0, 350, 90, 85, 420], "").preview, "ing");
    }
    #[test]
    fn boundaries_and_candidate_gestures() {
        let mut s = Stroke {
            key: 17,
            path: vec![0, 0, 0],
            ..Default::default()
        };
        for mode in ["tl", "poj"] {
            s.mode = mode.into();
            for (word, rest) in [
                ("tithauhongenalai", "thauhongenalai"),
                ("ti-thauhongenalai", "uhongenalai"),
                ("hongenalai", "ngenalai"),
                ("li2ho2", "ho2"),
            ] {
                s.raw = word.into();
                let r = resolve(&s);
                assert_eq!(r.action, "split");
                assert_eq!(r.tokens, [rest], "{mode} {word}");
                assert_eq!(r.endpoint, "@quick");
            }
        }
        s.mode = "tps".into();
        s.raw = "ㄉㄧㄊㄠ".into();
        assert_eq!(resolve(&s).tokens, ["ㄊㄠ"]);
        s.mode = "tl".into();
        s.raw = "ting7-khok".into();
        assert_eq!(resolve(&s).endpoint, "@again");
        s.previous = "@again".into();
        assert_eq!(resolve(&s).tokens, ["-khok"]);
        assert!(!resolve(&s).replace);
        s.previous.clear();
        s.key = 14;
        assert_eq!(resolve(&s).action, "next");
        s.path.extend([-45, 0, 60, 0, 0, 510]);
        assert_eq!(resolve(&s).action, "cursor");
        s.path = vec![0, 0, 0, 0, 0, 355, -130, 100, 420];
        assert_eq!(resolve(&s).action, "choose");
        s.key = 16;
        s.tones = vec![String::new(); 36];
        s.tones[27] = "#lâi".into();
        s.path = vec![0, 0, 350];
        assert_eq!(resolve(&s).tokens, ["lai5"]);
    }
    #[test]
    fn a_split_keeps_the_dot_of_poj_oo_on_its_letter() {
        let split = resolve(&Stroke {
            key: 17,
            mode: "poj".into(),
            raw: "ho\u{358}lang".into(),
            path: vec![0, 0, 0],
            ..Default::default()
        });
        assert_eq!(
            (split.action.as_str(), split.tokens),
            ("split", vec!["lang".to_owned()])
        );
    }
    #[test]
    fn labels_and_preview_follow_shift() {
        let shift = |case: ProtoCase, mode: &str, key: i32, path: &[i32]| {
            let mut s = Stroke {
                key,
                mode: mode.into(),
                path: path.to_vec(),
                ..Default::default()
            };
            s.set_letter_case(case);
            resolve(&s)
        };
        // Each key's tap and its upward flick; key 6 is `ts` with `tsh` above, key 7 is `a`.
        let faces = |case, mode| {
            let labels = shift(case, mode, -1, &[]).labels;
            [6 * 9, 6 * 9 + 7, 7 * 9].map(|i| labels[i].clone())
        };
        assert_eq!(faces(ProtoCase::Unspecified, "tl"), ["ts", "tsh", "a"]);
        assert_eq!(faces(ProtoCase::Lowercased, "tl"), ["ts", "tsh", "a"]);
        assert_eq!(faces(ProtoCase::Uppercased, "tl"), ["Ts", "Tsh", "A"]);
        assert_eq!(faces(ProtoCase::CapsLocked, "tl"), ["TS", "TSH", "A"]);
        assert_eq!(
            faces(ProtoCase::CapsLocked, "tps"),
            faces(ProtoCase::Unspecified, "tps")
        );

        // The host cases the tokens as it types them.
        let flick = |case| shift(case, "tl", 6, &[0, 0, 0, 0, -60, 40]);
        assert_eq!(flick(ProtoCase::Uppercased).preview, "Tsh");
        assert_eq!(flick(ProtoCase::CapsLocked).preview, "TSH");
        assert_eq!(flick(ProtoCase::CapsLocked).tokens, ["tsh"]);

        // A final follows a letter that has spent the one Shift.
        let turn = |case| shift(case, "tl", 7, &[0, 0, 0, 0, 0, 350]);
        let plain = turn(ProtoCase::Unspecified).labels;
        assert!(plain.contains(&"t".to_owned()));
        assert_eq!(turn(ProtoCase::Uppercased).labels, plain);
        assert!(turn(ProtoCase::CapsLocked).labels.contains(&"T".to_owned()));

        // The nasal marker follows its letter, or stays small under the switch (§53).
        let nasal = |case, force| {
            let mut s = Stroke {
                key: 7,
                mode: "poj".into(),
                path: vec![0, 0, 0, 0, 0, 350, 0, 100, 420],
                force_lowercase_nasal_marker: force,
                ..Default::default()
            };
            s.set_letter_case(case);
            let out = resolve(&s);
            (out.preview.clone(), out.labels[out.picked as usize].clone())
        };
        let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(nasal(ProtoCase::Lowercased, false), pair("aⁿ", "ⁿ"));
        assert_eq!(nasal(ProtoCase::CapsLocked, false), pair("Aᴺ", "ᴺ"));
        assert_eq!(nasal(ProtoCase::CapsLocked, true), pair("Aⁿ", "ⁿ"));

        // A literal suffix is committed as it is, and the wheel shows it so.
        let literal = [
            0, 0, 0, 0, -100, 350, -100, -100, 410, -70, -100, 430, 0, -100, 470,
        ];
        let out = shift(ProtoCase::CapsLocked, "tl", 17, &literal);
        assert_eq!((out.preview.as_str(), out.literal.as_str()), ("LÍ ê", " ê"));
        assert_eq!(out.labels[out.picked as usize], "ê");
        assert!(out.labels.contains(&"--AH".to_owned()));
    }

    /// Touches the shortcut key twice in a row, as the hosts do: the second touch hands back the
    /// first one's endpoint and, after `@quick`, the spelling from before the first.
    fn double_tap(mode: &str, raw: &str, split: &str, second: &[i32]) -> Output {
        let mut s = Stroke {
            key: 17,
            mode: mode.into(),
            raw: raw.into(),
            path: vec![0, 0, 40],
            ..Default::default()
        };
        s.previous = resolve(&s).endpoint;
        if s.previous != "@quick" {
            s.raw = split.into();
        }
        s.path = second.to_vec();
        resolve(&s)
    }

    #[test]
    fn a_quick_double_tap_reaches_the_second_shortcuts() {
        for (mode, raw, split) in [
            ("tl", "", ""),
            ("tl", "k", "k"),
            ("tl", "khut", "khut"),
            ("tl", "tai", "ta-i"),
            ("tl", "tai-", "tai-"),
            ("tl", "tian", "ti-an"),
            ("poj", "chiah", "chi-ah"),
            ("tl", "tithauhong", "ti-thauhong"),
        ] {
            let out = double_tap(mode, raw, split, &[0, 0, 0, 0, -60, 40]);
            assert_eq!(out.tokens, ["li2"], "{mode} {raw}");
            // The first tap's hyphen goes with the replacement.
            assert_eq!(out.replace, raw != split, "{mode} {raw}");
        }
    }

    #[test]
    fn double_tap_repeats_only_the_final_syllable_of_a_long_word() {
        for (mode, raw, split, token) in [
            ("tl", "huetshiatsiam", "hu-etshiatsiam", "-tsiam"),
            ("tl", "huetshiatsiam7", "hu-etshiatsiam7", "-tsiam7"),
            ("tl", "hue-tshiatsiam", "hue-tshi-atsiam", "-tsiam"),
            ("poj", "hoechhiachiam", "ho-echhiachiam", "-chiam"),
            ("tl", "tithauhong", "ti-thauhong", "-hong"),
        ] {
            for path in [&[0, 0, 40][..], &[0, 0, 0, 20, 0, 20, 0, 0, 40]] {
                let out = double_tap(mode, raw, split, path);
                assert_eq!(out.action, "repeat", "{mode} {raw}");
                assert!(out.replace);
                assert_eq!(out.tokens, [token]);
            }
        }
        assert!(double_tap("tl", "tithauhong", "ti-thauhong", &[0, 0, 0, 15, 15, 40]).replace);
    }

    // A TPS buffer keeps Space as its syllable boundary.
    #[test]
    fn repeat_takes_the_tps_syllable_after_a_space() {
        let mut s = Stroke {
            key: 17,
            mode: "tps".into(),
            previous: "@quick".into(),
            path: vec![0, 0, 0],
            raw: "ㄉㄞˊ ㆣㄧˋ".into(),
            ..Default::default()
        };
        assert_eq!(resolve(&s).tokens, ["-ㆣㄧˋ"]);
        s.raw = "ㄉㄞˊ ".into();
        assert!(resolve(&s).tokens.is_empty());
    }

    #[test]
    fn repeat_takes_the_committed_romanization_only_with_nothing_composed() {
        let repeat = |raw: &str, committed: &str| {
            let out = resolve(&Stroke {
                key: 17,
                previous: if raw.is_empty() { "@again" } else { "@quick" }.into(),
                path: vec![0, 0, 0],
                raw: raw.into(),
                committed: committed.into(),
                ..Default::default()
            });
            assert_eq!(out.preview, "↻");
            (out.tokens, out.literal)
        };
        for (committed, literal) in [
            ("tâi", "-tâi"),
            ("tâi-uân", "-uân"),
            ("我 Tâi", "-Tâi"),
            ("漢lô", "-lô"),
            // A combining mark, the dot above right, a nasal mark and a precomposed ḿ.
            ("ta̍h", "-ta̍h"),
            ("ko͘", "-ko͘"),
            ("siaⁿ", "-siaⁿ"),
            ("SIAᴺ", "-SIAᴺ"),
            ("ḿ", "-ḿ"),
            ("台", ""),
            ("tâi ", ""),
            ("tâi。", ""),
            ("ㄉㄞˊ", ""),
            ("12", ""),
            ("", ""),
        ] {
            assert_eq!(repeat("", committed), (vec![], literal.to_owned()));
        }
        assert_eq!(
            repeat("lai5", "tâi"),
            (vec!["-lai5".to_owned()], String::new())
        );

        // A tone slot can hold ↻ as well; a word in the center is taken back by the second tap.
        let mut tones = vec![String::new(); 36];
        tones[1] = "#↻".into();
        let out = resolve(&Stroke {
            key: 16,
            path: vec![0, 0, 0, 100, 0, 60],
            tones,
            committed: "tâi".into(),
            ..Default::default()
        });
        assert_eq!((out.tokens, out.literal), (vec![], "-tâi".to_owned()));
        let second_tap = resolve(&Stroke {
            key: 17,
            previous: "@quick".into(),
            path: vec![0, 0, 0],
            committed: "tâi".into(),
            ..Default::default()
        });
        assert!(second_tap.replace);
        assert_eq!(second_tap.literal, "-tâi");
    }

    #[test]
    fn the_tone_wheel_replaces_a_shortcuts_tone() {
        // `QUICK`: lâi to the right, tio̍h above. The wheel opens to the left of the landing.
        let (lai, tioh) = ([100, 0, 60], [0, -100, 60]);
        for (mode, start, turn, typed) in [
            ("tl", lai, [0, 0], "lai1"),
            ("tl", lai, [0, 100], "lai6"),
            ("tl", tioh, [-100, -100], "tioh4"),
            ("tl", tioh, [-100, 0], "tioh8"),
            ("poj", lai, [0, 100], "lai6"),
            ("tps", lai, [0, 0], "ㄌㄞ"),
            ("tps", lai, [0, 100], "ㄌㄞˇ"),
            ("tps", tioh, [-100, -100], "ㄉㄧㄛㆷ"),
            ("tps", tioh, [-100, 0], "ㄉㄧㄛㆷ˙"),
        ] {
            let mut s = Stroke {
                key: 17,
                mode: mode.into(),
                tone_ring: true,
                path: vec![0, 0, 0],
                ..Default::default()
            };
            s.path.extend(start);
            // The landing on the wheel, then the slot below it or the wheel's center.
            s.path
                .extend([start[0] - 100, start[1], 150, turn[0], turn[1], 240]);
            assert_eq!(resolve(&s).tokens, [typed], "{mode}");
            let shown = match (mode, typed) {
                ("tps", "ㄉㄧㄛㆷ˙") => "ㄉㄧㄛㆷ\u{307}",
                _ => typed,
            };
            assert_eq!(resolve(&s).preview, shown);
        }
        // A second touch at the landing takes the word back; a word without a tone digit gains one.
        for (previous, turn, typed) in [
            ("@q:lâi", [-100, 0], "lai1"),
            ("@q:beh", [-100, 100], "beh8"),
        ] {
            let out = resolve(&Stroke {
                key: 17,
                previous: previous.into(),
                tone_ring: true,
                path: vec![0, 0, 0, -100, 0, 90, turn[0], turn[1], 180],
                ..Default::default()
            });
            assert_eq!((out.tokens, out.replace), (vec![typed.to_owned()], true));
        }
        // The neutral tone follows the word as it is.
        let neutral = resolve(&Stroke {
            key: 17,
            tone_ring: true,
            path: vec![0, 0, 0, 100, 0, 60, 0, 0, 150, 100, 0, 240],
            ..Default::default()
        });
        assert_eq!(neutral.tokens, ["lai5--"]);
    }
    #[test]
    fn the_tone_wheel_after_a_tapped_h_holds_the_checked_tones() {
        for (path, typed) in [
            (vec![0, 0, 0, -100, 0, 90], "4"),
            (vec![0, 0, 0, -100, 0, 90, -100, 100, 180], "8"),
        ] {
            let s = Stroke {
                key: 7,
                raw: "tah".into(),
                previous: "@h".into(),
                tone_ring: true,
                path,
                ..Default::default()
            };
            assert_eq!(resolve(&s).tokens, [typed]);
            let tps = resolve(&Stroke {
                mode: "tps".into(),
                raw: "ㄉㄚㆷ".into(),
                ..s
            });
            assert_eq!(tps.preview, if typed == "8" { "◌\u{307}" } else { typed });
        }
    }
    #[test]
    fn a_blank_tone_direction_types_nothing() {
        for (mode, raw, eighth) in [
            ("tl", "tah", "8"),
            ("poj", "tah", "8"),
            ("tps", "ㄉㄚㆷ", "˙"),
        ] {
            let tone = |path: &[i32]| {
                resolve(&Stroke {
                    key: 16,
                    mode: mode.into(),
                    raw: raw.into(),
                    path: path.to_vec(),
                    ..Default::default()
                })
            };
            // `layers::STOP` leaves 3, 2, 7 and 5 blank: a checked syllable has none of them.
            for (x, y) in [(100, 100), (-100, 100), (-100, 0), (100, -100)] {
                let out = tone(&[0, 0, 0, x, y, 90]);
                assert!(out.tokens.is_empty(), "{mode} {x},{y}: {:?}", out.tokens);
                assert_eq!((out.literal, out.preview, out.picked), Default::default());
            }
            assert_eq!(tone(&[0, 0, 0, 0, 100, 90]).tokens, [eighth]);
            assert_eq!(tone(&[0, 0, 0, 0, -100, 90]).literal, " ");
            // From the neutral tone a turn still picks a shortcut, over a blank direction too.
            assert_eq!(
                tone(&[0, 0, 0, 100, 0, 50, 100, 100, 110]).preview,
                format!(
                    "{}{}",
                    tone(&[0, 0, 0, 100, 0, 50]).preview,
                    if mode == "tps" { "ㆠㄛˊ" } else { "bô" }
                )
            );
        }
    }
    #[test]
    fn a_held_tone_key_leaves_the_blank_slots_of_its_second_bank_alone() {
        // Only the downward slot of the open second bank is filled.
        let mut tones = [layers::OPEN, [""; 9], layers::STOP, [""; 9]].concat();
        tones[12] = "5";
        let held = |x, y| {
            resolve(&Stroke {
                key: 16,
                raw: "ta".into(),
                path: vec![0, 0, 300, x, y, 360],
                tones: tones.iter().map(|v| v.to_string()).collect(),
                ..Default::default()
            })
            .tokens
        };
        assert_eq!(held(0, 100), ["5"]);
        assert!(held(-100, 0).is_empty());
    }
    #[test]
    fn a_marked_tps_stop_keeps_the_checked_bank() {
        let s = Stroke {
            key: 16,
            mode: "tps".into(),
            raw: "ㄚㆷ\u{307}".into(),
            path: vec![0, 100, 50],
            ..Default::default()
        };
        assert_eq!(resolve(&s).picked, 3);
        assert_eq!(resolve(&s).labels[3], "◌\u{307}");
    }

    #[test]
    fn tps_tone_key_shows_the_marks_it_types() {
        // trace: layers::OPEN / STOP by slot; tones 1 and 4 have no mark in TPS.
        let open = ["ˉ", "˙", "ˋ", "ˇ", "˪", "˫", "␣", "ˆ", "ˊ"];
        let stop = ["4", "˙", "", "◌\u{307}", "", "", "ˆ", "␣", ""];
        for (raw, marks) in [("", open), ("ㄚㆷ", stop)] {
            let mut s = Stroke {
                key: -1,
                mode: "tps".into(),
                raw: raw.into(),
                ..Default::default()
            };
            assert_eq!(resolve(&s).labels[16 * 9..17 * 9], marks);
            s.key = 16;
            s.path = vec![0, 100, 50];
            let result = resolve(&s);
            assert_eq!(result.labels, marks);
            assert_eq!(result.preview, marks[3]);
            // What it types is unchanged.
            if raw.is_empty() {
                assert_eq!(result.literal, "ˇ")
            } else {
                assert_eq!(result.tokens, ["˙"])
            }
        }
        // A neutral-tone shortcut is previewed as it is written: the mark, then the syllable.
        let s = Stroke {
            key: 16,
            mode: "tps".into(),
            path: vec![0, 0, 0, 100, 0, 50, 0, 100, 110],
            ..Default::default()
        };
        assert_eq!(resolve(&s).preview, "˙ㆠㆤ˫");
        // TL and POJ keep the numbers.
        for mode in ["tl", "poj"] {
            let s = Stroke {
                key: -1,
                mode: mode.into(),
                ..Default::default()
            };
            assert_eq!(resolve(&s).labels[16 * 9..17 * 9], layers::OPEN);
        }
    }

    #[test]
    fn tps_tone_wheel_shows_the_marks_in_wheel_and_bubble() {
        // The finger goes up from the center for -h, left into the wheel, then to a slot.
        let pick = |x, y| {
            resolve(&Stroke {
                key: 7,
                mode: "tps".into(),
                previous: "a".into(),
                tone_ring: true,
                path: vec![0, 0, 0, -80, 0, 125, -100 + x, y, 230],
                ..Default::default()
            })
        };
        let eight = pick(0, 95);
        assert_eq!(
            eight.labels,
            ["4", "˙", "", "◌\u{307}", "", "", "ˆ", "␣", ""]
        );
        assert_eq!(eight.preview, "ㄚㆷ\u{307}");
        assert_eq!(eight.tokens, ["ㆷ˙"]);
        let neutral = pick(95, 0);
        assert_eq!(neutral.preview, "ㄚㆷ˙");
        assert_eq!(neutral.tokens, ["ㆷ--"]);
        // From a shortcut's landing.
        let turned = resolve(&Stroke {
            key: 17,
            mode: "tps".into(),
            tone_ring: true,
            path: vec![0, 0, 0, 100, 0, 60, 0, 0, 120, 95, 0, 200],
            ..Default::default()
        });
        assert_eq!(turned.preview, "ㄌㄞˊ˙");
    }

    #[test]
    fn quick_repeat_and_layouts() {
        let mut request = Stroke {
            key: 17,
            raw: "ting7khok".into(),
            previous: "@quick".into(),
            path: vec![0, 0, 0],
            ..Default::default()
        };
        assert_eq!(resolve(&request).tokens, ["-khok"]);
        request.previous.clear();
        request.path = vec![0, -82, 50];
        assert_eq!(resolve(&request).tokens, ["tioh8"]);
        request.shortcuts = QUICK.map(str::to_string).to_vec();
        request.shortcuts[7].clear();
        request.path = vec![15, -82, 55];
        assert_eq!(resolve(&request).tokens, ["beh"]);
        request.mode = "tps".into();
        request.key = -1;
        let labels = resolve(&request).labels;
        assert_eq!(labels[9 * 9], "ㄗ");
        assert_eq!(labels[3 * 9 + 1], "ㄏ");
        assert_eq!(labels[17 * 9], "斷");
        assert_eq!(labels[10 * 9], "123");
        assert_eq!(labels[6 * 9], "ㄐ");
        assert_eq!(labels[7 * 9 + 3], "ㄞ");
        request.mode = "poj".into();
        assert_eq!(resolve(&request).labels[6 * 9], "ch");
        assert_eq!(resolve(&request).labels[8 * 9], "i");
    }
    #[test]
    fn no_onset_to_vowel_glide() {
        assert_eq!(
            flick(
                2,
                &[0, 0, 0, 0, -95, 35, 0, 200, 100, 0, 100, 140, 0, 200, 190],
                ""
            )
            .preview,
            "nnh"
        );
        assert_eq!(flick(7, &[0, 0, 0, 85, 85, 410], "").preview, "ang");
        assert_eq!(
            flick(12, &[0, 0, 0, 0, -100, 60, 0, -147, 99], "").preview,
            "ia"
        );
        assert_eq!(
            flick(12, &[0, 0, 0, 0, -100, 60, 0, -169, 99], "").preview,
            "iat"
        );
        assert_ne!(flick(12, &[90, 0, 50, 90, -100, 90], "").preview, "iut");
        assert_eq!(flick(14, &[0, 0, 0, -55, 0, 400], "").action, "cursor");
    }
    #[test]
    fn separate_codas_preserve_the_previous_group() {
        let nasal = flick(13, &[0, 0, 0, 0, 82, 70], "iu");
        assert_eq!(nasal.tokens, ["nn"]);
        assert!(!nasal.replace);
        let stop = flick(12, &[0, 0, 0], "iann");
        assert_eq!(stop.tokens, ["h"]);
        assert!(!stop.replace);
        let en = flick(8, &[0, 0, 0, 82, 0, 70], "e");
        assert!(en.replace);
        assert_eq!(en.tokens, ["ian"]);
        assert_eq!(flick(11, &[0, 0, 0], "oo-á").tokens, ["o"]);
    }
    #[test]
    fn options() {
        assert_eq!(flick(16, &[90, 0, 0], "").preview, "--");
        assert_eq!(flick(17, &[80, -80, 40], "@quick").preview, "kám");
        assert_eq!(flick(2, &[0, 90, 40], "").preview, "nn");
        assert_eq!(flick(-1, &[], "").labels.len(), 180);
    }

    #[test]
    fn triangles_close_at_home_before_codas() {
        for (mode, key, x, y, u, v, word) in [
            ("tl", 12, 0, -100, 100, 0, "iau"),
            ("tps", 13, -100, -100, -100, 0, "uai"),
            ("tl", 13, -100, -100, -100, 0, "uai"),
            ("poj", 8, -100, 0, 0, 100, "iau"),
            ("poj", 12, 0, -100, 100, -100, "oai"),
        ] {
            let mut s = Stroke {
                key,
                mode: mode.into(),
                hide_triples: true,
                triangle: true,
                path: vec![0, 0, 0, x, y, 65, u, v, 130, 5, -6, 200],
                ..Default::default()
            };
            assert_eq!(resolve(&s).tokens, [encode(&s, word)]);
            s.path.extend([0, 95, 270]);
            assert_eq!(resolve(&s).tokens, [encode(&s, &format!("{word}nn"))]);
            s.path = vec![0, 0, 0];
            s.previous = word.into();
            assert_eq!(resolve(&s).preview, encode(&s, &format!("{word}h")));
        }
        assert_eq!(flick(12, &[0, -100, 70, 0, 0, 150], "").tokens, ["iann"]);
        assert_eq!(flick(7, &[95, -95, 70], "").tokens, ["an"]);
        assert_eq!(flick(12, &[0, -100, 70, 100, 0, 150], "").tokens, ["iang"]);
    }

    #[test]
    fn e_shortcut_keeps_its_nucleus_when_turning_down() {
        for keep_en in [false, true] {
            let first = if keep_en { "en" } else { "ian" };
            let ng = if keep_en { "eng" } else { "iang" };
            for pause in [0, 210] {
                let mut s = Stroke {
                    key: 8,
                    mode: "tl".into(),
                    keep_en,
                    path: vec![100, -100, 70, 100, -100, 70 + pause],
                    ..Default::default()
                };
                let wheel = resolve(&s);
                assert_eq!(wheel.tokens, [first]);
                for (x, expected) in [(100, "enn"), (0, first), (200, ng)] {
                    s.path.truncate(6);
                    s.path.extend([x, 0, 150 + pause]);
                    let out = resolve(&s);
                    assert_eq!(out.tokens, [expected]);
                    assert_eq!(out.preview, expected);
                }
                assert_eq!(wheel.labels[4], "");
                assert_eq!(wheel.labels[3], "nn");
                s.mode = "tps".into();
                s.path.truncate(6);
                let wheel = resolve(&s);
                assert_eq!(wheel.labels[4], "");
                assert_eq!(wheel.labels[3], "ㆥ");
                assert_eq!(wheel.labels[2], encode(&s, ng));
                s.path.extend([100, 0, 150 + pause]);
                assert_eq!(resolve(&s).tokens, ["ㆥ"]);
            }
        }
        let e = [100, -100, 70];
        for (end, expected) in [
            ([100, 0, 130, 100, 100, 190], "enn"),
            ([100, 0, 130, 0, 0, 190], "enn-á"),
            ([150, -150, 110, 150, 0, 190], "enn"),
        ] {
            assert_eq!(flick(8, &[&e[..], &end].concat(), "").preview, expected);
        }
        let poj = Stroke {
            mode: "poj".into(),
            key: 11,
            path: vec![-100, -100, 70, -100, 0, 140],
            ..Default::default()
        };
        assert_eq!(resolve(&poj).tokens, [encode(&poj, "iann")]);
        for (x, expected) in [(100, "iann"), (0, "iam")] {
            let out = flick(12, &[0, -100, 70, 100, -100, 140, x, 0, 210], "");
            assert_eq!(out.tokens, [expected]);
        }
    }

    #[test]
    fn configurable_finals() {
        let mut s = Stroke::default();
        assert_eq!(row(&s, 8)[8], "ian");
        assert_eq!(row(&s, 11)[8], "");
        s.keep_en = true;
        s.direct_ng = true;
        s.dialect = true;
        assert_eq!(row(&s, 8)[8], "en");
        assert_eq!(row(&s, 11)[8], "");
        for (key, word) in [(7, "ang"), (12, "ing"), (11, "ong")] {
            s.key = key;
            s.path = vec![-95, 95, 85];
            assert_eq!(resolve(&s).tokens, [word]);
        }
        s.mode = "poj".into();
        assert_eq!(
            row(&s, 11),
            ["e", "iau", "ere", "er", "eng", "ee", "oai", "", "en"]
        );
        assert_eq!(row(&s, 12)[4], "ong");
        s.hide_triples = true;
        assert_eq!(row(&s, 11)[6], "");
        assert_eq!(row(&s, 11)[1], "");
    }

    #[test]
    fn shortcut_endpoints_and_marks() {
        let q = flick(17, &[0, 0, 0, 0, -100, 350], "");
        assert_eq!(q.tokens, ["li2"]);
        let n = flick(2, &[85, 0, 70], &q.endpoint);
        assert_eq!(n.tokens, ["lin2"]);
        assert!(n.replace);
        let a = flick(17, &[0, 0, 0, 0, -100, 350, -100, -100, 410], "");
        assert_eq!(a.tokens, ["li2-a2"]);
        assert!(a.endpoint.is_empty());
        let possessive = flick(
            17,
            &[
                0, 0, 0, 0, -100, 350, -100, -100, 410, -70, -100, 430, 0, -100, 470,
            ],
            "",
        );
        assert_eq!(possessive.tokens, ["li2"]);
        assert_eq!(possessive.literal, " ê");
        assert_eq!(flick(17, &[100, 0, 40, 100, -100, 100], "").literal, " ");
        let mut s = Stroke {
            key: 18,
            hanji: true,
            marks: MARKS.map(str::to_string).to_vec(),
            path: vec![90, 0, 50],
            ..Default::default()
        };
        assert_eq!(resolve(&s).preview, "！");
        s.marks[10] = "「".into();
        s.path[2] = 350;
        assert_eq!(resolve(&s).preview, "「");
        s.previous = "@mark".into();
        s.marks[9] = "」".into();
        s.path = vec![0, 0, 0];
        assert_eq!(resolve(&s).tokens, ["--"]);
        s.path = vec![0, 0, 0, 0, 0, 300];
        assert_eq!(resolve(&s).preview, "」");
    }

    #[test]
    fn mark_width_and_neutral_tone() {
        let mut s = Stroke {
            key: 18,
            path: vec![0, 0, 30],
            ..Default::default()
        };
        assert_eq!(
            marks(&s, 0),
            ["-", "!", "、", ",", "/", ".", "...", "?", "~"]
        );
        assert_eq!(
            marks(&s, 1),
            [":", "””", ">", r#""""#, "<", "’’", "@", "()", "&"]
        );
        s.hanji = true;
        assert_eq!(
            marks(&s, 0),
            ["-", "！", "、", "，", "／", "。", "⋯", "？", "～"]
        );
        assert_eq!(
            marks(&s, 1),
            ["：", "《》", "＞", "「」", "＜", "〈〉", "＠", "（）", "＆"]
        );
        assert_eq!(resolve(&s).tokens, ["-"]);
        s.mode = "poj".into();
        s.previous = "@mark".into();
        s.poj_dot = true;
        assert_eq!(resolve(&s).tokens, ["·"]);
    }

    #[test]
    fn a_finger_resting_on_a_vowel_opens_its_layer_on_time() {
        for key in [7, 8, 11, 12, 13] {
            let tap = flick(key, &[0, 0, 0, 0, 0, 180], "");
            let held = flick(key, &[0, 0, 0, 0, 0, 190], "");
            assert_ne!(held.labels, tap.labels, "key {key}");
            // The layer alone changes nothing that a release types.
            assert_eq!(held.tokens, tap.tokens, "key {key}");
            // A finger that rolls without leaving the center is still the same hold.
            for (x, y, ms) in [(14, 0, 100), (0, -17, 180), (-15, 15, 60)] {
                let rolled = flick(key, &[0, 0, 0, x, y, ms, x, y, 190], "");
                assert_eq!(rolled.labels, held.labels, "key {key} at {x},{y}");
            }
        }
        // The layer stays open: the next stroke is its final, not the vowel key's own flick.
        for path in [
            &[0, 0, 0, 0, 0, 190, 0, -90, 250][..],
            &[0, 0, 0, 14, 0, 170, 14, 0, 190, 0, -90, 250],
        ] {
            assert_eq!(flick(7, path, "").preview, "at");
        }
        // Resting off the center is a flick, however long.
        let off = flick(7, &[0, 0, 0, 0, -20, 80, 0, -20, 500], "");
        assert_eq!(off.preview, flick(7, &[0, 0, 0, 0, -20, 80], "").preview);
        // A finger that comes back to the center rests from its return.
        let back = [0, 0, 0, 0, -90, 60, 0, 0, 120];
        let early = flick(7, &[&back[..], &[0, 0, 300]].concat(), "");
        let late = flick(7, &[&back[..], &[0, 0, 310]].concat(), "");
        assert_ne!(early.labels, late.labels);
        assert_eq!(late.preview, "a");
    }

    #[test]
    fn a_held_shortcut_opens_its_second_bank_on_time() {
        let bank = |ms| flick(17, &[0, 0, 0, 0, 0, ms], "").labels;
        assert_eq!(bank(250), bank(60));
        assert_ne!(bank(260), bank(60));
    }
}
