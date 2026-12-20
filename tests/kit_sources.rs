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
    let actual = fingerprint(Path::new("."));
    assert_eq!(actual, env!("AIV_KIT_SOURCES"));
    assert_eq!(actual.len(), 64);
    assert!(actual.bytes().all(|b| b.is_ascii_hexdigit()));
}

#[test]
fn only_the_javascript_kit_tracks_the_optional_emitter() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for path in kit::FILES {
        write(root, path, "baseline");
    }
    write(root, "src/main.rs", "baseline");
    let digest = |enabled| kit::fingerprint_for(root, enabled, |_| {}).unwrap();
    let plain = digest(false);
    for path in [
        "backends/javascript/Cargo.toml",
        "backends/javascript/src/lib.rs",
    ] {
        write(root, path, "baseline");
    }
    let client = digest(true);
    assert_ne!(plain, client);
    write(root, "packages/ui/web/project.mjs", "presentation");
    assert_eq!(client, digest(true));
    write(root, "backends/javascript/src/lib.rs", "new emitter");
    assert_ne!(client, digest(true));
    assert_eq!(plain, digest(false));
}

#[test]
fn source_identity_tracks_inputs_but_ignores_cache_and_review_files() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let files = [
        "core/compiler/Cargo.toml",
        "core/compiler/src/erlang.rs",
        "src/advice/comparison.rs",
        "runtime/aiv_json.erl",
        "runtime/worker.erl",
        "runtime/package.escript",
        "runtime/access.hrl",
        "runtime/protocol.gleam",
        "src/runner.cpp",
    ];
    if cfg!(feature = "javascript") {
        for root in [first.path(), second.path()] {
            write(root, "backends/javascript/src/lib.rs", "baseline");
        }
    }
    for path in kit::FILES.iter().chain(&files) {
        write(first.path(), path, "baseline");
    }
    for path in files.iter().chain(kit::FILES).rev() {
        write(second.path(), path, "baseline");
    }
    let initial = fingerprint(first.path());
    assert_eq!(initial, fingerprint(second.path()));
    for path in [
        "docs/research/Aiv.html",
        "product.toml",
        "tests/experiment.rs",
        "core/compiler/src/snapshots/old.snap",
        "runtime/postgres/deps/driver/src/runtime.erl",
        "runtime/postgres/_build/driver.beam",
    ] {
        write(first.path(), path, "excluded");
    }
    assert_eq!(initial, fingerprint(first.path()));
    for path in kit::FILES.iter().chain(&files) {
        write(first.path(), path, "changed");
        assert_ne!(initial, fingerprint(first.path()), "{path}");
        write(first.path(), path, "baseline");
    }
    assert_eq!(initial, fingerprint(first.path()));
    write(first.path(), "src/new.rs", "baseline");
    assert_ne!(initial, fingerprint(first.path()));
}
