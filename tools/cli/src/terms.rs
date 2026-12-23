//! Names that must not leave the machine, and the one search for them.
//!
//! The list belongs to the operator and lies outside every project. A refusal
//! can end in a public log. It gives a place and a line of the list, and
//! never the term or the text around it.
use crate::{Diagnostic, MANIFEST};
use aiv_transition::show::{self, Message, Name, Shown};
use aiv_transition::shown;
use std::{
    env, fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
};

const VARIABLE: &str = "AIV_PRIVATE_TERMS";
const SHORTEST: usize = 4;
const LISTED: usize = 20;
/// What a project holds that the Kit reads.
const PROJECT: &[&str] = &[MANIFEST, "src", "infra", "samples", "product.toml", "decision.json"];

/// The search could not run, so nothing is known about the text.
fn unsearched(message: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("P429", message)
}

fn undeclared() -> Diagnostic {
    unsearched(
        "Declare the private terms first. Set AIV_PRIVATE_TERMS to a UTF-8 file with one term on each line, kept outside every project. If there are no private terms, set AIV_PRIVATE_TERMS=none. The operator decides which.",
    )
}

#[derive(Debug)]
struct Terms {
    /// The real path of the list. `none` has no list.
    list: Option<PathBuf>,
    /// The line of the list and the term in ASCII lower case.
    rows: Vec<(usize, String)>,
}

/// Nothing if the operator declared nothing.
fn declared() -> Result<Option<Terms>, Diagnostic> {
    let Some(value) = env::var_os(VARIABLE).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value == "none" {
        return Ok(Some(Terms { list: None, rows: vec![] }));
    }
    // The path of the list can hold a term too, so no message repeats it.
    let unreadable = |_| unsearched("The Kit cannot read the file that AIV_PRIVATE_TERMS names.");
    let list = Path::new(&value).canonicalize().map_err(unreadable)?;
    let bytes = fs::read(&list).map_err(unreadable)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| unsearched("The list of private terms is not UTF-8 text."))?;
    Ok(Some(Terms { list: Some(list), rows: rows(&text)? }))
}

fn rows(text: &str) -> Result<Vec<(usize, String)>, Diagnostic> {
    let mut rows = vec![];
    // A mark that an editor puts first would hide the first term.
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let term = line.trim();
        if term.is_empty() || term.starts_with('#') {
            continue;
        }
        if term.chars().count() < SHORTEST {
            return Err(unsearched(shown![
                "Line ", i + 1, " of the list of private terms has fewer than ", SHORTEST,
                " characters. A term that short is found by chance."
            ]));
        }
        rows.push((i + 1, term.to_ascii_lowercase()));
    }
    if rows.is_empty() {
        return Err(unsearched(
            "The list of private terms holds no term. If there are none, set AIV_PRIVATE_TERMS=none.",
        ));
    }
    Ok(rows)
}

/// The repository that holds `path`, or the path itself.
fn home(path: &Path) -> std::io::Result<PathBuf> {
    let path = path.canonicalize()?;
    let repository = path.ancestors().find(|dir| dir.join(".git").exists());
    Ok(repository.unwrap_or(&path).to_path_buf())
}

#[derive(Default)]
struct Search {
    places: Vec<Shown>,
    files: usize,
}

impl Terms {
    fn outside(&self, tree: &Path) -> Result<(), Diagnostic> {
        let Some(list) = &self.list else { return Ok(()) };
        let home = home(tree).map_err(|e| self.unreadable(tree, &e))?;
        if list.starts_with(home) {
            return Err(unsearched(
                "The list of private terms lies inside the tree or the repository that it protects. Keep it outside every project.",
            ));
        }
        Ok(())
    }

    fn unreadable(&self, path: &Path, error: &std::io::Error) -> Diagnostic {
        unsearched(shown![
            "Could not search ", self.path(&path.to_string_lossy()), " · ", Name(&error.kind().to_string())
        ])
    }

    /// A path to print. Each part of it that holds a term is hidden.
    fn path(&self, path: &str) -> Shown {
        let text = path.to_ascii_lowercase();
        let hits: Vec<_> = self.rows.iter()
            .flat_map(|(_, term)| text.match_indices(term.as_str()))
            .map(|(at, term)| at..at + term.len())
            .collect();
        let mut from = 0;
        let parts = path.split('/').map(|part| {
            let (start, end) = (from, from + part.len());
            from = end + 1;
            if hits.iter().any(|hit| hit.start < end && start < hit.end) { "[hidden]" } else { part }
        });
        Name(&parts.collect::<Vec<_>>().join("/")).into()
    }

    /// Search a path from the byte `from` on. The caller has seen the rest.
    fn name(&self, path: &str, from: usize, found: &mut Search) {
        let text = path.to_ascii_lowercase();
        for (row, term) in &self.rows {
            for (at, _) in text.match_indices(term.as_str()) {
                if at + term.len() > from {
                    let part = path[..at].matches('/').count() + 1;
                    found.places.push(shown![
                        self.path(path), " · part ", part, " of the path itself · line ", *row, " of the list"
                    ]);
                }
            }
        }
    }

