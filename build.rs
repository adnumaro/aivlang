//! Bind scoped edits and approved generation to local compiler sources,
//! even when the package version has not changed. No Git checkout needed.
use sha2::{Digest, Sha256};
use std::{fmt::Write, fs, io, path::Path};

pub(crate) const FILES: &[&str] = &[
    "Cargo.lock",
    "Cargo.toml",
    "build.rs",
    "core/LICENCE",
    "runtime/arm64/machine.gleam",
    "runtime/arm64/mem.aivl",
    "runtime/arm64/numeric.aivl",
    "runtime/arm64/compare.aivl",
    "runtime/arm64/codec.aivl",
    "runtime/arm64/pattern.aivl",
    "runtime/arm64/casefold.aivl",
    "runtime/arm64/grapheme.aivl",
    "runtime/beam/install.sh",
    "runtime/beam/aiv_bridge.erl",
    "runtime/beam/link.escript",
    "runtime/postgres/install-driver.sh",
    "runtime/postgres/mix.exs",
    "runtime/postgres/mix.lock",
    "examples/hello/aiv.toml",
    "examples/hello/src/main.aivl",
    "examples/equations/src/main.aivl",
    "examples/tasks/src/task.aivl",
    "examples/tasks/src/domain.aivl",
    "examples/records/aiv.toml",
    "examples/records/src/domain.aivl",
    "examples/records/src/project.aivl",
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
            || matches!(name.as_str(), "snapshots" | "target" | "deps" | "_build")
        {
            continue;
        }
        if kind.is_dir() {
            // Only explicitly listed driver and adapter inputs belong to the identity.
            if dir != "runtime" {
                sources(root, &relative, paths)?;
            }
        } else if name == "Cargo.toml"
            || matches!(
                name.rsplit_once('.').map(|(_, ext)| ext),
                Some("rs" | "cpp" | "gleam" | "erl" | "hrl" | "escript" | "mjs" | "mts")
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
    fingerprint_for(root, cfg!(feature = "javascript"), &mut watch)
}

pub(crate) fn fingerprint_for(
    root: &Path,
    javascript: bool,
    mut watch: impl FnMut(&str),
) -> io::Result<String> {
    let mut paths: Vec<_> = FILES.iter().map(|p| p.to_string()).collect();
    for dir in ["src", "core", "runtime"] {
        watch(dir);
        sources(root, dir, &mut paths)?;
    }
    if javascript {
        watch("backends/javascript");
        sources(root, "backends/javascript", &mut paths)?;
    }
    paths.sort_unstable();
    let mut hash = Sha256::new();
    hash.update(b"Aiv Kit sources v1\0");
    if javascript {
        hash.update(b"javascript\0");
    }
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
    let digest = fingerprint(Path::new("."), |path| {
        println!("cargo::rerun-if-changed={path}")
    })?;
    println!("cargo::rustc-env=AIV_KIT_SOURCES={digest}");
    Ok(())
}
