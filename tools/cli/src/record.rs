//! What each function did and who opened each page when a command last accepted the project,
//! so that the Kit can ask about an edit that adds an effect to a function or a reader to a
//! page. It holds digests and grants nothing. Without it, or with one that the Kit cannot
//! use, there is no question and no error.
//!
//! `aivk walk` keeps a file of the same form with what it has told, and tells it again without it.
//! `aivk check` keeps one with the digest of the pages that it found right, and judges them again
//! without it.
use crate::{effects, pages, project::Checked};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io::Write, path::Path};

/// A question to the author. The program is accepted.
pub(crate) struct Question {
    pub code: &'static str,
    pub message: String,
    /// The same for a program.
    pub report: serde_json::Value,
}

/// What the last check saw, and what the last walk told.
pub(crate) const CHECKED: &str = ".checked";
#[cfg(feature = "server")]
pub(crate) const TOLD: &str = ".told";
type Entry = [u8; 32];

/// One digest for each function, page and readable field, and one for each of them with one of
/// its effects or readers.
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
    pub(crate) fn new(app: &Checked) -> Self {
        let each = app.effects.iter().flat_map(|(name, own)| {
            let own = own.iter().map(move |effect| entry(name, Some(effect)));
            own.chain([entry(name, None)])
        });
        let readers = pages::readers(app).into_iter();
        let readers = readers.flat_map(|(name, who)| [entry(&name, None), entry(&name, Some(who))]);
        Self(each.chain(readers).collect())
    }

    /// These sentences.
    pub(crate) fn of(told: impl Iterator<Item = String>) -> Self {
        Self(told.map(|text| entry(&text, None)).collect())
    }

    /// Whether this sentence was told.
    #[cfg(feature = "server")]
    pub(crate) fn told(&self, text: &str) -> bool {
        self.0.contains(&entry(text, None))
    }

    /// Nothing if the file is missing or if its first digest is not the one of the rest.
    pub(crate) fn read(root: &Path, file: &str) -> Option<Self> {
        let path = root.join("build").join(file);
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
    pub(crate) fn write(&self, root: &Path, name: &str) {
        // A command that changes nothing leaves the file alone, for a tool that watches the folder.
        if Self::read(root, name).as_ref() == Some(self) {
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
            file.persist(build.join(name))?;
            Ok(())
        };
        // The next check has no question then, which stops nobody.
        let _ = write();
    }

    /// The questions that the edits since the last record ask for, and the record that takes
    /// its place. Write that one only after the questions, or nobody hears them.
    pub(crate) fn compare(root: &Path, app: &Checked) -> (Vec<Question>, Self) {
        let ask = |old: Self| {
            let gained = app.corrections.unnamed.gained(&old).into_iter();
            let gained = gained.map(|notice| Question {
                code: effects::GAINED,
                message: notice.message(),
                report: notice.report(),
            });
            gained.chain(pages::opened(app, &old)).collect()
        };
        (Self::read(root, CHECKED).map_or_else(Vec::new, ask), Self::new(app))
    }

    /// Whether the page or the field was there with this reader.
    pub(crate) fn had(&self, name: &str, reader: &str) -> bool {
        self.0.contains(&entry(name, Some(reader)))
    }

    /// Whether the function was there without this effect.
    pub(crate) fn lacks(&self, function: &str, effect: &str) -> bool {
        self.0.contains(&entry(function, None)) && !self.0.contains(&entry(function, Some(effect)))
    }
}
