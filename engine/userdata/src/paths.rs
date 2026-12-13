//! Where the four stores' files live — the one piece of user data the
//! platform decides (roadmap U5).

use std::path::{Path, PathBuf};

/// File name for the user word-frequency database.
pub const FREQUENCY_FILE: &str = "user_frequency.db";
/// File name for the user bigram-association database.
pub const ASSOCIATION_FILE: &str = "user_association.db";
/// File name for the user custom-dictionary database.
pub const CUSTOM_DICTIONARY_FILE: &str = "custom_dictionary.db";
/// File name for the user learned-phrases database.
pub const LEARNED_PHRASES_FILE: &str = "learned_phrases.db";
/// All four, for a platform that moves the files itself (the web).
pub const USER_DATA_FILES: [&str; 4] = [
    FREQUENCY_FILE,
    ASSOCIATION_FILE,
    CUSTOM_DICTIONARY_FILE,
    LEARNED_PHRASES_FILE,
];

/// Where each store's file lives. The platform decides (roadmap U5): one
/// directory everywhere except Android, whose `user_association.db` has
/// always lived in `filesDir` beside the others' `databases/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserDataPaths {
    /// Path to `user_frequency.db`.
    pub frequency: PathBuf,
    /// Path to `user_association.db`.
    pub association: PathBuf,
    /// Path to `custom_dictionary.db`.
    pub custom_dictionary: PathBuf,
    /// Path to `learned_phrases.db`.
    pub learned_phrases: PathBuf,
}

impl UserDataPaths {
    /// All four files in `directory`, under their shared names.
    pub fn in_directory(directory: &Path) -> Self {
        Self {
            frequency: directory.join(FREQUENCY_FILE),
            association: directory.join(ASSOCIATION_FILE),
            custom_dictionary: directory.join(CUSTOM_DICTIONARY_FILE),
            learned_phrases: directory.join(LEARNED_PHRASES_FILE),
        }
    }
}
