//! Compatibility exports for applications consuming the Kit as a library.
#[cfg(feature = "server")]
pub use aiv_postgres::{Document, Plans, Query, Result};
pub use aiv_runtime::{BEAM_ENV, beam_command};
