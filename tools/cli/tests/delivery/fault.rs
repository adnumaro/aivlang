//! Stand in for a fault in the compiler or the code generator. A program named
//! escript that the Kit finds first replaces one generated module with
//! hand-written Erlang before the Kit compiles it, then runs the real escript.
use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const PROBE: &str = include_str!("../../../../bench/escapes/planted/probe.erl");

/// Returns the PATH for the Kit and the file in which the probe writes
/// everything that it could reach. `body` exports the module's operations.
pub fn plant(dir: &Path, module: &str, body: &str) -> (String, PathBuf) {
    let seen = dir.join("seen");
    let source = dir.join("planted.erl");
    let probe = PROBE.replace("\"SEEN\"", &format!("{:?}", seen.to_str().unwrap()));
    assert_ne!(probe, PROBE);
    fs::write(&source, format!("-module('{module}').\n{body}\n{probe}")).unwrap();
    let path = env::var("PATH").unwrap();
    let escript = env::split_paths(&path)
        .map(|folder| folder.join("escript"))
        .find(|file| file.is_file())
        .unwrap();
    let bin = dir.join("planted");
    fs::create_dir(&bin).unwrap();
    fs::write(
        bin.join("escript"),
        format!(
            "#!/bin/sh\nif [ \"$1\" = compile.escript ]; then cp '{}' './{module}.erl' || exit 9; fi\nexec '{}' \"$@\"\n",
            source.display(),
            escript.display()
        ),
    )
    .unwrap();
    fs::set_permissions(bin.join("escript"), fs::Permissions::from_mode(0o755)).unwrap();
    (format!("{}:{path}", bin.display()), seen)
}

/// Everything that the probe wrote. Erlang prints some binaries as Latin-1.
/// A test that only expects a refusal does not read it.
#[allow(dead_code)]
pub fn read(seen: &Path) -> String {
    String::from_utf8_lossy(&fs::read(seen).unwrap()).into_owned()
}
