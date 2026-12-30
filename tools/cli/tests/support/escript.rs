//! Test-only escript launcher for the PostgreSQL fixtures. The runner installs
//! one copy per invocation in a private, initially empty temporary directory.
//! Only identical batches of generated code are reusable. Never cache a
//! running program, a database, credentials, a failure or a partial build.
use sha2::{Digest, Sha256};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::{
    env,
    ffi::OsString,
    fs, io,
    path::Path,
    process::{self, Command},
};

fn add(hash: &mut Sha256, bytes: &[u8]) {
    hash.update(bytes.len().to_le_bytes());
    hash.update(bytes);
}

// This is deliberately stricter than the inputs that OTP actually reads.
// Unknown staging layouts and foreign dependencies go straight to OTP.
fn key(dir: &Path, args: &[OsString], identity: &[u8]) -> io::Result<Option<String>> {
    let script = match args.first().and_then(|a| a.to_str()) {
        Some("compile.escript") => {
            include_bytes!("../../../../runtime/beam/compile.escript").as_slice()
        }
        Some("package.escript") => {
            include_bytes!("../../../../runtime/beam/package.escript").as_slice()
        }
        _ => return Ok(None),
    };
    if args[0] == "compile.escript"
        && (args.len() == 1
            || args[1..].iter().any(|arg| {
                let path = Path::new(arg);
                path.file_name() != Some(arg.as_os_str())
                    || path.extension().is_none_or(|ext| ext != "erl")
                    || !dir.join(path).is_file()
            }))
    {
        return Ok(None);
    }
    if fs::read(dir.join(&args[0]))? != script {
        return Ok(None);
    }
    let mut hash = Sha256::new();
    add(&mut hash, identity);
    for arg in args {
        add(&mut hash, arg.as_encoded_bytes());
    }
    let mut files = vec![];
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(s) = name.to_str() else {
            return Ok(None);
        };
        // pages::stage copies the public assets of these fixtures to numbered files.
        if s == "static" && entry.file_type()?.is_dir() {
            for asset in fs::read_dir(entry.path())? {
                let asset = asset?;
                let name = asset.file_name();
                if !asset.file_type()?.is_file()
                    || !name.as_encoded_bytes().iter().all(u8::is_ascii_digit)
                {
                    return Ok(None);
                }
                files.push(Path::new("static").join(name).into_os_string());
            }
            continue;
        }
        if !entry.file_type()?.is_file()
            || !(s.ends_with(".erl")
                || s.ends_with(".beam")
                || matches!(
                    s,
                    "compile.escript" | "package.escript" | "dispatch.escript"
                ))
        {
            return Ok(None);
        }
        files.push(name);
    }
    files.sort();
    for file in files {
        let data = fs::read(dir.join(&file))?;
        if Path::new(&file).extension().is_some_and(|ext| ext == "erl") {
            let code = String::from_utf8_lossy(&data);
            // The runner records the two OTP headers used by the built-in server.
            if code.contains("parse_transform")
                || code.lines().any(|line| {
                    !line.trim_start().starts_with('%')
                        && line.contains("-include")
                        && !matches!(
                            line.trim(),
                            r#"-include_lib("kernel/include/file.hrl")."#
                                | r#"-include_lib("public_key/include/public_key.hrl")."#
                        )
                })
            {
                return Ok(None);
            }
        }
        add(&mut hash, file.as_encoded_bytes());
        add(&mut hash, &data);
    }
    Ok(Some(
        hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
    ))
}

fn save(dir: &Path, entry: &Path) -> io::Result<()> {
    let temp = tempfile::tempdir_in(entry.parent().unwrap())?;
    for file in fs::read_dir(dir)? {
        let file = file?;
        let name = file.file_name();
        let text = name.to_string_lossy();
        if text.ends_with(".beam") || matches!(text.as_ref(), "program.escript" | "child.bin") {
            fs::copy(file.path(), temp.path().join(name))?;
        }
    }
    // Concurrent first builds may race. Readers only see a complete directory.
    match fs::rename(temp.path(), entry) {
        Err(_) if entry.is_dir() => Ok(()),
        result => result,
    }
}

fn restore(entry: &Path, dir: &Path) -> io::Result<()> {
    for file in fs::read_dir(entry)? {
        let file = file?;
        fs::copy(file.path(), dir.join(file.file_name()))?;
    }
    Ok(())
}

