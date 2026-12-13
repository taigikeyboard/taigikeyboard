//! `mmap-host` — read-only byte source for the dictionary files.
//!
//! Native targets mmap the file. That backend owns the only NEW
//! `unsafe_code = "allow"` carve-out introduced by the v3.5.6 lexicon slice:
//! the `unsafe` block lives in `MmapHandle::open_readonly` and is gated by a
//! single SAFETY comment per `docs/contributing/rust-ffi-safety.md` §3.
//!
//! `wasm32` has no file system to map, so that backend answers from a registry
//! of bytes the host put in memory (`docs/architecture/web-roadmap.md`).
//!
//! All consumers (currently `engine/lexicon`) take a `&[u8]` whose lifetime
//! is tied to the `&MmapHandle` borrow, so neither backend leaks into them.

#![warn(missing_docs)]

/// Error returned when opening or memory-mapping a dictionary file fails.
#[derive(thiserror::Error, Debug)]
pub enum MmapError {
    /// Opening the file failed.
    #[error("open `{path}`: {source}")]
    Open {
        /// Path that could not be opened.
        path: String,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// Memory-mapping the opened file failed.
    #[error("mmap `{path}`: {source}")]
    Map {
        /// Path that could not be mapped.
        path: String,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}

#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(not(target_family = "wasm"))]
pub use native::MmapHandle;

#[cfg(target_family = "wasm")]
mod registry;
#[cfg(target_family = "wasm")]
pub use registry::{register, MmapHandle};
