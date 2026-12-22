//! Stand in for a fault in the compiler or the code generator. A program named
//! erlc that the Kit finds first replaces one generated module with
//! hand-written Erlang, then runs the real compiler.
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const PROBE: &str = include_str!("../../../../bench/escapes/credential/probe.erl");

/// Returns the PATH for the Kit and the file in which the probe writes
/// everything that it could reach. `body` exports the module's operations.
pub fn plant(dir: &Path, module: &str, body: &str) -> (String, PathBuf) {
    let seen = dir.join("seen");
    let source = dir.join("planted.erl");
    let probe = PROBE.replace("\"SEEN\"", &format!("{:?}", seen.to_str().unwrap()));
    assert_ne!(probe, PROBE);
    fs::write(&source, format!("-module('{module}').\n{body}\n{probe}")).unwrap();
    let path = env::var("PATH").unwrap();
    let erlc = env::split_paths(&path)
        .map(|folder| folder.join("erlc"))
        .find(|file| file.is_file())
        .unwrap();
    let bin = dir.join("planted");
    fs::create_dir(&bin).unwrap();
    fs::write(
        bin.join("erlc"),
        format!(
            "#!/bin/sh\ncp '{}' './{module}.erl' && exec '{}' \"$@\"\n",
            source.display(),
            erlc.display()
        ),
    )
    .unwrap();
    fs::set_permissions(bin.join("erlc"), fs::Permissions::from_mode(0o755)).unwrap();
    (format!("{}:{path}", bin.display()), seen)
}

/// Everything that the probe wrote. Erlang prints some binaries as Latin-1.
pub fn read(seen: &Path) -> String {
    String::from_utf8_lossy(&fs::read(seen).unwrap()).into_owned()
}

/// The bytes of a hexadecimal key as Erlang prints a binary.
pub fn printed(hex: &str) -> String {
    let bytes: Vec<_> = (0..hex.len() / 2)
        .map(|i| {
            u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)
                .unwrap()
                .to_string()
        })
        .collect();
    bytes.join(",")
}
