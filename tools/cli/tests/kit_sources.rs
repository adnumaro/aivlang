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

#[test]
fn source_identity_tracks_inputs_but_ignores_cache_and_review_files() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let files = [
        "compiler/core/Cargo.toml",
        "compiler/core/src/erlang.rs",
        "tools/cli/src/advice/comparison.rs",
        "packages/json/aiv_json.erl",
        "runtime/beam/worker.erl",
        "runtime/beam/package.escript",
        "packages/server/access.hrl",
        "packages/core/protocol.gleam",
        "backends/beam/src/lib.rs",
        "compiler/frontend/src/lib.rs",
        "packages/http/web.hrl",
        "packages/postgres/src/policy.rs",
        "tools/cli/src/runner.cpp",
        #[cfg(feature = "native")]
        "backends/native/Cargo.toml",
        #[cfg(feature = "native")]
        "backends/native/src/encode.rs",
        #[cfg(feature = "native")]
        "runtime/native/machine.gleam",
        #[cfg(feature = "native")]
        "runtime/native/mem.aivl",
        #[cfg(feature = "native")]
        "tools/cli/src/arm64/emit.rs",
    ];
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
        #[cfg(not(feature = "native"))]
        "backends/native/src/encode.rs",
        #[cfg(not(feature = "native"))]
        "runtime/native/mem.aivl",
        #[cfg(not(feature = "native"))]
        "tools/cli/src/arm64/emit.rs",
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
    for path in kit::FILES.iter().chain(&files) {
        write(first.path(), path, "changed");
        assert_ne!(initial, fingerprint(first.path()), "{path}");
        write(first.path(), path, "baseline");
    }
    assert_eq!(initial, fingerprint(first.path()));
    write(first.path(), "tools/cli/src/new.rs", "baseline");
    assert_ne!(initial, fingerprint(first.path()));
}
