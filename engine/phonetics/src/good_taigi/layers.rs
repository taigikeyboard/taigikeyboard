//! Shared layout, hint and follow-through rules for the native grid.
use super::{
    cased, cased_tail, checked, encode, legend, nearest, quick, shortcut, Output, Row, Stroke,
};

pub(super) const OPEN: Row<'static> = ["1", "--", "3", "6", "2", "7", "9", "␣", "5"];
pub(super) const STOP: Row<'static> = ["4", "--", "", "8", "", "", "9", "␣", ""];
pub(super) const RING: Row<'static> = [
    "-á", " ê", "--ah", "--á", " kā", "--ê", " m̄ sī", " teh", " sī",
];

pub(super) fn tones(s: &Stroke, stop: bool, second: bool) -> Row<'_> {
    if s.mode == "tps"
        && !second
        && !stop
        && (s.tones.is_empty() || s.tones.iter().take(9).map(String::as_str).eq(OPEN))
    {
        return ["1", "--", "2", "6", "3", "7", "␣", "9", "5"];
    }
    let offset = usize::from(stop) * 18 + usize::from(second) * 9;
    let defaults = if second {
        [""; 9]
    } else if stop {
        STOP
    } else {
        OPEN
    };
    std::array::from_fn(|i| s.tones.get(offset + i).map_or(defaults[i], String::as_str))
}
pub(super) fn label(s: &Stroke, v: &str) -> String {
    if let Some(word) = v.strip_prefix('#') {
        return legend(s, 17, word);
    }
    if let Some(word) = v.strip_prefix('@') {
        return word.into();
    }
    if v == "--" && s.mode == "poj" && s.poj_dot {
        return "·".into();
    }
    if s.mode == "tps" {
        return match v {
            "--" => crate::tps::TPS_NEUTRAL_MARK.into(),
            // The mark over a coda, as the preedit shows it; a bare dot is the neutral tone.
            "1" => "ˉ".into(),
            "8" => "◌\u{307}".into(),
            // Tones 1 and 4 have no mark.
            "2" | "3" | "5" | "6" | "7" | "9" => encode(s, v),
            _ => v.into(),
        };
    }
    v.into()
}

/// What the bubble shows for a TPS syllable that ends in a tone-wheel pick, in the marks of [`label`].
/// `encode` spells the same text as it is typed.
pub(super) fn toned(s: &Stroke, t: &str) -> String {
    if let Some(head) = t.strip_suffix("--") {
        return format!("{}{}", encode(s, head), crate::tps::TPS_NEUTRAL_MARK);
    }
    if let Some(head) = t.strip_suffix('8') {
        return format!("{}\u{307}", encode(s, head));
    }
    encode(s, t)
}

pub(super) fn display(out: &mut Output, s: &Stroke, key: i32, row: Row<'_>, slot: usize) {
    out.picked = slot as i32;
    out.labels = row
        .map(|v| {
            if v.is_empty() {
                String::new()
            } else if key == 16 {
                // Text tagged `@` is committed as it is.
                let text = label(s, v);
                if v.starts_with('@') {
                    text
                } else {
                    cased(s, text)
                }
            } else {
                cased(s, legend(s, key, v))
            }
        })
        .to_vec();
}
pub(super) fn coda(
    out: &mut Output,
    s: &Stroke,
    base: &str,
    row: Row<'_>,
    slot: usize,
    e_shortcut: bool,
) {
    out.picked = slot as i32;
    out.labels = row
        .map(|v| match v {
            "-á" if s.tone_ring => "1/4".to_owned(),
            "" | "-á" => cased_tail(s, v.to_owned()),
            _ if s.mode == "tps" => encode(
                s,
                &format!(
                    "{}{v}",
                    super::coda_stem(base, v, e_shortcut).unwrap_or(base)
                ),
            ),
            _ => cased_tail(s, encode(s, v)),
        })
        .to_vec();
}

// A custom word is explicitly tagged so that e.g. a literal "2" is not a tone.
fn tone_value(s: &Stroke, out: &mut Output, v: &str) -> String {
    if let Some(word) = v.strip_prefix('#') {
        match word {
            "斷候選" => super::split_candidate(s, out),
            "重拍" | "↻" => return super::repeat_last(s),
            _ if word.chars().all(|c| {
                c.is_ascii()
                    || crate::is_tps_char(c)
                    || c.is_alphabetic() && (c as u32) < 0x2000
                    || unicode_normalization::char::is_combining_mark(c)
            }) =>
            {
                return shortcut(s, word);
            }
            _ => out.literal = word.into(),
        }
        return String::new();
    }
    if let Some(custom) = v.strip_prefix('@') {
        out.literal = custom.into();
        return String::new();
    }
    if v == "␣" {
        out.literal = " ".into();
        return String::new();
    }
    encode(s, v)
}

