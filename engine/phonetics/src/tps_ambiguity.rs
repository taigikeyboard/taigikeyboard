//! TPS lookup-ambiguity families — the glyph sets one physical key can
//! mean, resolved at LOOKUP time instead of keystroke time.
//!
//! The TPS keyboard has one key for each initial/terminal dual-form pair
//! (`ㄍ` key = onset `ㄍ` or coda `ㆻ`; `ㄇ` key = onset `ㄇ` or syllabic
//! `ㆬ`). The per-keystroke auto-correct (`tps_adjust`) picks ONE form so
//! the preedit reads as standard TPS notation, but under toneless
//! continuous input the correct pick is often not locally decidable — the
//! answer depends on later keys and on the lexicon (考卷 `ㄎㄛ`+`ㄍ`+`ㄫ`:
//! the `ㄍ` folds to `ㆻ` because `khok` is a real syllable, yet the word
//! needs the onset reading). These families let the segmenter and the
//! dictionary lookup consider EVERY reading of the pressed key, so the
//! auto-correct's guess stops deciding reachability (its display role is
//! unchanged).
//!
//! **Membership is deliberately narrow** — only glyph pairs the
//! auto-correct actually rewrites (dual-form stops + nasals, rules 2/2b
//! of `docs/phonetics/tps-auto-correct-rules.md`):
//! - NOT the palatalization pairs (`ㄗㄐ` …): palatalization before ㄧ/ㆪ
//!   is phonologically unconditional, the keystroke rule is always
//!   correct, and the whole-dictionary replay found zero readings lost
//!   to it.
//! - NOT the same-key vowel callouts (`ㆤㄝ`, `ㆮㆯ`, `ㆰㆱ`):
//!   those are DIFFERENT phonemes (e/ee, ainn/aunn, am/om)
//!   that merely share a keycap for space reasons; treating them as
//!   interchangeable would be cross-phoneme fuzzy matching, a separate
//!   product decision (Codex pre-impl 2026-08-19 BLOCK). One narrow
//!   exception, decided by the maintainer on 2026-12-23: `ㆤ` directly before
//!   a `ㄫ`-key glyph also reads as TL `eng` `ㄝㄥ` ([`reads_as_tps_eng`]).
//!   `ㆤ` + a nasal coda spells no other syllable, and `eng` was written
//!   `ㆤㆭ` before it moved to `ㄝㄥ`.
//! - NOT `ㆪㆳ` either: that pair is one symbol encoded twice, folded
//!   before any lookup (`crate::tps::fold_tps_glyph_alias`), not an
//!   ambiguity to expand.
//!
//! Every member is a 3-byte Bopomofo / Bopomofo-Extended glyph, so any
//! substitution is byte-length preserving — lattice spans and offset maps
//! stay valid, the same property `INVARIANT_TPS_DEFOLD_ENUMERATE` (§35)
//! has always relied on.

/// Where a family member may legally sit inside a syllable. Drives the
/// positional restriction: a slot immediately before a hard syllable
/// close (separator / tone mark) may only take `Final`-role members —
/// an `Initial` reading there would need a following nucleus the user
/// has explicitly said is not coming.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TpsGlyphRole {
    /// Syllable onset form (`ㄍ`, `ㄇ`, …) — must be followed by a nucleus.
    Initial,
    /// Coda / syllabic / terminal form (`ㆻ`, `ㆬ`, `ㆭ`, `ㄥ`, …) — closes
    /// a syllable.
    Final,
}

/// One reading of an ambiguous key: the glyph plus its positional role.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TpsFamilyMember {
    /// Bopomofo glyph scalar belonging to the ambiguity family.
    pub glyph: char,
    /// Positional syllable role of `glyph` (`Initial` or `Final`).
    pub role: TpsGlyphRole,
}

const fn member(glyph: char, role: TpsGlyphRole) -> TpsFamilyMember {
    TpsFamilyMember { glyph, role }
}

use TpsGlyphRole::{Final, Initial};

/// The seven ambiguity families. Each family is the full reading set of
/// one physical key; the sub-slices below are exposed through
/// [`tps_ambiguity_family`] keyed by ANY member (auto-correct may have
/// left either form in the buffer, and a long-pressed explicit form is
/// a member too).
///
/// `ㄫ`'s two Final forms mirror [`super::tps_adjust`]'s context rule
/// (`ㄥ` = nasal coda after oral vowel `B1`, `ㆭ` = syllabic after initial `A`
/// or before tone `C`); the pattern layer offers both and lets the FST decide,
/// so no context look-back is re-implemented here.
const FAMILIES: &[&[TpsFamilyMember]] = &[
    &[member('ㄅ', Initial), member('ㆴ', Final)],
    &[member('ㄉ', Initial), member('ㆵ', Final)],
    &[member('ㄍ', Initial), member('ㆻ', Final)],
    &[member('ㄏ', Initial), member('ㆷ', Final)],
    &[member('ㄇ', Initial), member('ㆬ', Final)],
    &[member('ㄋ', Initial), member('ㄣ', Final)],
    &[
        member('ㄫ', Initial),
        member('ㆭ', Final),
        member('ㄥ', Final),
    ],
];

