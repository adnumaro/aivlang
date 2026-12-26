//! What each function did when a command last accepted the project, so that the Kit can ask
//! about an effect that an edit gave to a function. It holds digests and grants nothing.
//! Without it, or with one that the Kit cannot use, there is no question and no error.
use crate::{Effects, effects::Notice, project::Checked};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io::Write, path::Path};

const FILE: &str = ".checked";
type Entry = [u8; 32];

/// One digest for each function, and one for each function with one of its effects.
#[derive(PartialEq)]
pub(crate) struct Record(BTreeSet<Entry>);

/// Another version of the Kit finds nothing that it knows.
fn entry(function: &str, effect: Option<&str>) -> Entry {
    let mut hash = Sha256::new();
    for part in [env!("CARGO_PKG_VERSION"), function]
        .into_iter()
        .chain(effect)
    {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part);
    }
    hash.finalize().into()
}

impl Record {
    pub(crate) fn new(effects: &Effects) -> Self {
        let each = effects.iter().flat_map(|(name, own)| {
            let own = own.iter().map(move |effect| entry(name, Some(effect)));
            own.chain([entry(name, None)])
        });
        Self(each.collect())
    }

    /// Nothing if the file is missing or if its first digest is not the one of the rest.
    pub(crate) fn read(root: &Path) -> Option<Self> {
        let path = root.join("build").join(FILE);
        if !path.symlink_metadata().ok()?.is_file() {
            return None;
        }
        let bytes = fs::read(path).ok()?;
        let (sum, rest) = bytes.split_first_chunk::<32>()?;
        let (all, []) = rest.as_chunks::<32>() else {
            return None;
        };
        let same = Entry::from(Sha256::digest(rest)) == *sum;
        same.then(|| Self(all.iter().copied().collect()))
    }

    /// Two commands can run at once, so the file appears whole or not at all.
    pub(crate) fn write(&self, root: &Path) {
        // A command that changes nothing leaves the file alone, for a tool that watches the folder.
        if Self::read(root).as_ref() == Some(self) {
            return;
        }
        let build = root.join("build");
        let rest: Vec<u8> = self.0.iter().flatten().copied().collect();
        let write = || -> std::io::Result<()> {
            if build.is_symlink() {
                return Ok(());
            }
            fs::create_dir_all(&build)?;
            let mut file = tempfile::NamedTempFile::new_in(&build)?;
            file.write_all(&Sha256::digest(&rest))?;
            file.write_all(&rest)?;
            file.persist(build.join(FILE))?;
            Ok(())
        };
        // The next check has no question then, which stops nobody.
        let _ = write();
    }

    /// The questions that the edits since the last record ask for, and the record that takes
    /// its place. Write that one only after the questions, or nobody hears them.
    pub(crate) fn compare(root: &Path, app: &Checked) -> (Vec<Notice>, Self) {
        let old = Self::read(root);
        let notices = old.map_or_else(Vec::new, |old| app.corrections.unnamed.gained(&old));
        (notices, Self::new(&app.effects))
    }

    /// Whether the function was there without this effect.
    pub(crate) fn lacks(&self, function: &str, effect: &str) -> bool {
        self.0.contains(&entry(function, None)) && !self.0.contains(&entry(function, Some(effect)))
    }
}