pub(super) fn tone(s: &Stroke, out: &mut Output, x: i32, y: i32, held: bool) {
    let stop = checked(&s.raw);
    let second = tones(s, stop, true);
    let bank = if held && second.iter().any(|v| !v.is_empty()) {
        second
    } else {
        tones(s, stop, false)
    };
    // Find the direction first: a blank one types nothing, rather than the tone of a neighbor.
    let direction = nearest(["x"; 9], x, y);
    let v = bank[direction];
    let slot = if v.is_empty() { 0 } else { direction };
    display(out, s, 16, bank, slot);
    let mut token = tone_value(s, out, v);
    if s.raw.is_empty() && matches!(v, "#↻" | "#重拍") {
        out.literal = super::repeat_committed(s);
    }
    out.preview = label(s, v);
    if s.mode == "tps"
        && !s
            .path
            .as_chunks::<3>()
            .0
            .iter()
            .take(512)
            .any(|p| p[0].abs_diff(100) < 31 && p[1].unsigned_abs() < 31)
        && s.raw.is_empty()
        && matches!(v, "1" | "2" | "3" | "5" | "6" | "7" | "8" | "9" | "--")
    {
        out.literal = if matches!(v, "8" | "--") {
            "˙".into()
        } else {
            label(s, v)
        };
        return;
    }
    if bank[1] == "--"
        && s.path
            .as_chunks::<3>()
            .0
            .iter()
            .take(512)
            .any(|p| p[0].abs_diff(100) < 31 && p[1].unsigned_abs() < 31)
    {
        let row = quick(s, 0);
        let dx = x - 100;
        let j = if dx.abs().max(y.abs()) < 35 {
            0
        } else {
            nearest(row, dx, y)
        };
        display(out, s, 17, row, j);
        token = encode(s, "--");
        out.preview = label(s, "--");
        out.literal.clear();
        if j != 0 {
            out.preview.push_str(&legend(s, 17, row[j]));
            token.push_str(&shortcut(s, row[j]));
        }
    }
    if !token.is_empty() {
        out.tokens.push(token)
    }
}

// The left landing opens the configured ring. Space-prefixed text must not
// enter the phonetic preedit, where a space can select an unrelated candidate.
// The pick is returned behind `base`; `stop` says whether the syllable before the wheel is checked.
pub(super) fn ring(s: &Stroke, out: &mut Output, base: &str, stop: bool, x: i32, y: i32) -> String {
    let row = if s.tone_ring {
        let mut r = tones(s, stop, false);
        r[0] = if stop { "4" } else { "1" };
        r
    } else {
        std::array::from_fn(|i| {
            if i == 0 {
                RING[0]
            } else {
                s.ring.get(i).map_or(RING[i], String::as_str)
            }
        })
    };
    let j = if x.abs().max(y.abs()) < 40 {
        0
    } else {
        nearest(row, x, y)
    };
    out.labels = row
        .map(|v| {
            let text = if s.tone_ring {
                label(s, v)
            } else {
                legend(s, 17, v.trim())
            };
            // The other slots are literal text, committed as they are.
            let is_typed = if s.tone_ring {
                !v.starts_with('@')
            } else {
                v == RING[0] || v.starts_with("--")
            };
            if is_typed {
                cased_tail(s, text)
            } else {
                text
            }
        })
        .to_vec();
    out.picked = j as i32;
    let v = row[j];
    if s.tone_ring {
        if v.starts_with('#') {
            if v == "#斷候選" {
                return format!("{base}-");
            }
            return format!("{base}{}", tone_value(s, out, v));
        }
        if v.starts_with('@') || v == "␣" {
            tone_value(s, out, v);
            return base.into();
        }
        return format!("{base}{v}");
    }
    if j == 0 {
        return format!("{base}-á");
    }
    if let Some(tail) = v.strip_prefix("--") {
        return format!("{base}--{}", shortcut(s, tail));
    }
    out.literal = if s.mode == "poj" {
        crate::display_rewrite::tl_display_to_poj_display(v)
    } else {
        v.to_owned()
    };
    base.into()
}
