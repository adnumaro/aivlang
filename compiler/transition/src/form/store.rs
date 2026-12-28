// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! The files of the contracts of a project. A form that this Kit did not write, a
//! link and a file that nobody expects are refused here, for every command.
use super::{DIR, KINDS, Kind, LEARNS, argument, file, quote};
use crate::Diagnostic;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

fn refuse(file: &str, why: &str) -> Diagnostic {
    Diagnostic::project("U000", format!("{file} · {why}"))
}

/// The place of a file that the Kit reads or writes itself. A link on the way
/// could lead out of the project.
pub fn own(root: &Path, file: &str) -> Result<PathBuf, Diagnostic> {
    let mut path = root.to_path_buf();
    for part in file.split('/') {
        path.push(part);
        if path.is_symlink() {
            let why = "A symbolic link lies on the way to this file. Put a real one there.";
            return Err(refuse(file, why));
        }
    }
    Ok(path)
}

/// The one way to read a file of a contract: a regular file under its own name,
/// and no larger than such a file can be. A pipe would never end.
pub fn open(root: &Path, file: &str) -> Result<Option<Vec<u8>>, Diagnostic> {
    regular(&own(root, file)?, file)
}

/// The size of a file that a contract can have, in MiB. A recording is at most one,
/// and a file has many.
pub fn most(file: &str) -> u64 {
    let replies = file.starts_with("samples/") && !file.ends_with(SIG);
    if replies { 64 } else { 1 }
}

pub fn regular(path: &Path, file: &str) -> Result<Option<Vec<u8>>, Diagnostic> {
    let most = most(file) << 20;
    let refuse = |why: &str| Err(refuse(file, why));
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return refuse(&e.to_string()),
        Ok(found) if !found.is_file() => return refuse("Expected a regular file."),
        Ok(_) => {}
    }
    let mut bytes = Vec::new();
    let read = fs::File::open(path).and_then(|file| file.take(most + 1).read_to_end(&mut bytes));
    match read {
        Err(e) => refuse(&e.to_string()),
        Ok(_) if bytes.len() as u64 > most => refuse("This file is too large for a contract."),
        Ok(_) => Ok(Some(bytes)),
    }
}

pub fn text(root: &Path, file: &str) -> Result<Option<String>, Diagnostic> {
    let bytes = open(root, file)?.map(String::from_utf8).transpose();
    bytes.map_err(|_| refuse(file, "This is no UTF-8 text."))
}

/// The entries of a folder: the name of each and whether it is a folder itself.
fn entries(root: &Path, folder: &str) -> Result<Vec<(String, bool)>, Diagnostic> {
    let io = |e: std::io::Error| refuse(folder, &e.to_string());
    let dir = own(root, folder)?;
    if !dir.try_exists().map_err(io)? {
        return Ok(Vec::new());
    }
    if !dir.is_dir() {
        return Err(refuse(folder, "Expected a regular directory."));
    }
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).map_err(io)? {
        let entry = entry.map_err(io)?;
        let name = entry.file_name().to_string_lossy().to_string();
        let ty = entry.file_type().map_err(io)?;
        if name == ".DS_Store" && ty.is_file() {
            continue;
        }
        if !ty.is_file() && !ty.is_dir() {
            return Err(misplaced(folder, &name));
        }
        found.push((name, ty.is_dir()));
    }
    found.sort();
    Ok(found)
}

/// What somebody approved ends in seal, and each signature of it in HOLDER.sig.
const SEAL: &str = "seal";
pub const SIG: &str = "sig";

/// Whether a file with this end is a signature, as alice.sig.
fn signature(end: &str) -> bool {
    let word = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_';
    let by = end.strip_suffix(SIG).and_then(|by| by.strip_suffix('.'));
    by.is_some_and(|by| !by.is_empty() && by.bytes().all(word))
}

fn misplaced(folder: &str, file: &str) -> Diagnostic {
    let word = |c: u8| c.is_ascii_alphanumeric() || b"._-/".contains(&c);
    let at = match file.len() <= 72 && file.bytes().all(word) {
        true => format!("{folder}/{file}"),
        false => format!("{folder}/ · {}", quote(file)),
    };
    let own = folder.strip_prefix(DIR).unwrap_or("").trim_start_matches('/');
    let own = own.split('/').next().unwrap_or("");
    let why = match KINDS.iter().find(|kind| kind.folder == own) {
        None => {
            let folders: Vec<_> = KINDS.iter().map(|kind| kind.folder).collect();
            format!(
                "{DIR}/ holds {APPROVED}, project.HOLDER.{SIG} and the folders {}.",
                folders.join(", ")
            )
        }
        Some(kind) => {
            let files = [&[file::AIVF], kind.beside].concat();
            let mut files: Vec<_> = files.iter().map(|end| format!("NAME.{end}")).collect();
            if kind.beside.contains(&SEAL) {
                files.push(format!("NAME.HOLDER.{SIG}"));
            }
            format!(
                "{DIR}/{own}/ holds {}, where NAME {}. aivk form {own}/NAME writes the first.",
                files.join(", "),
                kind.naming()
            )
        }
    };
    Diagnostic::project(
        "U000",
        format!("{at} · {why} Nothing else is a contract."),
    )
}

