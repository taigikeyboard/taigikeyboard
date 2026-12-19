//! The other readings of a typed TPS key as SQLite patterns over the stored
//! search keys (`INVARIANT_TPS_DEFOLD_ENUMERATE`, behavioral-invariants.md
//! §35): the keystroke auto-correct writes one glyph of a dual-form key, the
//! stored key may hold the other.

use phonetics::api::CustomSearchKey;
use phonetics::{tps_ambiguity_family, KeyFamily};

/// Above every stored key that starts with the text in front of it.
const RANGE_END: char = '\u{10FFFF}';

/// A `GLOB` pattern and the key range every match lies in, which is what
/// lets the side table's `(family, form, key)` index narrow the scan.
pub(crate) struct KeyPattern {
    pub(crate) glob: String,
    pub(crate) range_start: String,
    pub(crate) range_end: String,
}

/// The SQL condition that drops the literal key's own matches, which the
/// caller has already read: bound to the literal key, it compares the start of
/// the stored key, so it fits whole-key and prefix patterns alike.
pub(crate) fn is_not_literal_sql(key_column: &str, parameter: &str) -> String {
    format!("substr({key_column}, 1, length({parameter})) <> {parameter}")
}

/// The patterns whose matches are the whole keys `query_key` can also be read
/// as. They may match the literal key too ([`is_not_literal_sql`]). Empty when
/// the key has one reading: another family, or no dual-form glyph. One pattern
/// per reading of a leading dual-form glyph, so each range starts with a
/// fixed glyph.
pub(crate) fn exact_patterns(query_key: &CustomSearchKey) -> Vec<KeyPattern> {
    if query_key.family != KeyFamily::Tps.tag() {
        return Vec::new();
    }
    let key = &query_key.key;
    let Some(first) = key.chars().next() else {
        return Vec::new();
    };
    let rest = &key[first.len_utf8()..];
    let rest_has_readings = rest.chars().any(|c| tps_ambiguity_family(c).is_some());
    match tps_ambiguity_family(first) {
        Some(family) => family
            .iter()
            // The literal glyph before a fixed rest is the literal key alone.
            .filter(|member| rest_has_readings || member.glyph != first)
            .map(|member| pattern(&member.glyph.to_string(), rest))
            .collect(),
        None if rest_has_readings => vec![pattern("", key)],
        None => Vec::new(),
    }
}

/// [`exact_patterns`] for keys that START with another reading of `query_key`.
pub(crate) fn prefix_patterns(query_key: &CustomSearchKey) -> Vec<KeyPattern> {
    let mut patterns = exact_patterns(query_key);
    for pattern in &mut patterns {
        pattern.glob.push('*');
    }
    patterns
}

/// `fixed` verbatim, then `text` with each dual-form glyph as a character
/// class. The range starts with everything before the first class.
fn pattern(fixed: &str, text: &str) -> KeyPattern {
    let mut glob = fixed.to_owned();
    let mut range_start = fixed.to_owned();
    let mut in_fixed_run = true;
    for c in text.chars() {
        if let Some(family) = tps_ambiguity_family(c) {
            in_fixed_run = false;
            glob.push('[');
            glob.extend(family.iter().map(|member| member.glyph));
            glob.push(']');
            continue;
        }
        if in_fixed_run {
            range_start.push(c);
        }
        // A typed metacharacter is text, not a wildcard.
        if matches!(c, '*' | '?' | '[') {
            glob.extend(['[', c, ']']);
        } else {
            glob.push(c);
        }
    }
    let range_end = format!("{range_start}{RANGE_END}");
    KeyPattern {
        glob,
        range_start,
        range_end,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tps(key: &str) -> CustomSearchKey {
        CustomSearchKey {
            family: "tps",
            form: "notone",
            key: key.to_owned(),
        }
    }

    #[test]
    fn a_leading_dual_form_glyph_gets_one_pattern_per_reading() {
        let patterns = exact_patterns(&tps("ㄍㄠㆵㄞ"));
        let globs: Vec<&str> = patterns.iter().map(|p| p.glob.as_str()).collect();
        assert_eq!(globs, ["ㄍㄠ[ㄉㆵ]ㄞ", "ㆻㄠ[ㄉㆵ]ㄞ"]);
        assert_eq!(patterns[0].range_start, "ㄍㄠ");
    }

    #[test]
    fn a_lone_dual_form_glyph_looks_only_for_its_other_readings() {
        let globs: Vec<String> = prefix_patterns(&tps("ㄫ"))
            .into_iter()
            .map(|p| p.glob)
            .collect();
        assert_eq!(globs, ["ㆭ*", "ㄥ*"]);
    }

    #[test]
    fn a_key_with_one_reading_has_no_pattern() {
        assert!(exact_patterns(&tps("ㄚㄧ")).is_empty());
        assert!(prefix_patterns(&tps("ㄚㄧ")).is_empty());
        let tl = CustomSearchKey {
            family: "tl",
            form: "notone",
            key: "kautai".to_owned(),
        };
        assert!(exact_patterns(&tl).is_empty());
    }

    #[test]
    fn a_typed_metacharacter_is_matched_as_text() {
        let prefix = prefix_patterns(&tps("ㄚ*?[ㄉ"));
        assert_eq!(prefix[0].glob, "ㄚ[*][?][[][ㄉㆵ]*");
    }
}
