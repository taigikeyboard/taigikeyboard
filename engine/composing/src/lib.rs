#![forbid(unsafe_code)]
#![warn(missing_docs)]

//! Composing slice — Intent → Effect state machine for the v3.5.4 Rust core.
//!
//! Owns `Phase::Idle | Continuous { .. }`.
//! External callers reach the engine through `requests::handle`; the engine
//! itself is held inside a singleton `Mutex<Engine>` at the FFI boundary
//! (see `engine/dispatch::EngineHandle`).
//!
//! Spec: `docs/engine/composing.md`.

pub mod api;
pub mod explain;
mod handle;
pub mod requests;
pub mod syllabifier;

mod affricate;
mod auto_space;
mod commit_text;
mod continuous;
mod conversion;
mod derived;
mod external_insert;
mod f_hyphen;
mod lattice;
mod nailed;
mod shadow;
pub mod telex;
mod transition;

pub use api::{
    Applied, CommitScript, ComposingError, ComposingLearning, ConversionFrequency, Engine,
    EngineState, Intent, LearnedComposition, ListedAbbreviations, NailedSegment, Phase, Usage,
    UserRows,
};
pub use conversion::WordListStart;
pub use handle::{EngineHandle, ListContext, PendingSnapshot};

// Compile-time guarantee: `Engine` must remain `Send` so the static
// `OnceCell<EngineHandle>` in dispatch can wrap it in `Mutex<Engine>` and
// satisfy `Sync`. See plan §3.4.
const _: fn() = || {
    fn assert_send<T: Send>() {}
    assert_send::<Engine>();
};
mod mobile_symbols;
