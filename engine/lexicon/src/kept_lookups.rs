//! Answers of an index that never changes while it is open, kept between keys:
//! one key typed asks for every edge of the sentence more than once, and the
//! next key asks for the same edges again.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Answers kept at once: the lookups of a long composition. Past it all are
/// dropped and asked for again.
const CAPACITY: usize = 2048;

/// A key and its Final-only offsets
/// ([`PrefixIndex::lookup_exact_tps_readings`](crate::prefix_index::PrefixIndex::lookup_exact_tps_readings)).
type LookupKey = (Box<str>, Box<[usize]>);

pub(crate) struct KeptLookups<Answer>(Mutex<HashMap<LookupKey, Answer>>);

impl<Answer> Default for KeptLookups<Answer> {
    fn default() -> Self {
        Self(Mutex::default())
    }
}

impl<Answer: Clone> KeptLookups<Answer> {
    /// The answer kept for the key, or what `look_up` finds, kept from now on.
    pub(crate) fn get_or_look_up(
        &self,
        key: &str,
        final_only_offsets: &[usize],
        look_up: impl FnOnce() -> Answer,
    ) -> Answer {
        let lookup_key: LookupKey = (key.into(), final_only_offsets.into());
        // A panic elsewhere leaves only whole entries behind.
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(answer) = kept.get(&lookup_key) {
            return answer.clone();
        }
        let answer = look_up();
        if kept.len() >= CAPACITY {
            kept.clear();
        }
        kept.insert(lookup_key, answer.clone());
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_an_answer_per_key_and_offsets_within_the_capacity() {
        let kept = KeptLookups::default();
        assert_eq!(kept.get_or_look_up("a", &[], || 1), 1);
        assert_eq!(kept.get_or_look_up("a", &[], || 2), 1);
        assert_eq!(kept.get_or_look_up("a", &[1], || 3), 3);
        for index in 0..2 * CAPACITY {
            kept.get_or_look_up(&index.to_string(), &[], || 0);
            assert!(kept.0.lock().unwrap().len() <= CAPACITY);
        }
    }
}
