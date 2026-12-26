//! The dictionary module used by the compiler and by generated programs.
pub const DICT: &str = include_str!("../dict.gleam");
/// The loops that the forms of the language become. See `loops.rs` of the Kit.
pub const LOOPS: &str = include_str!("../loops.gleam");