    fn text(&self, path: &str, bytes: &[u8], found: &mut Search) {
        found.files += 1;
        // A replaced byte belongs to no term, and every line break stays.
        let text = String::from_utf8_lossy(bytes).to_ascii_lowercase();
        for (row, term) in &self.rows {
            let (mut line, mut seen, mut last) = (1, 0, 0);
            for (at, _) in text.match_indices(term.as_str()) {
                line += text[seen..at].matches('\n').count();
                seen = at;
                if line != last {
                    last = line;
                    found.places.push(shown![
                        self.path(path), ":", line, " · line ", *row, " of the list"
                    ]);
                }
            }
        }
    }

    /// Search `file` under the name `shown`, and all below it.
    fn tree(&self, file: &Path, shown: &Path, from: usize, found: &mut Search) -> Result<(), Diagnostic> {
        let path = shown.to_string_lossy();
        self.name(&path, from, found);
        let fail = |e| self.unreadable(shown, &e);
        let kind = fs::symlink_metadata(file).map_err(fail)?.file_type();
        if kind.is_dir() {
            let mut items = fs::read_dir(file)
                .and_then(Iterator::collect::<Result<Vec<_>, _>>)
                .map_err(fail)?;
            items.sort_by_key(fs::DirEntry::file_name);
            for item in items {
                self.tree(&item.path(), &shown.join(item.file_name()), path.len(), found)?;
            }
        } else if kind.is_file() {
            self.text(&path, &fs::read(file).map_err(fail)?, found);
        } else {
            return Err(unsearched(shown![
                "Could not search ", self.path(&path), " · Only regular files and directories can be searched. Replace the symbolic link."
            ]));
        }
        Ok(())
    }

    fn finish(&self, found: Search) -> Result<usize, Diagnostic> {
        let count = found.places.len();
        if count == 0 {
            return Ok(found.files);
        }
        let mut lines = vec![shown![
            "Private terms found in ", count, if count == 1 { " place" } else { " places" },
            ". Remove each one, or ask the operator about the list."
        ]];
        lines.extend(found.places.into_iter().take(LISTED));
        if count > LISTED {
            lines.push(shown!["and ", count - LISTED, " more"]);
        }
        Err(Diagnostic::project("P428", Message::lines(&lines)))
    }
}

/// Search the inputs of a project before anything reads or prints them.
/// `leaves` is set for a command whose product leaves the machine.
pub(crate) fn project(root: &Path, leaves: bool) -> Result<(), Diagnostic> {
    let Some(terms) = declared()? else {
        return if leaves { Err(undeclared()) } else { Ok(()) };
    };
    // A missing project keeps its own diagnostic.
    if terms.list.is_none() || !root.exists() {
        return Ok(());
    }
    terms.outside(root)?;
    let mut found = Search::default();
    for name in PROJECT {
        let file = root.join(name);
        match fs::symlink_metadata(&file) {
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            _ => terms.tree(&file, Path::new(name), 0, &mut found)?,
        }
    }
    terms.finish(found).map(drop)
}

/// Search what a command is about to put at `dest`, while it is still in `stage`.
pub(crate) fn output(stage: &Path, dest: &Path) -> Result<(), Diagnostic> {
    let Some(terms) = declared()? else { return Ok(()) };
    let mut found = Search::default();
    let name = dest.file_name().unwrap_or_default().to_string_lossy();
    terms.name(&format!("build/{name}"), "build/".len(), &mut found);
    terms.generated(stage, Path::new("build"), &mut found)?;
    terms.finish(found).map(drop)
}

impl Terms {
    /// BEAM files and escripts hold compressed text. Their generated sources
    /// lie beside them, so search those instead.
    fn generated(&self, dir: &Path, shown: &Path, found: &mut Search) -> Result<(), Diagnostic> {
        let mut items = fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
        items.sort_by_key(fs::DirEntry::file_name);
        for item in items {
            let (file, path) = (item.path(), shown.join(item.file_name()));
            if item.file_type()?.is_dir() {
                self.generated(&file, &path, found)?;
            } else if !file.extension().is_some_and(|ext| ext == "beam" || ext == "escript") {
                self.tree(&file, &path, "build/".len(), found)?;
            }
        }
        Ok(())
    }
}

/// `aivk check-private`. A path is searched as it is written.
pub(crate) fn run(paths: &[PathBuf]) -> Result<(), Diagnostic> {
    let terms = declared()?.ok_or_else(undeclared)?;
    if terms.list.is_none() {
        show::say("OK · no private terms declared".into());
        return Ok(());
    }
    let mut found = Search::default();
    for path in paths {
        terms.outside(path)?;
        let shown: PathBuf = path.components().filter(|c| *c != Component::CurDir).collect();
        terms.tree(path, &shown, 0, &mut found)?;
    }
    let files = terms.finish(found)?;
    show::say(shown!["OK · ", files, if files == 1 { " file" } else { " files" }, " without private terms"]);
    Ok(())
}
