//! Language contracts shared by the compiler and runtime.
pub const FLOW: &str = include_str!("../flow.gleam");
pub const TX: &str = include_str!("../tx.gleam");
pub const PRIVACY: &str = include_str!("../privacy.gleam");
pub const HTML: &str = include_str!("../html.gleam");
pub const COLORS: &str = include_str!("../colors.gleam");
pub const STYLE: &str = include_str!("../style.gleam");
/// The parts of a page that need no code of the Kit, in Aiv.
pub const UI: &str = include_str!("../ui.aivl");
pub const DAY: &str = include_str!("../day.gleam");
/// What the checker reads for the fields of a form. No program contains it.
pub const FORM: &str = include_str!("../form.gleam");
/// Both directions of the address of a page, without the pages of a program.
pub const PAGES: &str = include_str!("../pages.erl");

pub fn once(name: &str) -> String {
    include_str!("../once.gleam").replace("$resource", name)
}
pub fn store(name: &str) -> String {
    include_str!("../scoped_store.gleam").replace("$resource", name)
}
