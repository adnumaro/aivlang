//! Cargo exposes the Kit path only to integration targets. Keep the fixtures in
//! a dev dependency so every target can use the same compiled implementation.
#![allow(dead_code, unused_imports)]
pub use aiv_test_support::*;
use std::path::Path;

pub const KIT: &str = env!("CARGO_BIN_EXE_aivk");

#[track_caller]
pub fn fill(root: &Path, form: &str, values: &[&str]) {
    aiv_test_support::fill(KIT, root, form, values)
}

#[track_caller]
pub fn command(root: &Path, line: &str) {
    aiv_test_support::command(KIT, root, line)
}

#[track_caller]
pub fn listing(root: &Path, form: &str) -> String {
    aiv_test_support::listing(KIT, root, form)
}

#[track_caller]
pub fn refill(root: &Path, form: &str, listing: &str) {
    aiv_test_support::refill(KIT, root, form, listing)
}

#[track_caller]
pub fn acting(root: &Path) {
    aiv_test_support::acting(KIT, root)
}

#[track_caller]
pub fn adding(root: &Path) {
    aiv_test_support::adding(KIT, root)
}

#[track_caller]
pub fn public(root: &Path) {
    aiv_test_support::public(KIT, root)
}

#[track_caller]
pub fn published(root: &Path) {
    aiv_test_support::published(KIT, root)
}

#[track_caller]
pub fn desk(root: &Path) {
    aiv_test_support::desk(KIT, root)
}

pub fn reuse_compiler(command: &mut std::process::Command) {
    if command.get_program() == KIT {
        aiv_test_support::reuse_compiler(command);
    }
}
