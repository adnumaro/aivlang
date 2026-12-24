//! What git cannot do with a form. `aivk form --merge` settles every form of the
//! project that waits for a merge. With three files it is the command that git
//! calls by itself, once a clone says so:
//!
//!     git config merge.aiv.driver "aivk form --merge %O %A %B"
use super::{
    FORM, Fault, file,
    form::{DIR, find, merge as merging},
    hold, problem, report, say, sheet::argument,
};
use crate::Diagnostic;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn wrong(why: impl Into<aiv_transition::show::Message>) -> Diagnostic {
    Diagnostic::project("U000", why)
}

/// The one form that two make, and what nobody but its author can decide.
fn settle(at: &str, versions: [Option<&[u8]>; 3]) -> Result<(Vec<u8>, Vec<Fault>), Diagnostic> {
    let [base, ours, theirs] = versions;
    let read = |bytes: Option<&[u8]>| {
        let known = file::read(bytes.unwrap_or_default());
        known.ok_or_else(|| {
            wrong(format!("{at} · One of its versions is no form that this Kit writes. Take one side, as git checkout --theirs {at}, or fill it again."))
        })
    };
    let (ours, theirs) = (read(ours)?, read(theirs)?);
    // Git gives an empty file for a form that both sides added.
    let base = base.filter(|bytes| !bytes.is_empty());
    let base = base.map(|bytes| read(Some(bytes))).transpose()?;
    let name = &ours.0;
    let kind = ours.1.kind();
    if theirs.0 != *name || theirs.1.kind() != kind {
        return Err(wrong(format!("{at} · These are two forms with two names.")));
    }
    let (new, clashes) = merging::merge(base.as_ref().map(|(_, sheet)| sheet), &ours.1, &theirs.1);
    let place = kind.place(name, FORM);
    let faults = clashes.into_iter().map(|clash| {
        let whole = format!("{}/{name}", kind.folder);
        // Whoever reads it copies one of the two.
        let given = [&clash.ours, &clash.theirs].map(|value| match value.as_str() {
            "removed" => {
                let part = kind.owner(&clash.name);
                format!("aivk form {whole}.{part} --remove")
            }
            "?" | "nothing" => "leave it open".into(),
            value => format!("aivk form {whole} {}", argument(&format!("{}={value}", clash.name))),
        });
        let [was, own, other] = [&clash.base, &clash.ours, &clash.theirs].map(|value| {
            let open = value == "?";
            if open { "no value" } else { value.as_str() }
        });
        let why = format!(
            "HEAD has {own} and the other side has {other}. Both began with {was}. Choose: {} or {}",
            given[0], given[1]
        );
        Fault::open(&place, problem("U001", 0, &clash.name, why))
    });
    Ok((file::write(name, &new), faults.collect()))
}

/// The command that git calls. It leaves the result in the second file.
fn driven(files: &[PathBuf]) -> Result<(), Diagnostic> {
    let [base, ours, theirs] = files else {
        return Err(wrong(
            "Write aivk form --merge alone, or with the three files that git gives: --merge %O %A %B.",
        ));
    };
    let read = |file: &Path| Ok::<_, Diagnostic>(super::regular(file, "form")?.unwrap_or_default());
    let versions = [read(base)?, read(ours)?, read(theirs)?];
    let [base, own, other] = versions.each_ref().map(|bytes| Some(bytes.as_slice()));
    let (new, faults) = settle("form", [base, own, other])?;
    fs::write(ours, new)?;
    match faults.is_empty() {
        true => Ok(()),
        false => Err(report(&faults)),
    }
}

/// Run git in the project. Its words are of no use to an author who did not call it.
fn git(root: &Path, args: &[&str]) -> Result<Vec<u8>, Diagnostic> {
    let out = Command::new("git").current_dir(root).args(args).output();
    let out = out.map_err(|e| wrong(format!("Could not run git · {e}")))?;
    match out.status.success() {
        true => Ok(out.stdout),
        false => Err(wrong("Git has no merge here. Run this in a project that lies in a repository.")),
    }
}

/// Settle what waits in the index of git, whoever left it there.
pub fn merge(root: &Path, files: &[PathBuf]) -> Result<(), Diagnostic> {
    if !files.is_empty() {
        return driven(files);
    }
    let held = hold(root)?;
    let listed = git(root, &["ls-files", "--unmerged", "-z", "--", DIR])?;
    let mut waiting = BTreeMap::<String, [Option<Vec<u8>>; 3]>::new();
    for entry in listed.split(|b| *b == 0).filter(|entry| !entry.is_empty()) {
        // MODE HASH STAGE<tab>FILE
        let entry = String::from_utf8_lossy(entry);
        let Some((about, file)) = entry.split_once('\t') else {
            continue;
        };
        let mut words = about.split(' ').skip(1);
        let (Some(hash), Some(stage)) = (words.next(), words.next()) else {
            continue;
        };
        let own = file.strip_prefix(&format!("{DIR}/"));
        let own = own.and_then(|own| own.strip_suffix(&format!(".{FORM}")));
        if own.and_then(find).is_none() {
            continue;
        }
        let stage: usize = stage.parse().unwrap_or(0);
        if let Some(version) = waiting
            .entry(file.to_owned())
            .or_default()
            .get_mut(stage.wrapping_sub(1))
        {
            *version = Some(git(root, &["cat-file", "blob", hash])?);
        }
    }
    let (mut done, mut faults) = (Vec::new(), Vec::new());
    for (file, versions) in &waiting {
        let [base, ours, theirs] = versions.each_ref().map(|bytes| bytes.as_deref());
        if ours.is_none() || theirs.is_none() {
            let (gone, kept) = if ours.is_none() {
                ("HEAD", "the other side")
            } else {
                ("The other side", "HEAD")
            };
            let why = format!(
                "{gone} removed this form, and {kept} changed it. Choose: git rm {file} or git add {file}"
            );
            faults.push(Fault::open(file, problem("U001", 0, "", why)));
            continue;
        }
        let (new, open) = settle(file, [base, ours, theirs])?;
        held.put(file, new)?;
        match open.is_empty() {
            true => done.push(file.as_str()),
            false => faults.extend(open),
        }
    }
    if waiting.is_empty() {
        say("No form waits for a merge.");
    }
    if !done.is_empty() {
        say(format!("Merged. Now git add {}", done.join(" ")));
    }
    match faults.is_empty() {
        true => Ok(()),
        false => Err(report(&faults)),
    }
}
