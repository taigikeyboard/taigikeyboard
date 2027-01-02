//! The key faces of a dictionary reading, each syllable derived once.
//!
//! Every key typed checks every homophone of every sentence edge, and every
//! word a prefix lists, against the key it was found under, which needs the
//! row's face in that key's family ([`KeyFamily::toneless_face`],
//! [`SyllableSurface::derive`]: normalize, and for POJ / TPS convert). The
//! dictionary spells its readings from a few thousand syllables, so their
//! faces are kept and a reading's face is joined from them (the test below
//! checks every shipped row).

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use phonetics::KeyFamily;

/// Syllable as the dictionary writes it (`tsia̍h`) → its face in one family.
type Faces = HashMap<Box<str>, Box<str>>;
/// Syllable as the dictionary writes it → its `(primary_sh_notone, resolved_tone)`
/// pair, or `None` when the syllable is dropped from Sok-phah (Tier-3 dialectals).
type ShParts = HashMap<Box<str>, Option<(Box<str>, Box<str>)>>;

/// A key surface whose syllable ends are measured
/// (`continuous::reach::SyllableReach`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum SyllableSurface {
    TlNum,
    PojNum,
    TpsNum,
    TpsNotone,
}

impl SyllableSurface {
    /// The face of `reading_tl` on this surface and where each of its
    /// syllables ends.
    pub(crate) fn derive(self, reading_tl: &str) -> (String, Vec<u32>) {
        match self {
            Self::TlNum => phonetics::tl_num_syllable_ends_from_tl(reading_tl),
            Self::PojNum => phonetics::poj_num_syllable_ends_from_tl(reading_tl),
            Self::TpsNum => phonetics::tps_num_syllable_ends_from_tl(reading_tl),
            Self::TpsNotone => phonetics::tps_notone_syllable_ends_from_tl(reading_tl),
        }
    }
}

/// The faces derived so far, one map per face. Only `dictionary.bin`
/// readings go through it, so the dictionary's own syllables bound its size.
#[derive(Default)]
pub(crate) struct SyllableFaces {
    tl_toneless: Mutex<Faces>,
    poj_toneless: Mutex<Faces>,
    tl_num: Mutex<Faces>,
    poj_num: Mutex<Faces>,
    tps_num: Mutex<Faces>,
    /// Both the TPS toneless face and [`SyllableSurface::TpsNotone`]: one surface.
    tps_notone: Mutex<Faces>,
    /// Per-syllable Sok-phah `(primary_sh_notone, resolved_tone)` pairs; `None`
    /// marks an unencodable syllable so a whole word rejects atomically.
    sh_parts: Mutex<ShParts>,
}

impl SyllableFaces {
    /// Per-syllable Sok-phah `(primary_sh_notone, resolved_tone)` pairs for
    /// `reading_tl`, or `None` if empty or if any syllable is unencodable.
    fn sh_syllable_parts(&self, reading_tl: &str) -> Option<Vec<(Box<str>, Box<str>)>> {
        // A panic elsewhere leaves only whole entries behind.
        let mut cache = self.sh_parts.lock().unwrap_or_else(PoisonError::into_inner);
        let mut parts = Vec::new();
        for syllable in phonetics::tl_syllable_tokens(reading_tl) {
            let entry = if let Some(cached) = cache.get(syllable) {
                cached.clone()
            } else {
                let derived = phonetics::encode_tl_token_sh_parts(syllable)
                    .map(|(sh, tone)| (sh.into_boxed_str(), tone.into_boxed_str()));
                cache.insert(syllable.into(), derived.clone());
                derived
            };
            parts.push(entry?);
        }
        (!parts.is_empty()).then_some(parts)
    }

    /// [`phonetics::sh_notone_variants_from_tl`] of `reading_tl`.
    pub(crate) fn sh_notone_variants(&self, reading_tl: &str) -> Option<Vec<String>> {
        let parts = self.sh_syllable_parts(reading_tl)?;
        let refs: Vec<(&str, &str)> = parts.iter().map(|(sh, _)| (sh.as_ref(), "")).collect();
        Some(
            phonetics::expand_sh_variants(&refs)
                .into_iter()
                .map(|(_, sh_notone, _)| sh_notone)
                .collect(),
        )
    }

    /// [`phonetics::sh_num_syllable_ends_variants_from_tl`] of `reading_tl`.
    pub(crate) fn sh_num_syllable_ends_variants(
        &self,
        reading_tl: &str,
    ) -> Option<Vec<(String, Vec<u32>)>> {
        let parts = self.sh_syllable_parts(reading_tl)?;
        let refs: Vec<(&str, &str)> = parts
            .iter()
            .map(|(sh, tone)| (sh.as_ref(), tone.as_ref()))
            .collect();
        Some(
            phonetics::expand_sh_variants(&refs)
                .into_iter()
                .map(|(sh_num, _, ends)| (sh_num, ends))
                .collect(),
        )
    }

