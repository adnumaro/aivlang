//! The files of a program as one key signed them last, beside that key. A seal has
//! their digests only, and nobody can read a digest. An author cannot write here,
//! and the Kit does not believe it either: a text counts if it has the digest in
//! the last seal that this key signed. Deleting the folder is always safe. A review
//! then asks to open each file. No recorded reply is copied here.
use super::Program;
use crate::{Diagnostic, runtime::shape_id};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

pub struct Kept {
    /// The last seal that the key signed for this contract.
    seal: PathBuf,
    folder: PathBuf,
}

/// Write a file that only this account reads.
fn private(path: &Path, text: &str) -> io::Result<()> {
    let folder = path.parent().expect("a folder");
    let mut new = tempfile::NamedTempFile::new_in(folder)?;
    io::Write::write_all(&mut new, text.as_bytes())?;
    new.persist(path).map_err(|e| e.error)?;
    Ok(())
}

impl Kept {
    /// `file` is the place for the seal. The texts go beside it.
    pub fn at(file: PathBuf) -> Self {
        let mut folder = file.clone().into_os_string();
        folder.push(".files");
        Self {
            seal: file,
            folder: folder.into(),
        }
    }

    pub fn seal(&self) -> Option<String> {
        fs::read_to_string(&self.seal).ok()
    }

    pub fn file(&self, digest: &str) -> String {
        self.folder.join(digest).to_string_lossy().into()
    }

    pub fn text(&self, digest: &str) -> Option<String> {
        let text = fs::read_to_string(self.folder.join(digest)).ok()?;
        (shape_id(&text) == digest).then_some(text)
    }

    /// Keep what was signed now, and nothing that was signed before.
    pub fn keep(&self, seal: &str, program: &Program) -> Result<(), Diagnostic> {
        let mut folder = fs::DirBuilder::new();
        folder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
        folder.create(&self.folder)?;
        #[cfg(unix)]
        fs::set_permissions(
            &self.folder,
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        )?;
        let mut own = BTreeSet::new();
        for text in program.texts.values() {
            let digest = shape_id(text);
            if self.text(&digest).is_none() {
                private(&self.folder.join(&digest), text)?;
            }
            own.insert(digest);
        }
        private(&self.seal, seal)?;
        for entry in fs::read_dir(&self.folder)? {
            let entry = entry?;
            if !own.contains(&*entry.file_name().to_string_lossy()) {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
}
