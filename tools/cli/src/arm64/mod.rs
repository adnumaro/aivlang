//! Direct AArch64 code generation for the checked, first-order Aiv subset.
//! The aiv-native crate owns instruction encoding and static ELF layout.
mod emit;

use aiv_transition::show::{self, Name};
use aiv_transition::shown;
use crate::{
    Diagnostic, Policy,
    project::{self, Checked, Entry, Profile},
};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Diagnostic>;

fn runtime() -> Result<Checked> {
    let mut sources = BTreeMap::new();
    let mut policies = BTreeMap::new();
    for (name, body, imports) in [
        (
            "casefold",
            include_str!("../../../../runtime/native/casefold.aivl"),
            "",
        ),
        (
            "grapheme",
            include_str!("../../../../runtime/native/grapheme.aivl"),
            "",
        ),
        (
            "mem",
            include_str!("../../../../runtime/native/mem.aivl"),
            "",
        ),
        (
            "numeric",
            include_str!("../../../../runtime/native/numeric.aivl"),
            "",
        ),
        (
            "codec",
            include_str!("../../../../runtime/native/codec.aivl"),
            "mem grapheme",
        ),
        (
            "compare",
            include_str!("../../../../runtime/native/compare.aivl"),
            "codec",
        ),
        (
            "pattern",
            include_str!("../../../../runtime/native/pattern.aivl"),
            "codec mem casefold",
        ),
    ] {
        let mut policy = Policy::default();
        policy.imports.insert("aiv/internal/machine".into());
        policy
            .imports
            .extend(imports.split_whitespace().map(str::to_owned));
        // These private modules are embedded in the Kit. Their equations
        // are checked in a separate project, outside the user's namespace.
        for line in body
            .lines()
            .filter(|l| l.starts_with(|c: char| c.is_ascii_lowercase()))
        {
            let item = line.split_whitespace().next().unwrap();
            policy.exports.insert(item.to_owned());
        }
        policies.insert(name.to_owned(), policy);
        sources.insert(name.to_owned(), body.to_owned());
    }
    project::check_modules_inner(
        "mem".into(),
        policies,
        &mut sources,
        Profile::Aiv(Default::default(), None, None, &Default::default(), &Default::default(), None, None, None),
        true,
        aiv_core::build::Target::Erlang,
    )
    .map_err(|e| {
        let line = sources
            .get(&e.module)
            .and_then(|s| s.get(..e.offset as usize))
            .map_or(0, |s| s.bytes().filter(|b| *b == 10).count() + 1);
        Diagnostic::project(
            "N002",
            show::Message::framed(
                shown!["Embedded Aiv runtime ", Name(&e.module), ":", line, " · ", Name(&e.code), " · "],
                &e.message,
            ),
        )
    })
}

pub(super) fn build(root: &Path, app: &Checked) -> Result<PathBuf> {
    if app.pages.is_some() {
        return Err(Diagnostic::project(
            "N001",
            "Linux ARM64 cannot write the pages of contracts/pages/ yet. Build them without --target.",
        ));
    }
    if !app.canonical
        || app.mode != Entry::Console
        || !app.transitions.is_empty()
        || app.gate.is_some()
        || app.web.is_some()
        || !app.external.is_empty()
    {
        return Err(Diagnostic::project(
            "N001",
            "Freestanding ARM64 requires a standalone project with main().",
        ));
    }
    let lib = runtime()?;
    let assembly = emit::program(app, &lib)?;
    let dir = root.join("build");
    if dir.is_symlink() {
        return Err(Diagnostic::project(
            "B003",
            "build/ cannot be a symbolic link.",
        ));
    }
    fs::create_dir_all(&dir)?;
    let tmp = tempfile::tempdir_in(&dir)?;
    let work = tmp.path();
    let bytes = aiv_native::assemble(&assembly).map_err(|err| Diagnostic::project("N009", err))?;
    fs::write(work.join("program.s"), assembly)?;
    fs::write(work.join("program"), bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(work.join("program"), fs::Permissions::from_mode(0o755))?;
    }
    let stem = app.entry.replace('/', "_");
    let dest = dir.join(format!("{stem}.elf"));
    crate::terms::output(work, &dest)?;
    fs::rename(work.join("program.s"), dir.join(format!("{stem}.s")))?;
    fs::rename(work.join("program"), &dest)?;
    Ok(dest)
}
