//! What a check has found out, in the account of whoever ran it. A project can come from somebody
//! else with anything in it, so nothing of this is ever read from the project. Each file has the
//! digest of everything that decides its content as its name. Without a folder that only its owner
//! can open, as in a sandbox, nothing is kept and every command does all of its work.
use std::{fs, io::Write, path::PathBuf, time::Duration};

/// A file that nobody has written again for so long goes with the next one that comes.
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

#[cfg(unix)]
fn folder() -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let named = |name| {
        let path = std::env::var_os(name).map(PathBuf::from);
        path.filter(|path| path.is_absolute())
    };
    let all = named("XDG_CACHE_HOME").or_else(|| Some(named("HOME")?.join(".cache")))?;
    let own = all.join("aivk");
    let mut new = fs::DirBuilder::new();
    new.recursive(true).mode(0o700).create(&own).ok()?;
    let meta = own.symlink_metadata().ok()?;
    (meta.is_dir() && meta.permissions().mode() & 0o077 == 0).then_some(own)
}

// Nothing says here who can open a folder.
#[cfg(not(unix))]
fn folder() -> Option<PathBuf> {
    None
}

pub(crate) fn read(name: &str) -> Option<String> {
    fs::read_to_string(folder()?.join(name)).ok()
}

/// Measurements and evaluated styles are reusable only as a complete record
/// belonging to these inputs. Discard a partial or misplaced record.
pub(crate) fn record<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
    let text = read(key)?;
    let (sum, body) = text.split_once('\n')?;
    if sum != crate::runtime::shape_id(&format!("{key}{body}")) {
        return None;
    }
    serde_json::from_str(body).ok()
}

pub(crate) fn save_record(key: &str, body: &str) {
    let sum = crate::runtime::shape_id(&format!("{key}{body}"));
    write(key, &format!("{sum}\n{body}"));
}

#[cfg(feature = "server")]
pub(crate) fn forget(key: &str) {
    if let Some(dir) = folder() {
        let _ = fs::remove_file(dir.join(key));
    }
}

/// Two commands can run at once, so the file appears whole or not at all.
pub(crate) fn write(name: &str, text: &str) {
    let write = |own: PathBuf| -> std::io::Result<()> {
        for old in fs::read_dir(&own)?.flatten() {
            let age = old.metadata()?.modified()?.elapsed().unwrap_or_default();
            if age > KEPT {
                fs::remove_file(old.path())?;
            }
        }
        let mut file = tempfile::NamedTempFile::new_in(&own)?;
        file.write_all(text.as_bytes())?;
        file.persist(own.join(name))?;
        Ok(())
    };
    // The next command does the work again then.
    let _ = folder().map(write);
}
