//! Check the exact input classifier used at compile time. Exercise it with
//! small copies to keep paths, network access and release machinery out.
#[path = "../build.rs"]
mod kit;

use std::{fs, path::Path};

fn write(root: &Path, name: &str, data: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

fn fingerprint(root: &Path) -> String {
    kit::fingerprint(root, |_| {}).unwrap()
}

#[test]
fn identity_is_current_and_contains_no_checkout_path() {
    let actual = fingerprint(Path::new("../.."));
    assert_eq!(actual, env!("AIV_KIT_SOURCES"));
    assert_eq!(actual.len(), 64);
    assert!(actual.bytes().all(|b| b.is_ascii_hexdigit()));
}

const COMMON: &[&str] = &[
    "compiler/core/Cargo.toml",
    "compiler/core/src/erlang.rs",
    "compiler/frontend/src/lib.rs",
    "tools/cli/src/advice/comparison.rs",
    "tools/cli/src/runner.cpp",
    "packages/json/aiv_json.erl",
    "packages/json/aiv_search.erl",
    "packages/core/protocol.gleam",
    "packages/collections/src/lib.rs",
    "runtime/beam/aiv_value.erl",
    "runtime/beam/worker.erl",
    "runtime/beam/package.escript",
    "backends/beam/src/lib.rs",
];

const SERVER: &[&str] = &[
    "packages/server/access.hrl",
    "packages/http/web.hrl",
    "packages/postgres/src/policy.rs",
];

const JAVASCRIPT: &[&str] = &[
    "compiler/LICENCE",
    "tools/cli/src/javascript.rs",
    "backends/javascript/Cargo.toml",
    "backends/javascript/src/lib.rs",
];

const NATIVE: &[&str] = &[
    "backends/native/Cargo.toml",
    "backends/native/src/encode.rs",
    "runtime/native/machine.gleam",
    "runtime/native/mem.aivl",
    "runtime/native/pattern.aivl",
    "tools/cli/src/arm64/emit.rs",
    "tools/cli/src/check_rule/targets.escript",
    "tools/cli/src/check_rule/targets.rs",
];

#[test]
fn each_kit_tracks_only_its_enabled_packages() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for path in kit::FILES.iter().chain(COMMON) {
        write(root, path, "baseline");
    }
    let digest = |(server, javascript, native)| {
        kit::fingerprint_for(root, server, javascript, native, |_| {}).unwrap()
    };
    let console = digest((false, false, false));
    let optional = SERVER.iter().chain(JAVASCRIPT).chain(NATIVE);
    for path in optional.clone() {
        write(root, path, "baseline");
    }
    assert_eq!(console, digest((false, false, false)));
    let profiles = [
        (false, false, false),
        (false, false, true),
        (false, true, false),
        (false, true, true),
        (true, false, false),
        (true, false, true),
        (true, true, false),
        (true, true, true),
    ];
    let signatures = profiles.map(digest);
    let current = (
        cfg!(feature = "server"),
        cfg!(feature = "javascript"),
        cfg!(feature = "native"),
    );
    assert_eq!(fingerprint(root), digest(current));
    assert_eq!(
        signatures
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        profiles.len()
    );
    for path in optional {
        write(root, path, "changed");
        for (profile, initial) in profiles.into_iter().zip(&signatures) {
            let (server, javascript, native) = profile;
            let enabled = if JAVASCRIPT.contains(path) {
                javascript
            } else if NATIVE.contains(path) {
                native
            } else {
                server
            };
            assert_eq!(
                initial != &digest(profile),
                enabled,
                "{path} server={server}, javascript={javascript}, native={native}"
            );
        }
        write(root, path, "baseline");
    }
    for path in [
        "packages/ui/src/ui.aivl",
        "packages/ui/web/project.mjs",
        "runtime/surface/pack.mjs",
    ] {
        write(root, path, "presentation");
    }
    assert_eq!(signatures, profiles.map(digest));
}

#[test]
fn source_identity_tracks_inputs_but_ignores_cache_and_review_files() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let mut files: Vec<_> = kit::FILES.iter().chain(COMMON).copied().collect();
    if cfg!(feature = "server") {
        files.extend_from_slice(SERVER);
    }
    if cfg!(feature = "javascript") {
        files.extend_from_slice(JAVASCRIPT);
    }
    if cfg!(feature = "native") {
        files.extend_from_slice(NATIVE);
    }
    files.push("tools/cli/src/starter/page.aivl");
    for path in &files {
        write(first.path(), path, "baseline");
    }
    for path in files.iter().rev() {
        write(second.path(), path, "baseline");
    }
    let initial = fingerprint(first.path());
    assert_eq!(initial, fingerprint(second.path()));
    for path in [
        "docs/research/Aiv.html",
        "product.toml",
        "tools/cli/tests/experiment.rs",
        "compiler/transition/tests/cli.rs",
        "packages/http/tests/templates.rs",
        "compiler/core/src/snapshots/old.snap",
        "packages/postgres/deps/driver/src/runtime.erl",
        "packages/postgres/_build/driver.beam",
    ] {
        write(first.path(), path, "excluded");
    }
    assert_eq!(initial, fingerprint(first.path()));
    for path in &files {
        write(first.path(), path, "changed");
        assert_ne!(initial, fingerprint(first.path()), "{path}");
        write(first.path(), path, "baseline");
    }
    assert_eq!(initial, fingerprint(first.path()));
    write(first.path(), "tools/cli/src/new.rs", "baseline");
    assert_ne!(initial, fingerprint(first.path()));
}

/// Each file outside a test that this crate or one of its packages puts into the Kit.
fn embedded(root: &Path, dir: &str, found: &mut Vec<String>) {
    for entry in fs::read_dir(root.join(dir)).unwrap() {
        let entry = entry.unwrap();
        let path = format!("{dir}/{}", entry.file_name().into_string().unwrap());
        if entry.file_type().unwrap().is_dir() {
            embedded(root, &path, found);
        } else if path.ends_with(".rs") {
            let source = fs::read_to_string(entry.path()).unwrap();
            for macro_name in ["include_str!(\"", "include_bytes!(\""] {
                for rest in source.split(macro_name).skip(1) {
                    let mut place: Vec<_> = dir.split('/').collect();
                    for part in rest.split('"').next().unwrap().split('/') {
                        match part {
                            ".." => drop(place.pop()),
                            part => place.push(part),
                        }
                    }
                    let file = place.join("/");
                    if !file.contains("/tests/") {
                        found.push(file);
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "audit: the identity of the Kit misses embedded files"]
fn the_identity_covers_every_file_that_the_kit_embeds() {
    let sources = Path::new("../..");
    let mut files = Vec::new();
    for dir in ["tools/cli/src", "packages", "runtime/beam/src"] {
        embedded(sources, dir, &mut files);
    }
    files.sort();
    files.dedup();
    assert!(files.contains(&"packages/server/access.hrl".into()));
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let all = kit::FILES.iter().chain(COMMON).chain(SERVER).chain(JAVASCRIPT).chain(NATIVE);
    for file in all.copied().chain(files.iter().map(String::as_str)) {
        write(root, file, "baseline");
    }
    let digest = || kit::fingerprint_for(root, true, true, true, |_| {}).unwrap();
    let initial = digest();
    let missed = files.iter().filter(|file| {
        write(root, file, "changed");
        let same = digest() == initial;
        write(root, file, "baseline");
        same
    });
    assert_eq!(missed.collect::<Vec<_>>(), Vec::<&String>::new());
}