/// The folders under contracts/ are the kinds of forms and nothing else.
fn folders(root: &Path) -> Result<Vec<&'static Kind>, Diagnostic> {
    let mut found = Vec::new();
    for (name, folder) in entries(root, DIR)? {
        let own = || name.strip_prefix("project.").is_some_and(signature);
        if !folder && (name == APPROVED || own()) {
            continue;
        }
        let kind = KINDS.iter().find(|kind| folder && kind.folder == name);
        found.push(*kind.ok_or_else(|| misplaced(DIR, &name))?);
    }
    Ok(found)
}

/// The names in the folder of a kind, each with the files that it has there.
pub fn names(root: &Path, kind: &Kind) -> Result<Vec<(String, String)>, Diagnostic> {
    fn walk(
        root: &Path,
        kind: &Kind,
        folder: &str,
        before: &str,
        found: &mut Vec<(String, String)>,
    ) -> Result<(), Diagnostic> {
        for (file, inner) in entries(root, folder)? {
            if inner && (kind.named)(&format!("{before}{file}/a")) {
                let next = format!("{before}{file}/");
                walk(root, kind, &format!("{folder}/{file}"), &next, found)?;
                continue;
            }
            let sealed = kind.beside.contains(&SEAL);
            let known = |end: &str| {
                end == file::AIVF || kind.beside.contains(&end) || sealed && signature(end)
            };
            match file.split_once('.') {
                Some((own, end)) if !inner && known(end) => {
                    let name = format!("{before}{own}");
                    if !(kind.named)(&name) {
                        return Err(misplaced(folder, &file));
                    }
                    found.push((name, end.to_owned()));
                }
                _ => return Err(misplaced(folder, &file)),
            }
        }
        Ok(())
    }
    folders(root)?;
    let mut found = Vec::new();
    let folder = format!("{DIR}/{}", kind.folder);
    walk(root, kind, &folder, "", &mut found)?;
    Ok(found)
}

/// One form of a project. None if there is no such file.
pub fn sheet(root: &Path, kind: &Kind, name: &str) -> Result<Option<file::Sheet>, Diagnostic> {
    let at = kind.place(name, file::AIVF);
    match open(root, &at)?.map(|bytes| file::found(&bytes)) {
        None => Ok(None),
        Some(Some(found)) if found.name == name && found.sheet.kind() == kind => {
            fitting(kind, found).map(Some)
        }
        Some(_) => {
            let whole = format!("{}/{name}", kind.folder);
            Err(damaged(kind, name, &approved(root, kind, &whole)))
        }
    }
}

/// The values of a form if it has the fields of this Kit. The refusal names those that
/// differ, and the command that writes the form with the fields of now.
pub fn fitting(kind: &Kind, found: file::Found) -> Result<file::Sheet, Diagnostic> {
    if found.fits() {
        return Ok(found.sheet);
    }
    let whole = format!("{}/{}", kind.folder, found.name);
    let gone = found.gone.iter().map(|(name, _)| name.as_str());
    let (taken, unknown): (Vec<_>, Vec<_>) = gone.partition(|name| kind.about(name).is_some());
    let said = |start: &str, names: &[&str]| match names {
        [] => String::new(),
        names => format!(" {start} {}.", names.join(", ")),
    };
    let asked = found.asked.iter().map(String::as_str);
    let asked: Vec<_> = asked.filter(|name| !taken.contains(name)).collect();
    Err(Diagnostic::project(
        "U012",
        format!(
            "{} · Another version of the Kit wrote this form, for other fields.{}{}{} This writes it for this Kit and keeps every other value: aivk form {whole} --update",
            kind.place(&found.name, file::AIVF),
            said("This one has no field", &unknown),
            said("It does not take the value of", &taken),
            said("It asks for", &asked),
        ),
    ))
}

/// The text that says what somebody approved in every form but those of the services
/// outside. It lies beside their folders.
pub const APPROVED: &str = "project.seal";

/// What that text has of one form, as a command gives it. Nobody has looked at its
/// signatures here, so each value is judged like one that somebody types.
fn approved(root: &Path, kind: &Kind, whole: &str) -> String {
    let text = text(root, &format!("{DIR}/{APPROVED}")).ok().flatten();
    let text = text.unwrap_or_default();
    let rows = text.lines().skip_while(|line| *line != "approved").skip(1);
    let rows = rows.take_while(|line| !line.is_empty());
    let own = rows.filter_map(|line| line.trim_start().strip_prefix(whole)?.strip_prefix(' '));
    let value = |row: &&str| {
        let given = row.split_once('=');
        given.is_some_and(|(name, value)| kind.judge(name, value).is_ok_and(|same| same == value))
    };
    own.filter(value).map(|row| format!(" {}", argument(row))).collect()
}

/// The file has no value that the Kit believes. `given` has those of a seal.
pub fn damaged(kind: &Kind, name: &str, given: &str) -> Diagnostic {
    let again = match *kind == LEARNS {
        true => ", and aivk walk writes it again.".into(),
        false => format!(" and fill it again with aivk form {}/{name}{given}", kind.folder),
    };
    refuse(
        &kind.place(name, file::AIVF),
        &format!("This is no form that this Kit writes. Take it back from git, or remove it{again}"),
    )
}
