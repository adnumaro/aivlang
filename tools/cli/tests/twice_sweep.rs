#![cfg(all(feature = "server", unix))]
//! A check of the comparison itself. It plants one leak after the other where the host stores a
//! record: a private field goes into another field. Somebody who can read the copy and not the
//! source has to stand in a line, and where nobody can there is no line (leaks/sweep.hrl).
mod leaks;
mod projects;
use leaks::*;
use std::path::Path;

/// Every `every`-th copy in this program, and how many of them somebody can notice.
#[track_caller]
fn swept(root: &Path, every: usize) -> String {
    let more = format!("-define(SWEEP_EVERY, {every}).\n{}", include_str!("leaks/sweep.hrl"));
    let tools = faulty(&root.join("tools"), &[
        ("walk_page(<<\"!twice\">>, Records, _) -> {page, <<>>, <<>>, twice(Records)};", "walk_page(<<\"!twice\">>, Records, _) -> {page, <<>>, <<>>, twice_sweep(Records)};"),
        ("twice_sent(World, Person, #{given := Own, intent := Intent}, Typed) ->", "twice_sent(World, Person, #{given := Own, intent := Intent} = Form, Typed) ->"),
        ("commit -> {Name, Next} = get(twice_stored), {stored, Name, Next}", "commit -> {Name, Next} = get(twice_stored), twice_spoil(World, Person, Form, Name, Next)"),
    ], &more);
    let report = report(root, Some(&tools));
    let all: Vec<_> = report["not_shown"].as_array().unwrap().iter().map(|text| text.as_str().unwrap().to_owned()).collect();
    let wrong: Vec<_> = all.iter().filter(|text| text.contains("MISSED") || text.contains("FALSE")).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    let count = all.iter().find_map(|text| text.strip_prefix("a change by ")?.strip_suffix(" that the service stores"));
    count.unwrap_or_else(|| panic!("{report}")).to_owned()
}

#[test]
fn every_copy_in_a_desk_is_told_to_whom_it_goes() {
    assert_eq!(swept(desk().path(), 1), "");
}

#[test]
fn every_copy_in_a_blog_is_told_to_whom_it_goes() {
    assert_eq!(swept(projects::example("blog").path(), 1), "");
}

#[test]
fn copies_among_sixteen_fields_are_told_to_whom_they_go() {
    assert_eq!(swept(wide().path(), 20), "");
}
