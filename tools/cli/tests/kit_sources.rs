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
    "packages/core/protocol.gleam",
    "packages/collections/src/lib.rs",
    "runtime/beam/worker.erl",
    "runtime/beam/package.escript",
    "runtime/arm64/pattern.aivl",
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

#[test]
fn each_kit_tracks_only_its_enabled_packages() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for path in kit::FILES.iter().chain(COMMON) {
        write(root, path, "baseline");
    }
    let digest = |server, js| kit::fingerprint_for(root, server, js, |_| {}).unwrap();
    let console = digest(false, false);
    for path in kit::SERVER_FILES.iter().chain(SERVER).chain(JAVASCRIPT) {
        write(root, path, "baseline");
    }
    assert_eq!(console, digest(false, false));
    let profiles = [(false, false), (true, false), (false, true), (true, true)];
    let signatures = profiles.map(|(server, js)| digest(server, js));
    assert_eq!(
        signatures
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        profiles.len()
    );
    for path in kit::SERVER_FILES.iter().chain(SERVER).chain(JAVASCRIPT) {
        write(root, path, "changed");
        for ((server, js), initial) in profiles.into_iter().zip(&signatures) {
            let enabled = if JAVASCRIPT.contains(path) {
                js
            } else {
                server
            };
            assert_eq!(
                initial != &digest(server, js),
                enabled,
                "{path} server={server}, javascript={js}"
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
    assert_eq!(signatures, profiles.map(|(server, js)| digest(server, js)));
}

#[test]
fn source_identity_tracks_inputs_but_ignores_cache_and_review_files() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let mut files: Vec<_> = kit::FILES.iter().chain(COMMON).copied().collect();
    if cfg!(feature = "server") {
        files.extend_from_slice(kit::SERVER_FILES);
        files.extend_from_slice(SERVER);
    }
    if cfg!(feature = "javascript") {
        files.extend_from_slice(JAVASCRIPT);
    }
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
