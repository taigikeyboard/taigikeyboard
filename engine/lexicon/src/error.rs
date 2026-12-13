//! `LexiconError` — typed errors for lexicon ops.
//!
//! `engine/dispatch` (`lexicon_error_code`) maps each variant to
//! `envelope.proto::ErrorCode`. Engine NEVER panics on user-supplied paths or
//! queries; every failure mode appears here.

/// Errors produced when validating paths, opening mmap artifacts, or querying the lexicon.
#[derive(thiserror::Error, Debug)]
pub enum LexiconError {
    /// Supplied path contained an interior NUL byte.
    #[error("path `{0}` contains a NUL byte")]
    InvalidPath(String),

    /// Supplied path was relative; platforms must pass an absolute path.
    #[error("path `{0}` is not absolute")]
    PathNotAbsolute(String),

    /// Opening or memory-mapping a dictionary artifact failed.
    #[error("mmap `{path}`: {source}")]
    Mmap {
        /// Path that failed to open or mmap.
        path: String,
        /// Underlying `mmap-host` error.
        #[source]
        source: mmap_host::MmapError,
    },

    /// Lexicon was queried before [`EngineHandle::install`](crate::EngineHandle::install) succeeded.
    #[error("not initialized — call install before search")]
    NotInitialized,

    /// Artifact header, version, FST payload, or record table was invalid.
    #[error("invalid binary format: {0}")]
    InvalidBinary(String),

    /// Internal invariant violation or poisoned state lock.
    #[error("internal lexicon error: {0}")]
    Internal(String),
}