/// The ambiguity family containing `glyph`, or `None` when the glyph is
/// unambiguous (vowels, tone marks, palatalized initials, separators —
/// everything a lookup pattern treats as fixed bytes).
pub fn tps_ambiguity_family(glyph: char) -> Option<&'static [TpsFamilyMember]> {
    FAMILIES
        .iter()
        .copied()
        .find(|family| family.iter().any(|m| m.glyph == glyph))
}

/// Whether two TPS glyphs match under §35 dual-form ambiguity (after folding
/// the duplicate `ㆳ` glyph alias onto `ㆪ`).
///
/// Deliberately does **not** apply [`reads_as_tps_eng`]: `ㆤ` directly before
/// `ㄫ` across an abbreviation syllable boundary (`ㆤ ㄫ`) stays two separate
/// leading glyphs and must not fold onto `ㄝ` + `ㄫ`.
pub fn tps_glyph_ambiguity_eq(a: char, b: char) -> bool {
    let a = crate::tps::fold_tps_glyph_alias(a);
    let b = crate::tps::fold_tps_glyph_alias(b);
    a == b || tps_ambiguity_family(a).is_some_and(|family| family.iter().any(|m| m.glyph == b))
}

/// TL `eng` as TPS writes it.
pub const TPS_ENG: &str = "ㄝㄥ";

/// Whether `glyph` followed by `next` can also be read as [`TPS_ENG`]: `ㆤ`
/// directly before a glyph of the `ㄫ` key (`ㆤㄥ`, `ㆤㆭ`, `ㆤㄫ`). Both
/// spellings are 6 bytes. The literal `ㆤ` + `ㆭ` of two syllables
/// (`ê` + `n̂g`) stays a reading beside it.
pub fn reads_as_tps_eng(glyph: char, next: Option<char>) -> bool {
    glyph == 'ㆤ' && next.is_some_and(|next| matches!(next, 'ㄫ' | 'ㆭ' | 'ㄥ'))
}

/// `text` with every pair [`reads_as_tps_eng`] accepts written [`TPS_ENG`], or
/// `None` when it holds none — the second key of a lookup that matches glyphs
/// literally (the Dictionary Search page).
pub fn respell_tps_eng(text: &str) -> Option<String> {
    if !contains_tps_eng_alias(text) {
        return None;
    }
    let mut chars = text.chars().peekable();
    let mut respelled = String::with_capacity(text.len());
    while let Some(c) = chars.next() {
        if reads_as_tps_eng(c, chars.peek().copied()) {
            respelled.push_str(TPS_ENG);
            chars.next();
        } else {
            respelled.push(c);
        }
    }
    Some(respelled)
}

/// Whether `text` holds a glyph pair [`reads_as_tps_eng`] accepts.
pub fn contains_tps_eng_alias(text: &str) -> bool {
    glyphs_with_next(text).any(|(glyph, next)| reads_as_tps_eng(glyph, next))
}

/// Each glyph of `text` with the one after it, which is what
/// [`reads_as_tps_eng`] judges.
pub fn glyphs_with_next(text: &str) -> impl Iterator<Item = (char, Option<char>)> + '_ {
    let nexts = text.chars().skip(1).map(Some).chain(std::iter::once(None));
    text.chars().zip(nexts)
}

