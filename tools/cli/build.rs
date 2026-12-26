//! Bind scoped edits and approved generation to local compiler sources,
//! even when the package version has not changed. No Git checkout needed.
use sha2::{Digest, Sha256};
use std::{fmt::Write, fs, io, path::Path};

pub(crate) const FILES: &[&str] = &[
    "Cargo.lock",
    "Cargo.toml",
    "tools/cli/build.rs",
    "tools/cli/Cargo.toml",
    "packages/adapters/install.sh",
    "packages/ui/src/browser.mjs",
    "packages/ui/src/cursors.mjs",
    "packages/ui/src/draft.mjs",
    "packages/ui/src/live.aivl",
    "packages/ui/src/ui.aivl",
    "examples/hello/aiv.toml",
    "examples/hello/src/main.aivl",
    "examples/equations/src/main.aivl",
    "examples/tasks/src/task.aivl",
    "examples/tasks/src/domain.aivl",
    "examples/records/aiv.toml",
    "examples/records/src/domain.aivl",
    "examples/records/src/project.aivl",
    "examples/editor/aiv.toml",
    "examples/editor/src/domain.aivl",
    "examples/editor/src/page.aivl",
    "examples/editor/src/screen.aivl",
];

fn sources(root: &Path, dir: &str, paths: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(root.join(dir))? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| io::ErrorKind::InvalidData)?;
        let relative = format!("{dir}/{name}");
        let kind = entry.file_type()?;
        if name.starts_with('.')
            || matches!(
                name.as_str(),
                "snapshots" | "target" | "deps" | "_build" | "node_modules"
            )
        {
            continue;
        }
        if kind.is_dir() {
            // A crate owns its source tree, templates and top-level runtime files.
            if !dir.contains('/')
                || dir.contains("/src")
                || dir.ends_with("/templates")
                || matches!(name.as_str(), "src" | "templates")
            {
                sources(root, &relative, paths)?;
            }
        } else if name == "Cargo.toml"
            || matches!(
                name.rsplit_once('.').map(|(_, ext)| ext),
                Some("rs" | "cpp" | "gleam" | "erl" | "hrl" | "escript" | "mjs" | "mts" | "aivl")
            )
        {
            if !kind.is_file() {
                return Err(io::Error::other("Expected a regular compiler source file"));
            }
            paths.push(relative);
        }
    }
    Ok(())
}

pub(crate) fn fingerprint(root: &Path, mut watch: impl FnMut(&str)) -> io::Result<String> {
    fingerprint_for(
        root,
        cfg!(feature = "server"),
        cfg!(feature = "javascript"),
        cfg!(feature = "native"),
        &mut watch,
    )
}

pub(crate) fn fingerprint_for(
    root: &Path,
    server: bool,
    javascript: bool,
    native: bool,
    mut watch: impl FnMut(&str),
) -> io::Result<String> {
    let mut paths: Vec<_> = FILES.iter().map(|p| p.to_string()).collect();
    for dir in [
        "tools/cli/src",
        "compiler",
        "backends/beam",
        "packages/adapters",
        "packages/collections",
        "packages/core",
        "packages/json",
        "packages/outbound",
        "runtime/beam",
    ] {
        watch(dir);
        sources(root, dir, &mut paths)?;
    }
    if server {
        for dir in ["packages/http", "packages/server", "packages/postgres"] {
            watch(dir);
            sources(root, dir, &mut paths)?;
        }
    }
    if native {
        for dir in ["backends/native", "runtime/native"] {
            watch(dir);
            sources(root, dir, &mut paths)?;
        }
    } else {
        paths.retain(|p| {
            !p.starts_with("tools/cli/src/arm64/")
                && !p.starts_with("tools/cli/src/check_rule/targets.")
        });
    }
    if javascript {
        watch("compiler/LICENCE");
        paths.push("compiler/LICENCE".to_string());
        watch("backends/javascript");
        sources(root, "backends/javascript", &mut paths)?;
    } else {
        paths.retain(|p| p != "tools/cli/src/javascript.rs");
    }
    paths.sort_unstable();
    let mut hash = Sha256::new();
    hash.update(b"Aiv Kit sources v5\0");
    hash.update([u8::from(server), u8::from(javascript), u8::from(native)]);
    for path in paths {
        if FILES.contains(&path.as_str()) {
            watch(&path);
        }
        let bytes = fs::read(root.join(&path))?;
        for field in [path.as_bytes(), &bytes] {
            hash.update((field.len() as u64).to_be_bytes());
            hash.update(field);
        }
    }
    let mut digest = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(&mut digest, "{byte:02x}").unwrap();
    }
    Ok(digest)
}

#[cfg(not(test))]
fn main() -> io::Result<()> {
    let digest = fingerprint(Path::new("../.."), |path| {
        println!("cargo::rerun-if-changed=../../{path}")
    })?;
    println!("cargo::rustc-env=AIV_KIT_SOURCES={digest}");
    Ok(())
}
