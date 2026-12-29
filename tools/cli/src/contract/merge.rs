//! What git cannot do with a form. `aivk form --merge` settles every form of the
//! project that waits for a merge. With three files it is the command that git
//! calls by itself, once a clone says so:
//!
//!     git config merge.aiv.driver "aivk form --merge %O %A %B"
use super::{
    Basis, FORM, Fault, KIND, SEAL, Seal, Sheet, approve, file,
    form::{DIR, argument, find, merge as merging, store::SIG},
    hold, named, own, problem, report, say,
};
use crate::Diagnostic;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn wrong(why: impl Into<aiv_transition::show::Message>) -> Diagnostic {
    Diagnostic::project("U013", why)
}

/// A file that is no version of the form.
fn foreign(why: String) -> Diagnostic {
    Diagnostic::project("U000", why)
}

/// The one form that two make.
struct Settled {
    name: String,
    sheet: Sheet,
    /// What nobody but its author can decide, under the name of the field.
    open: Vec<(String, Fault)>,
}

impl Settled {
    /// Whether somebody merged this form already: it has what both sides give, and says
    /// something else at most where they do not agree.
    fn agrees(&self, now: &Sheet) -> bool {
        let rest = |sheet: &Sheet| -> Vec<(String, Option<String>)> {
            let rows = sheet.rows().into_iter();
            let rows = rows.filter(|(name, ..)| self.open.iter().all(|(own, _)| own != name));
            rows.map(|(name, _, value)| (name, value.map(str::to_owned))).collect()
        };
        rest(&self.sheet) == rest(now)
    }

    /// Take the form as it lies in the project. What has a value there, or is gone with its
    /// part, somebody has decided.
    fn keep(&mut self, now: Sheet) {
        let rows = now.rows();
        let open = |own: &str| rows.iter().any(|(name, _, value)| name == own && value.is_none());
        self.open.retain(|(own, _)| open(own));
        self.sheet = now;
    }
}

fn settle(at: &str, versions: [Option<&[u8]>; 3]) -> Result<Settled, Diagnostic> {
    let [base, ours, theirs] = versions;
    let read = |bytes: Option<&[u8]>| {
        let known = file::read(bytes.unwrap_or_default());
        known.ok_or_else(|| {
            foreign(format!("{at} · One of its versions is no form that this Kit writes. Take one side, as git checkout --theirs {at}, or fill it again."))
        })
    };
    let (ours, theirs) = (read(ours)?, read(theirs)?);
    // Git gives an empty file for a form that both sides added.
    let base = base.filter(|bytes| !bytes.is_empty());
    let base = base.map(|bytes| read(Some(bytes))).transpose()?;
    let name = &ours.0;
    let kind = ours.1.kind();
    if theirs.0 != *name || theirs.1.kind() != kind {
        return Err(foreign(format!("{at} · These are two forms with two names.")));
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
        let fault = Fault::open(&place, problem("U016", 0, &clash.name, why));
        (clash.name, fault)
    });
    Ok(Settled {
        open: faults.collect(),
        sheet: new,
        name: ours.0,
    })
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
    let new = settle("form", [base, own, other])?;
    fs::write(ours, file::write(&new.name, &new.sheet))?;
    let faults: Vec<_> = new.open.into_iter().map(|(_, fault)| fault).collect();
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

/// The forms that this command merged in the merge that git is in. The form in the project
/// can say the same as one side before the command and after somebody chose that side, and
/// only this tells the two apart. It lies in the folder of git and counts as long as it is
/// younger than the merge. Without it the command asks again.
struct Merged {
    file: PathBuf,
    known: BTreeSet<String>,
}

impl Merged {
    fn read(root: &Path) -> Result<Self, Diagnostic> {
        let folder = git(root, &["rev-parse", "--absolute-git-dir"])?;
        let folder = PathBuf::from(String::from_utf8_lossy(&folder).trim_end_matches('\n'));
        let time = |name: &str| folder.join(name).metadata().and_then(|meta| meta.modified()).ok();
        let began = ["MERGE_HEAD", "MERGE_MSG", "AUTO_MERGE"].into_iter().filter_map(time).max();
        let known = match (began, time(MERGED)) {
            (Some(began), Some(at)) if at > began => fs::read_to_string(folder.join(MERGED)).unwrap_or_default(),
            _ => String::new(),
        };
        Ok(Self {
            file: folder.join(MERGED),
            known: known.lines().map(str::to_owned).collect(),
        })
    }

    fn write(&self) -> Result<(), Diagnostic> {
        let lines: String = self.known.iter().map(|line| format!("{line}\n")).collect();
        // A link there would lead somewhere else.
        let _ = fs::remove_file(&self.file);
        Ok(fs::write(&self.file, lines)?)
    }
}

const MERGED: &str = "aivk-merged";

/// A seal of a merged project, which nobody has signed yet: each side approved something
/// else. `aivk contract seal` writes the same text. None if the one that lies there is of
/// the project as it is now, as after somebody signed again.
fn sealed(root: &Path, service: Option<&str>) -> Result<Option<String>, Diagnostic> {
    let Some(name) = service else {
        return approve::unsigned(root);
    };
    let parts = named(root, name)?;
    let now = Seal::new(name, &parts, &Basis::draft(root, name, &parts)?);
    let old = parts.seal.as_ref().and_then(|text| Seal::read(name, text));
    Ok((!old.is_some_and(|old| old.digest == now.digest)).then(|| now.text()))
}