    /// [`KeyFamily::toneless_face`] of `reading_tl`.
    pub(crate) fn toneless_face(&self, family: KeyFamily, reading_tl: &str) -> String {
        if family == KeyFamily::Sh {
            let Some(parts) = self.sh_syllable_parts(reading_tl) else {
                return String::new();
            };
            let mut joined = String::with_capacity(reading_tl.len());
            for (sh, _) in parts {
                joined.push_str(&sh);
            }
            return joined;
        }
        let faces = match family {
            KeyFamily::Tl => &self.tl_toneless,
            KeyFamily::Poj => &self.poj_toneless,
            KeyFamily::Tps => &self.tps_notone,
            KeyFamily::Sh => unreachable!("handled above"),
        };
        let mut joined = String::with_capacity(reading_tl.len());
        for_each_face(
            faces,
            reading_tl,
            |syllable| family.toneless_face(syllable),
            |face| joined.push_str(face),
        );
        joined
    }

    /// [`SyllableSurface::derive`] of `reading_tl`.
    pub(crate) fn syllable_ends(
        &self,
        surface: SyllableSurface,
        reading_tl: &str,
    ) -> (String, Vec<u32>) {
        let faces = match surface {
            SyllableSurface::TlNum => &self.tl_num,
            SyllableSurface::PojNum => &self.poj_num,
            SyllableSurface::TpsNum => &self.tps_num,
            SyllableSurface::TpsNotone => &self.tps_notone,
        };
        let mut joined = String::with_capacity(reading_tl.len() + 4);
        let mut ends = Vec::new();
        for_each_face(
            faces,
            reading_tl,
            |syllable| surface.derive(syllable).0,
            |face| {
                if !face.is_empty() {
                    joined.push_str(face);
                    ends.push(joined.len() as u32);
                }
            },
        );
        (joined, ends)
    }
}

/// Hand `visit` the face of each syllable of `reading_tl` in order, calling
/// `derive` for the ones `faces` does not hold yet.
fn for_each_face(
    faces: &Mutex<Faces>,
    reading_tl: &str,
    derive: impl Fn(&str) -> String,
    mut visit: impl FnMut(&str),
) {
    // A panic elsewhere leaves only whole entries behind.
    let mut faces = faces.lock().unwrap_or_else(PoisonError::into_inner);
    for syllable in phonetics::tl_syllable_tokens(reading_tl) {
        if let Some(face) = faces.get(syllable) {
            visit(face);
            continue;
        }
        let face = derive(syllable);
        visit(&face);
        faces.insert(syllable.into(), face.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary_reader::DictionaryReader;

    /// A row whose joined face differed from the whole reading's would be
    /// dropped by the continuous guards.
    #[test]
    fn joined_faces_are_the_whole_readings_for_every_shipped_row() {
        let Some(artifacts) = test_support::ProductionArtifacts::locate() else {
            return;
        };
        let dictionary = DictionaryReader::open(std::path::Path::new(&artifacts.dictionary_bin))
            .expect("the shipped dictionary opens");
        let readings: Vec<String> = (1..=dictionary.record_count())
            .map(|rowid| dictionary.record(rowid).expect("a shipped row decodes").tl)
            .collect();
        let faces = SyllableFaces::default();
        std::thread::scope(|scope| {
            for family in [KeyFamily::Tl, KeyFamily::Poj, KeyFamily::Tps, KeyFamily::Sh] {
                let (faces, readings) = (&faces, &readings);
                scope.spawn(move || {
                    for reading in readings {
                        assert_eq!(
                            faces.toneless_face(family, reading),
                            family.toneless_face(reading),
                            "{family:?} {reading:?}"
                        );
                    }
                });
            }
            {
                let (faces, readings) = (&faces, &readings);
                scope.spawn(move || {
                    for reading in readings {
                        assert_eq!(
                            faces.sh_notone_variants(reading),
                            phonetics::sh_notone_variants_from_tl(reading),
                            "sh_notone_variants {reading:?}"
                        );
                        assert_eq!(
                            faces.sh_num_syllable_ends_variants(reading),
                            phonetics::sh_num_syllable_ends_variants_from_tl(reading),
                            "sh_num_syllable_ends_variants {reading:?}"
                        );
                    }
                });
            }
            for surface in [
                SyllableSurface::TlNum,
                SyllableSurface::PojNum,
                SyllableSurface::TpsNum,
                SyllableSurface::TpsNotone,
            ] {
                let (faces, readings) = (&faces, &readings);
                scope.spawn(move || {
                    for reading in readings {
                        assert_eq!(
                            faces.syllable_ends(surface, reading),
                            surface.derive(reading),
                            "{surface:?} {reading:?}"
                        );
                    }
                });
            }
        });
    }
}
