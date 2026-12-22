//! The English and number flick pages. The twelve middle keys follow azooKey, the frame is the
//! Taigi page's (`docs/architecture/good-taigi-flick-pages.md`).
use super::{is_function, sized, space_action, space_label, Output, Page, Row, Stroke};

/// A middle key's characters: tap, left, up, right, down.
type Flicks = [&'static str; 5];

fn english_key(key: i32) -> Option<Flicks> {
    Some(match key {
        1 => ["@", "#", "/", "&", "_"],
        2 => ["a", "b", "c", "", ""],
        3 => ["d", "e", "f", "", ""],
        6 => ["g", "h", "i", "", ""],
        7 => ["j", "k", "l", "", ""],
        8 => ["m", "n", "o", "", ""],
        11 => ["p", "q", "r", "s", ""],
        12 => ["t", "u", "v", "", ""],
        13 => ["w", "x", "y", "z", ""],
        16 => ["-", ":", ";", "~", ""],
        17 => ["'", "\"", "(", ")", ""],
        18 => [".", "-", "?", "!", ","],
        _ => return None,
    })
}

fn number_key(key: i32) -> Option<Flicks> {
    Some(match key {
        1 => ["1", "/", ":", "@", "_"],
        2 => ["2", "¥", "$", "€", ""],
        3 => ["3", "%", "°", "#", ""],
        6 => ["4", "*", "&", "‧", ""],
        7 => ["5", "+", "×", "÷", ""],
        8 => ["6", "<", "=", ">", ""],
        11 => ["7", "「", "『", "」", "』"],
        12 => ["8", "《", "〈", "》", "〉"],
        13 => ["9", "^", "|", "\\", ""],
        16 => ["(", ")", "[", "]", ""],
        17 => ["0", "~", "…", "—", ""],
        18 => [".", "-", "?", "!", ","],
        _ => return None,
    })
}

fn is_english(s: &Stroke) -> bool {
    s.mode == "english"
}

/// A middle key's characters at the page's width, `None` for a key of the frame.
fn middle_key(s: &Stroke, key: i32) -> Option<Flicks> {
    if s.page() == Page::English {
        english_key(key)
    } else {
        number_key(key).map(|v| v.map(|t| sized(s.hanji && !is_english(s), t)))
    }
}

fn is_digit(text: &str) -> bool {
    text.chars().all(|c| c.is_ascii_digit())
}

/// What is printed on a key, in slot order. As on azooKey, a middle key names its characters in one
/// line (`ABC`), and a digit has its flicks in a line below it, in the slot of the downward flick.
/// The order is tap, left, up, right, down, but brackets read in pairs and key 18 as `.,?!-`.
fn face(s: &Stroke, key: i32) -> [String; 9] {
    let Some(flicks @ [tap, left, up, right, down]) = middle_key(s, key) else {
        return row(s, key).map(str::to_owned);
    };
    let flicks = match key {
        11 | 12 if s.page() == Page::Number => [tap, left, right, up, down],
        18 => [tap, down, up, right, left],
        _ => flicks,
    };
    let mut face = [const { String::new() }; 9];
    if is_digit(flicks[0]) {
        face[0] = flicks[0].to_owned();
        face[3] = flicks[1..].concat();
    } else {
        face[0] = flicks.concat().to_ascii_uppercase();
    }
    face
}

fn row(s: &Stroke, key: i32) -> Row<'static> {
    if let Some([tap, left, up, right, down]) = middle_key(s, key) {
        return [tap, right, "", down, "", left, "", up, ""];
    }
    let is_english_page = s.page() == Page::English;
    let mut r = [""; 9];
    r[0] = match key {
        0 if is_english_page => "台",
        0 => "ABC",
        4 => "⌫",
        5 if is_english_page => "123",
        5 => "台",
        // The space key covers this place on the English page.
        9 if is_english_page => "",
        9 if s.hanji => "漢",
        9 => "lô",
        10 => "⇧",
        14 => space_label(s),
        15 => "☺",
        19 => "↵",
        _ => "",
    };
    if key == 19 && !is_english(s) {
        r[7] = "⤴";
    }
    r
}