/// The service whose seal has this name, or nothing for the seal of the project.
fn service(file: &str) -> Option<Option<&str>> {
    if file == approve::FILE {
        return Some(None);
    }
    let own = file.strip_prefix(&format!("{DIR}/"))?.strip_suffix(&format!(".{SEAL}"))?;
    let (kind, name) = find(own)?;
    (*kind == KIND).then_some(Some(name))
}

/// The seal that a signature lies beside.
fn under(file: &str) -> Option<String> {
    let (stem, _) = file.strip_suffix(SIG)?.strip_suffix('.')?.rsplit_once('.')?;
    Some(format!("{stem}.{SEAL}"))
}

/// Take away what git left of a signature that both branches wrote. It is the one of HEAD,
/// under the seal of HEAD. One that somebody made since then stays.
fn outdated(root: &Path, seal: &str, file: &str, ours: &str) -> Result<bool, Diagnostic> {
    let lies = own(root, file)?;
    if !lies.is_file() || git(root, &["hash-object", "--", file])?.trim_ascii() != ours.as_bytes() {
        return Ok(false);
    }
    let before = git(root, &["show", &format!("HEAD:./{seal}")]).ok();
    if before == super::open(root, seal)? {
        return Ok(false);
    }
    fs::remove_file(lies)?;
    Ok(true)
}

/// Settle what waits in the index of git, whoever left it there.
pub fn merge(root: &Path, files: &[PathBuf]) -> Result<(), Diagnostic> {
    if !files.is_empty() {
        return driven(files);
    }
    let held = hold(root)?;
    let listed = git(root, &["ls-files", "--unmerged", "-z", "--", DIR])?;
    let mut merged = Merged::read(root)?;
    let mut waiting = BTreeMap::<String, [Option<Vec<u8>>; 3]>::new();
    let mut marks = BTreeMap::<String, String>::new();
    let mut seals = BTreeSet::<String>::new();
    // The signatures that both branches wrote, each with its seal and the hash in HEAD.
    let mut signed = BTreeMap::<String, (String, String)>::new();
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
        if service(file).is_some() {
            seals.insert(file.to_owned());
            continue;
        }
        if let Some(seal) = under(file).filter(|seal| service(seal).is_some()) {
            seals.insert(seal.clone());
            let own = signed.entry(file.to_owned()).or_insert((seal, String::new()));
            if stage == "2" {
                own.1 = hash.to_owned();
            }
            continue;
        }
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
            *marks.entry(file.to_owned()).or_default() += &format!("{hash} {stage} ");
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
            faults.push(Fault::open(file, problem("U016", 0, "", why)));
            continue;
        }
        let mut new = settle(file, [base, ours, theirs])?;
        let mark = format!("{}{file}", marks[file]);
        let lies = super::open(root, file)?;
        let now = lies.as_deref().and_then(file::read).map(|(_, sheet)| sheet);
        let before = |now: &Sheet| {
            merged.known.contains(&mark) || lies.as_deref() != ours && new.agrees(now)
        };
        match now.filter(before) {
            Some(now) => new.keep(now),
            None => held.put(file, file::write(&new.name, &new.sheet))?,
        }
        merged.known.insert(mark);
        match new.open.is_empty() {
            true => done.push(file.as_str()),
            false => faults.extend(new.open.into_iter().map(|(_, fault)| fault)),
        }
    }
    if !waiting.is_empty() {
        merged.write()?;
    }
    // A seal is of the forms as they are after all of them were merged.
    let (mut signs, mut unread) = (Vec::new(), None);
    let mut settled = BTreeSet::new();
    for file in &seals {
        match sealed(root, service(file).expect("just asked")) {
            Ok(text) => {
                let mut again = text.is_some();
                if let Some(text) = text {
                    settled.extend(held.seal(file, &text)?);
                }
                for (own, (_, ours)) in signed.iter().filter(|(_, (seal, _))| seal == file) {
                    again |= outdated(root, file, own, ours)?;
                    settled.insert(own.clone());
                }
                if again {
                    signs.push(service(file).flatten());
                }
                settled.insert(file.clone());
            }
            Err(why) => unread = Some(why),
        }
    }
    // `git add` refuses a file that is gone and that git never had.
    let known = git(root, &["ls-files", "-z", "--", DIR])?;
    let known: BTreeSet<_> = known.split(|b| *b == 0).collect();
    settled.retain(|file| root.join(file).exists() || known.contains(file.as_bytes()));
    done.extend(settled.iter().map(String::as_str));
    if waiting.is_empty() && seals.is_empty() {
        say("No form waits for a merge.");
    }
    for service in signs {
        let (file, name) = match service {
            Some(name) => (KIND.place(name, SEAL), format!(" {name}")),
            None => (approve::FILE.into(), String::new()),
        };
        say(format!(
            "{file} · Each branch had its own approval, and neither is of the merged project. An operator reviews and signs again with aivk contract seal{name} --key FILE."
        ));
    }
    if !done.is_empty() {
        say(format!("Merged. Now git add {}", done.join(" ")));
    }
    match (faults.is_empty(), unread) {
        (false, _) => Err(report(&faults)),
        (true, Some(why)) => Err(why),
        (true, None) => Ok(()),
    }
}
