//! Language contracts shared by the compiler and runtime.
pub const FLOW: &str = include_str!("../flow.gleam");
pub const TX: &str = include_str!("../tx.gleam");
pub const PRIVACY: &str = include_str!("../privacy.gleam");
pub const HTML: &str = include_str!("../html.gleam");
/// Both directions of the address of a page, without the pages of a program.
pub const PAGES: &str = include_str!("../pages.erl");

pub fn once(name: &str) -> String {
    include_str!("../once.gleam").replace("$resource", name)
}
pub fn store(name: &str) -> String {
    include_str!("../scoped_store.gleam").replace("$resource", name)
}