/// `text` with every family glyph replaced by its family's first member, and
/// `ㆤ` by `ㄝ` where the pair reads as `eng` ([`reads_as_tps_eng`]), so two
/// readings of the same pressed keys have equal folds. Byte offsets carry over
/// (every glyph involved is 3 bytes); text without such a glyph comes back
/// unchanged, romanization included.
pub fn fold_tps_ambiguity(text: &str) -> String {
    glyphs_with_next(text)
        .map(|(glyph, next)| {
            if reads_as_tps_eng(glyph, next) {
                'ㄝ'
            } else {
                tps_ambiguity_family(glyph).map_or(glyph, |family| family[0].glyph)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_lookup_is_symmetric_across_members() {
        // Any member keys the whole family — the buffer may hold either
        // form depending on what the auto-correct / a long-press did.
        for family in FAMILIES {
            for m in family.iter() {
                assert_eq!(
                    tps_ambiguity_family(m.glyph),
                    Some(*family),
                    "{} must key its own family",
                    m.glyph
                );
            }
        }
    }

    #[test]
    fn families_cover_exactly_the_auto_correct_dual_forms() {
        // The keystroke path (`tps_adjust`) and this table must agree
        // glyph-for-glyph — one policy, two consumers.
        for (initial, previous, expected_final) in [
            ('ㄅ', 'ㄚ', 'ㆴ'),
            ('ㄉ', 'ㄚ', 'ㆵ'),
            ('ㄍ', 'ㄚ', 'ㆻ'),
            ('ㄏ', 'ㄚ', 'ㆷ'),
            ('ㄇ', 'ㄚ', 'ㆬ'),
            ('ㄋ', 'ㄚ', 'ㄣ'),
            ('ㄫ', 'ㄍ', 'ㆭ'),
            ('ㄫ', 'ㄚ', 'ㄥ'),
            ('ㄫ', 'ㄧ', 'ㄥ'),
        ] {
            let family = tps_ambiguity_family(initial).expect("dual-form initial has a family");
            assert!(
                family.contains(&member(expected_final, Final)),
                "{initial}+{previous} keystroke fold target {expected_final} must be a Final member",
            );
        }
    }

    #[test]
    fn fold_equates_the_readings_of_one_key_and_nothing_else() {
        assert_eq!(
            fold_tps_ambiguity("ㄎㄛㆻㄫ"),
            fold_tps_ambiguity("ㄎㄛㄍㆭ")
        );
        assert_eq!(fold_tps_ambiguity("ㄌㄧㄥ"), fold_tps_ambiguity("ㄌㄧㆭ"));
        assert_ne!(fold_tps_ambiguity("ㄍㄚ"), fold_tps_ambiguity("ㄉㄚ"));
        assert_ne!(fold_tps_ambiguity("ㄒㄧ"), fold_tps_ambiguity("ㄙㄧ"));
        assert_eq!(fold_tps_ambiguity("tl:kau-tài"), "tl:kau-tài");
    }

    #[test]
    fn e_before_the_ng_key_folds_onto_eng_and_nowhere_else() {
        for typed in ["ㄅㆤㄥ", "ㄅㆤㆭ", "ㄅㆤㄫ"] {
            assert_eq!(
                fold_tps_ambiguity(typed),
                fold_tps_ambiguity("ㄅㄝㄥ"),
                "{typed}"
            );
        }
        assert_ne!(fold_tps_ambiguity("ㄅㆤ"), fold_tps_ambiguity("ㄅㄝ"));
        assert_ne!(fold_tps_ambiguity("ㄅㆤㆻ"), fold_tps_ambiguity("ㄅㄝㆻ"));
        // A tone mark between them closes `ㆤ`: two syllables.
        assert_ne!(fold_tps_ambiguity("ㆤˊㆭˊ"), fold_tps_ambiguity("ㄝˊㆭˊ"));
    }

    #[test]
    fn respelling_writes_every_eng_pair_as_eng() {
        assert_eq!(
            respell_tps_eng("tps:ㆤㆭˋㄗㆤㄥ˫").as_deref(),
            Some("tps:ㄝㄥˋㄗㄝㄥ˫")
        );
        assert_eq!(respell_tps_eng("tps:ㄍㆤㄍㆭ"), None);
        assert_eq!(respell_tps_eng("tl:engtseng"), None);
    }

    #[test]
    fn unambiguous_glyphs_have_no_family() {
        // Vowels, palatalized initials, tone marks, ASCII: fixed bytes.
        for c in [
            'ㄚ', 'ㆤ', 'ㄝ', 'ㄐ', 'ㄗ', 'ㄒ', 'ㆪ', '\u{02cb}', ' ', 't',
        ] {
            assert_eq!(tps_ambiguity_family(c), None, "{c:?} must be unambiguous");
        }
    }

    #[test]
    fn all_members_are_three_byte_glyphs() {
        // Byte-length preservation is what keeps lattice offset maps valid.
        for family in FAMILIES {
            for m in family.iter() {
                assert_eq!(m.glyph.len_utf8(), 3, "{} must be 3 bytes", m.glyph);
            }
        }
    }

    #[test]
    fn every_family_offers_both_roles() {
        // A slot before a hard close keeps at least one legal reading
        // (the Final form), and an open position keeps the Initial one.
        for family in FAMILIES {
            assert!(family.iter().any(|m| m.role == Initial));
            assert!(family.iter().any(|m| m.role == Final));
        }
    }

    #[test]
    fn glyph_ambiguity_eq_matches_families_and_alias_without_eng_or_dialect() {
        for family in FAMILIES {
            for a in family.iter() {
                for b in family.iter() {
                    assert!(
                        tps_glyph_ambiguity_eq(a.glyph, b.glyph),
                        "{} and {} share a family",
                        a.glyph,
                        b.glyph
                    );
                }
            }
        }
        assert!(tps_glyph_ambiguity_eq('ㆳ', 'ㆪ'));
        assert!(tps_glyph_ambiguity_eq('ㆪ', 'ㆳ'));
        assert!(tps_glyph_ambiguity_eq('ㄚ', 'ㄚ'));
        assert!(!tps_glyph_ambiguity_eq('ㆤ', 'ㄝ'));
        assert!(!tps_glyph_ambiguity_eq('ㄙ', 'ㄒ'));
        assert!(!tps_glyph_ambiguity_eq('ㄜ', 'ㄛ'));
        assert!(!tps_glyph_ambiguity_eq('ㄍ', 'ㄉ'));
    }
}
