//! The file with the root key of a namespace. The Kit makes it and looks at it from outside, and
//! never reads one. The host does, and says what is wrong with it (packages/server/seal.hrl).
use crate::{
    Diagnostic,
    contract::trust,
    database::{self, KEY_FILE},
    devdb,
};
use aiv_transition::{
    show::{self, Name},
    shown,
};
use std::path::{Path, PathBuf};

/// Two valid lines use 133 to 214 bytes, including the separating newline.
const TWO_LINES: std::ops::RangeInclusive<u64> = 133..=214;

/// What such a file says of this namespace, with a new key.
pub(crate) fn line(namespace: &str) -> Result<String, Diagnostic> {
    Ok(format!("{namespace} {}", devdb::random_hex(32)?))
}

/// `aivk key new`. It never prints the key and never writes over a file.
pub(crate) fn new(file: &Path, namespace: &str) -> Result<(), Diagnostic> {
    database::namespace(namespace)?;
    trust::keep(file, &line(namespace)?, |why| Diagnostic::project("P403", why.to_owned()))?;
    show::whole(shown![
        "Created ",
        Name(&file.to_string_lossy()),
        " with the root key of the namespace ",
        Name(namespace),
        ". Only this account can read it."
    ]);
    show::whole("Set AIV_KEY_FILE to its absolute path, and keep a copy apart from the backups of the database. Without this key the records are lost.".into());
    Ok(())
}

/// Look at the file that AIV_KEY_FILE names, before a command of these projects hands its path to
/// the host. What the host refuses is left to it, as a folder is, whose mode is no business of this
/// command. A copy of a worktree or of a submodule can lie on a server without its repository, and the
/// service starts there too. `once` is for a command that takes the first line alone and has nobody
/// else who says that there is a second one.
pub(crate) fn given(projects: &[&Path], once: bool) -> Result<(), Diagnostic> {
    let named = std::env::var_os(KEY_FILE).map(PathBuf::from).filter(|file| file.is_absolute());
    let Some((file, meta)) = named.and_then(|file| Some((file.canonicalize().ok()?, file.metadata().ok()?))).filter(|(_, meta)| meta.is_file()) else {
        return Ok(());
    };
    let shown = file.to_string_lossy();
    for project in projects {
        trust::apart(project, &file, true, |why| {
            Diagnostic::project("P403", format!("{KEY_FILE} names {shown}. {why} Keep the root key in a folder outside, or it goes out with the source."))
        })?;
    }
    if once && TWO_LINES.contains(&meta.len()) {
        show::warn("The file with the root key has a second line. Only aivk migrate and aivk repartition read it. Take it out when they are done, and keep the old key apart from the backups.".into());
    }
    Ok(())
}
