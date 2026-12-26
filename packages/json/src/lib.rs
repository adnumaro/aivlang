//! Keep the checked JSON contract together with its OTP implementation.
pub const CONTRACT: &str = include_str!("../json.gleam");
pub const BEAM: &str = include_str!("../aiv_json.erl");
/// The part of `BEAM` that starts processes. Nothing checks what it calls.
pub const SEARCH: &str = include_str!("../aiv_search.erl");
