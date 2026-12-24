//! Projects for a test, made from an example of the repository. Only the Kit writes
//! a form, so a test changes one through `aivk form`, as an author does.
#![allow(dead_code)]
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

pub const KIT: &str = env!("CARGO_BIN_EXE_aivk");

/// Copy one folder with everything in it, if it is there.
pub fn copy(from: &Path, to: &Path) {
    let Ok(entries) = fs::read_dir(from) else {
        return;
    };
    fs::create_dir_all(to).unwrap();
    for entry in entries {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy(&entry.path(), &to),
            false => drop(fs::copy(entry.path(), to).unwrap()),
        }
    }
}

/// An example with its sources and contracts, and without its recorded replies.
pub fn example(name: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let from = Path::new("../../examples").join(name);
    for folder in ["src", "contracts"] {
        copy(&from.join(folder), &dir.path().join(folder));
    }
    fs::copy(from.join("aiv.toml"), dir.path().join("aiv.toml")).unwrap();
    dir
}

/// Fill fields of a form. No value makes no command.
#[track_caller]
pub fn fill(root: &Path, form: &str, values: &[&str]) {
    if values.is_empty() {
        return;
    }
    let mut kit = Command::new(KIT);
    kit.args(["form", form]).args(values);
    let out = kit.arg("--project").arg(root).output().unwrap();
    assert!(out.status.success(), "{form} {values:?} {out:?}");
}

/// Change the text of one file. It has to be there.
#[track_caller]
pub fn edit(root: &Path, file: &str, from: &str, to: &str) {
    let text = fs::read_to_string(root.join(file)).unwrap();
    let changed = text.replacen(from, to, 1);
    assert_ne!(changed, text, "{file} · {from}");
    fs::write(root.join(file), changed).unwrap();
}

/// Each form of a project by the name that a command takes, as outbound/shop.
pub fn forms(root: &Path) -> Vec<String> {
    fn walk(folder: &Path, name: &str, found: &mut Vec<String>) {
        for entry in fs::read_dir(folder).into_iter().flatten() {
            let entry = entry.unwrap();
            let own = entry.file_name().into_string().unwrap();
            let whole = format!("{name}{own}");
            match entry.file_type().unwrap().is_dir() {
                true => walk(&entry.path(), &format!("{whole}/"), found),
                false => found.extend(whole.strip_suffix(".aivf").map(str::to_owned)),
            }
        }
    }
    let mut found = Vec::new();
    walk(&root.join("contracts"), "", &mut found);
    found.sort();
    found
}

/// The values of a form as the Kit lists them, a line for each.
#[track_caller]
pub fn listing(root: &Path, form: &str) -> String {
    let file = root.join(format!("contracts/{form}.aivf"));
    let out = Command::new(KIT)
        .args(["form", "--file"])
        .arg(file)
        .output()
        .unwrap();
    assert!(out.status.success(), "{form} {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// Write a form anew from such a listing, after some of its text changed.
#[track_caller]
pub fn refill(root: &Path, form: &str, listing: &str) {
    fs::remove_file(root.join(format!("contracts/{form}.aivf"))).unwrap();
    fill(root, form, &listing.lines().collect::<Vec<_>>());
}