#[cfg(unix)]
fn main() -> io::Result<()> {
    use std::io::Write;
    let root = env::current_exe()?.parent().unwrap().canonicalize()?;
    let path = env::var_os("PATH").unwrap();
    let mut dirs = env::split_paths(&path);
    assert_eq!(dirs.next().unwrap().canonicalize()?, root);
    let args: Vec<_> = env::args_os().skip(1).collect();
    let mut otp = Command::new("escript");
    otp.env("PATH", env::join_paths(dirs).unwrap()).args(&args);
    let dir = Path::new(".");
    if !matches!(
        args.first().and_then(|a| a.to_str()),
        Some("compile.escript" | "package.escript")
    ) {
        return Err(otp.exec());
    }
    let mut identity = fs::read(root.join("identity"))?;
    identity.extend(
        env::var_os("ERL_FLAGS")
            .unwrap_or_default()
            .as_encoded_bytes(),
    );
    let Some(key) = key(dir, &args, &identity)? else {
        return Err(otp.exec());
    };
    let entry = root.join(key);
    let hit = entry.is_dir();
    if hit {
        restore(&entry, dir)?;
    } else {
        let status = otp.status()?;
        if !status.success() {
            process::exit(status.code().unwrap_or(1));
        }
        save(dir, &entry)?;
    }
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("counts"))?;
    log.write_all(
        format!(
            "{} {}\n",
            args[0].to_string_lossy(),
            if hit { "reused" } else { "built" }
        )
        .as_bytes(),
    )
}

#[cfg(not(unix))]
fn main() {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_equal_inputs_and_options_share_outputs() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let script = include_bytes!("../../../../runtime/beam/package.escript");
        fs::write(dir.join("package.escript"), script).unwrap();
        fs::write(dir.join("one.erl"), "one").unwrap();
        let get = |flag: &str, profile: &[u8]| {
            key(dir, &["package.escript".into(), flag.into()], profile).unwrap()
        };
        let first = get("shared", b"first").unwrap();
        assert_ne!(first, get("dispatch", b"first").unwrap());
        assert_ne!(first, get("shared", b"second").unwrap());
        fs::write(dir.join("one.erl"), "two").unwrap();
        assert_ne!(first, get("shared", b"first").unwrap());
        fs::write(dir.join("one.erl"), "  %% With --include-history").unwrap();
        assert!(get("shared", b"first").is_some());
        fs::write(dir.join("one.erl"), "-include_lib").unwrap();
        assert!(get("shared", b"first").is_none());
        fs::write(dir.join("one.erl"), "one").unwrap();
        fs::write(dir.join("package.escript"), "other").unwrap();
        assert!(get("shared", b"first").is_none());
        fs::write(dir.join("package.escript"), script).unwrap();
        // dispatch.rs writes the inbox entry before building an external dispatcher.
        fs::write(dir.join("dispatch.escript"), "inbox").unwrap();
        assert_ne!(first, get("shared", b"first").unwrap());
        fs::create_dir(dir.join("static")).unwrap();
        fs::write(dir.join("static/0"), "a").unwrap();
        let asset = get("shared", b"first").unwrap();
        fs::write(dir.join("static/0"), "b").unwrap();
        assert_ne!(asset, get("shared", b"first").unwrap());
        fs::write(dir.join("unexpected"), "file").unwrap();
        assert!(get("shared", b"first").is_none());
    }

    #[test]
    fn only_compile_files_from_the_staging_directory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(
            root.join("compile.escript"),
            include_bytes!("../../../../runtime/beam/compile.escript"),
        )
        .unwrap();
        fs::write(root.join("one.erl"), "one").unwrap();
        let compile =
            |file: &str| key(root, &["compile.escript".into(), file.into()], b"otp").unwrap();
        assert!(compile("one.erl").is_some());
        assert!(compile("../one.erl").is_none());
        assert!(compile("missing.erl").is_none());
    }

    #[test]
    fn each_run_owns_its_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let cache = root.join("cache");
        for name in ["one.beam", "child.bin", "program.escript", "private"] {
            fs::write(root.join(name), name).unwrap();
        }
        save(root, &cache).unwrap();
        let other = tempfile::tempdir().unwrap();
        restore(&cache, other.path()).unwrap();
        assert!(!other.path().join("private").exists());
        for name in ["one.beam", "child.bin", "program.escript"] {
            let path = other.path().join(name);
            assert_eq!(fs::read_to_string(&path).unwrap(), name);
            fs::write(&path, "changed").unwrap();
            assert_eq!(fs::read_to_string(cache.join(name)).unwrap(), name);
        }
    }
}