/// The slot of the stroke's dominant axis. A direction without a character counts as a tap.
fn picked(row: &Row<'_>, x: i32, y: i32) -> usize {
    if x * x + y * y < 18 * 18 {
        return 0;
    }
    let slot = match (x.abs() >= y.abs(), x > 0, y > 0) {
        (true, true, _) => 1,
        (true, false, _) => 5,
        (false, _, true) => 3,
        (false, _, false) => 7,
    };
    if row[slot].is_empty() {
        0
    } else {
        slot
    }
}

pub(super) fn resolve(s: &Stroke) -> Output {
    let mut out = Output::default();
    if s.key == -1 {
        out.labels = (0..20).flat_map(|k| face(s, k)).collect();
        return out;
    }
    let Some(p) = s.path.as_chunks::<3>().0.last() else {
        return out;
    };
    let (x, y) = (p[0].clamp(-800, 800), p[1].clamp(-800, 800));
    let labels = row(s, s.key);
    let slot = picked(&labels, x, y);
    out.picked = slot as i32;
    out.labels = labels.map(str::to_owned).to_vec();
    out.preview = labels[slot].to_owned();
    if middle_key(s, s.key).is_some() {
        // The composer would read a digit as a tone number.
        if !s.raw.is_empty() && is_digit(&out.preview) {
            out.literal.clone_from(&out.preview);
        } else {
            out.action = "character".into();
        }
        return out;
    }
    let is_english_page = s.page() == Page::English;
    out.action = match s.key {
        0 if is_english_page => "taigi",
        0 => "abc",
        4 => "delete",
        5 if is_english_page => "numbers",
        5 => "taigi",
        9 => "translate",
        10 => "shift",
        14 => space_action(s, p[2]),
        15 => "emoji",
        19 if slot == 7 => "direct",
        19 => "enter",
        _ => "",
    }
    .into();
    if is_function(&out.action) {
        out.preview.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAP: (i32, i32) = (0, 0);
    const LEFT: (i32, i32) = (-60, 0);
    const UP: (i32, i32) = (0, -60);
    const RIGHT: (i32, i32) = (60, 0);
    const DOWN: (i32, i32) = (0, 60);

    fn stroke(page: Page, mode: &str) -> Stroke {
        let mut s = Stroke {
            mode: mode.into(),
            ..Default::default()
        };
        s.set_page(page);
        s
    }

    fn flick(s: &Stroke, key: i32, (x, y): (i32, i32)) -> Output {
        super::super::resolve(&Stroke {
            key,
            path: vec![0, 0, 0, x, y, 60],
            ..s.clone()
        })
    }

    fn typed(s: &Stroke, key: i32) -> [String; 5] {
        [TAP, LEFT, UP, RIGHT, DOWN].map(|d| {
            let out = flick(s, key, d);
            assert_eq!(out.action, "character");
            out.preview
        })
    }

    #[test]
    fn every_middle_key_types_its_four_flicks_and_an_empty_direction_taps() {
        let english = stroke(Page::English, "english");
        assert_eq!(typed(&english, 1), ["@", "#", "/", "&", "_"]);
        assert_eq!(typed(&english, 2), ["a", "b", "c", "a", "a"]);
        assert_eq!(typed(&english, 13), ["w", "x", "y", "z", "w"]);
        assert_eq!(typed(&english, 18), [".", "-", "?", "!", ","]);
        let number = stroke(Page::Number, "tl");
        assert_eq!(typed(&number, 1), ["1", "/", ":", "@", "_"]);
        assert_eq!(typed(&number, 8), ["6", "<", "=", ">", "6"]);
        assert_eq!(typed(&number, 11), ["7", "「", "『", "」", "』"]);
        assert_eq!(typed(&number, 17), ["0", "~", "…", "—", "0"]);
    }

    #[test]
    fn the_english_letters_are_all_there_once() {
        let mut letters: Vec<String> = (0..20)
            .filter_map(english_key)
            .flatten()
            .filter(|v| v.chars().all(|c| c.is_ascii_lowercase()) && !v.is_empty())
            .map(str::to_owned)
            .collect();
        letters.sort();
        assert_eq!(letters.concat(), "abcdefghijklmnopqrstuvwxyz");
    }

    #[test]
    fn a_slanted_flick_takes_its_longer_axis_and_a_short_one_taps() {
        let s = stroke(Page::English, "english");
        assert_eq!(flick(&s, 11, (-60, -40)).preview, "q");
        assert_eq!(flick(&s, 11, (-40, -60)).preview, "r");
        assert_eq!(flick(&s, 11, (10, -10)).preview, "p");
    }

    #[test]
    fn number_page_punctuation_follows_the_script_but_english_stays_half_width() {
        let mut s = stroke(Page::Number, "tl");
        s.hanji = true;
        assert_eq!(typed(&s, 18), ["。", "-", "？", "！", "，"]);
        assert_eq!(flick(&s, 16, TAP).preview, "（");
        s.mode = "english".into();
        assert_eq!(typed(&s, 18), [".", "-", "?", "!", ","]);
        let mut english = stroke(Page::English, "english");
        english.hanji = true;
        assert_eq!(typed(&english, 18), [".", "-", "?", "!", ","]);
    }

    #[test]
    fn a_digit_never_becomes_a_tone_number() {
        let mut s = stroke(Page::Number, "tl");
        s.raw = "tai".into();
        let digit = flick(&s, 7, TAP);
        assert_eq!((digit.literal.as_str(), digit.action.as_str()), ("5", ""));
        assert!(digit.tokens.is_empty());
        assert_eq!(flick(&s, 7, LEFT).action, "character");
    }

    #[test]
    fn frame_keys_switch_pages_and_keep_their_functions() {
        let actions = |s: &Stroke| [0, 4, 5, 10, 14, 15, 19].map(|key| flick(s, key, TAP).action);
        assert_eq!(
            actions(&stroke(Page::English, "english")),
            ["taigi", "delete", "numbers", "shift", "space", "emoji", "enter"]
        );
        let mut number = stroke(Page::Number, "tl");
        assert_eq!(
            actions(&number),
            ["abc", "delete", "taigi", "shift", "space", "emoji", "enter"]
        );
        assert_eq!(flick(&number, 9, TAP).action, "translate");
        assert_eq!(flick(&number, 14, RIGHT).action, "cursor");
        assert_eq!(flick(&number, 19, UP).action, "direct");
        assert_eq!(flick(&number, 19, (60, -30)).action, "enter");
        number.raw = "tai".into();
        assert_eq!(flick(&number, 14, TAP).action, "next");
        number.mode = "english".into();
        assert_eq!(flick(&number, 19, UP).action, "enter");
    }

    #[test]
    fn the_legend_names_every_key_and_leaves_the_taigi_options_out() {
        let mut s = stroke(Page::English, "english");
        s.key = -1;
        // Both options replace keys 0 and 5 of the Taigi page.
        s.letters = true;
        s.digits = true;
        // An endpoint of the Taigi page means nothing here.
        s.previous = "@double".into();
        let labels = resolve(&s).labels;
        assert_eq!(labels.len(), 180);
        assert_eq!(labels[0], "台");
        assert_eq!(labels[5 * 9], "123");
        assert_eq!(labels[9 * 9], "");
        assert_eq!(labels[19 * 9 + 7], "");
        let key = |labels: &[String], k: usize| labels[k * 9..][..9].join(",");
        assert_eq!(key(&labels, 1), "@#/&_,,,,,,,,");
        assert_eq!(key(&labels, 11), "PQRS,,,,,,,,");
        assert_eq!(labels[18 * 9], ".,?!-");
        s.set_page(Page::Number);
        s.mode = "poj".into();
        let labels = resolve(&s).labels;
        assert_eq!((labels[0].as_str(), labels[5 * 9].as_str()), ("ABC", "台"));
        assert_eq!(labels[19 * 9 + 7], "⤴");
        assert_eq!(key(&labels, 2), "2,,,¥$€,,,,,");
        assert_eq!(key(&labels, 11), "7,,,「」『』,,,,,");
        assert_eq!(key(&labels, 16), "()[],,,,,,,,");
        assert_eq!(labels[18 * 9], ".,?!-");
        assert_eq!(flick(&s, 5, TAP).endpoint, "");
    }
}
