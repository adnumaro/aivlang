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
    let (wrong, count) = sweep(root, every, &[]);
    assert!(wrong.is_empty(), "{wrong:#?}");
    count
}

/// The copies that the comparison told to nobody, to too few or for nothing, and how many it had.
/// `faults` go into the comparison itself.
fn sweep(root: &Path, every: usize, faults: &[(&str, &str)]) -> (Vec<String>, String) {
    let more = format!("-define(SWEEP_EVERY, {every}).\n{}", include_str!("leaks/sweep.hrl"));
    let changes = [&[
        ("walk_page(<<\"!twice\">>, Records, _) -> {page, <<>>, <<>>, twice(Records)};", "walk_page(<<\"!twice\">>, Records, _) -> {page, <<>>, <<>>, twice_sweep(Records)};"),
        ("twice_sent(World, Person, #{given := Own, intent := Intent}, Typed) ->", "twice_sent(World, Person, #{given := Own, intent := Intent} = Form, Typed) ->"),
        ("commit -> {Name, Next} = get(twice_stored), {stored, Name, Next}", "commit -> {Name, Next} = get(twice_stored), twice_spoil(World, Person, Form, Name, Next)"),
    ][..], faults].concat();
    let tools = faulty(&root.join("tools"), &changes, &more);
    let report = report(root, Some(&tools));
    // The walk quotes each text that is no name, and says of other things too that it did not see them.
    let all: Vec<_> = report["not_shown"].as_array().unwrap().iter().map(|text| text.as_str().unwrap().to_owned()).collect();
    let count = all.iter().find_map(|text| text.strip_prefix("a change by ")?.strip_suffix(" that the service stores"));
    let count = count.filter(|text| text.contains(" copies tried, ")).unwrap_or_else(|| panic!("{report}")).to_owned();
    (all.into_iter().filter(|text| text.contains("MISSED: ") || text.contains("FALSE: ")).collect(), count)
}

#[test]
fn every_copy_in_a_desk_is_told_to_whom_it_goes() {
    assert_eq!(swept(desk().path(), 1), "96 of 96 copies tried, 34 that somebody can notice");
}

#[test]
fn every_copy_in_a_blog_is_told_to_whom_it_goes() {
    assert_eq!(swept(projects::example("blog").path(), 1), "181 of 181 copies tried, 3 that somebody can notice");
}

#[test]
fn copies_among_sixteen_fields_are_told_to_whom_they_go() {
    assert_eq!(swept(wide().path(), 13), "132 of 1728 copies tried, 51 that somebody can notice");
}

/// The check fails if the comparison names only the first of those who learn something, and if it
/// tells people what they have done with their own field.
#[test]
fn the_check_finds_a_comparison_that_is_wrong() {
    let first = ("{Answers ++ Replaced ++ Learns ++ ", "{Answers ++ Replaced ++ lists:sublist(Learns, 1) ++ ");
    let (wrong, _) = sweep(desk().path(), 5, &[first]);
    assert!(!wrong.is_empty() && wrong.iter().all(|text| text.contains("MISSED: ")), "{wrong:#?}");
    let own = ("Mine = [Which || Knows, ", "Mine = [Which || Knows, false, ");
    let (wrong, _) = sweep(desk().path(), 1, &[own]);
    assert!(!wrong.is_empty() && wrong.iter().all(|text| text.contains("FALSE: ")), "{wrong:#?}");
}
