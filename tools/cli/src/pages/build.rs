//! `aivk build` writes a file for each page that needs no server: its view has no effects,
//! its address has no state, and its value is known, because it has no fields or because the
//! contract names a value with it. The folder is what any host of files serves.
use super::{DIR, Page, Site, acts, binary, css::encoded, texts::Link};
use crate::{Diagnostic, backend, project::Checked, runtime};
use aiv_core::strings::to_snake_case;
use aiv_transition::{form::quote, show::Message};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// What the Kit wrote, and the pages without a file with the reason.
pub(crate) struct Built {
    pub(crate) folder: PathBuf,
    pub(crate) pages: usize,
    /// Whether there is a file for the addresses that lead nowhere.
    pub(crate) missing: bool,
    pub(crate) files: usize,
    pub(crate) others: Vec<String>,
}

impl Page {
    /// Why a file cannot hold this page, whatever its values are.
    fn served(&self) -> Option<String> {
        let state = "its address has a state, and a host of files does not read one";
        let asked = || {
            let act = self.asks.iter().next()?;
            Some(format!("it has a form that asks {act}, and a host of files takes no form"))
        };
        acts(&self.effects)
            .map(|why| format!("its view {why}"))
            .or_else(asked)
            .or_else(|| self.has_state().then(|| state.into()))
    }
}

/// Every file below a folder with its length, as the Kit left it.
fn inventory(dir: &Path) -> Result<String, Diagnostic> {
    fn scan(dir: &Path, start: &str, all: &mut Vec<String>) -> Result<(), Diagnostic> {
        for item in fs::read_dir(dir)? {
            let item = item?;
            let name = format!("{start}{}", item.file_name().to_string_lossy());
            match item.file_type()?.is_dir() {
                true => scan(&item.path(), &format!("{name}/"), all)?,
                false => all.push(format!("{} {name}", item.metadata()?.len())),
            }
        }
        Ok(())
    }
    let mut all = Vec::new();
    scan(dir, "", &mut all)?;
    all.sort();
    Ok(all.join("\n"))
}

pub(crate) fn write(root: &Path, app: &Checked, site: &Site) -> Result<Built, Diagnostic> {
    let out = root.join("build");
    let shown = super::css::output(&app.entry);
    let dest = root.join(&shown);
    let own = root.join(format!("{shown}.files"));
    if out.is_symlink() || dest.is_symlink() || own.is_symlink() {
        return Err(Diagnostic::project(
            "B003",
            "Generated output cannot be a symbolic link.",
        ));
    }
    let replace = dest.try_exists()?;
    if replace && (!own.is_file() || fs::read_to_string(&own)? != inventory(&dest)?) {
        return Err(Diagnostic::project(
            "B003",
            format!(
                "{shown} holds something that aivk build did not write. Move it away. The Kit replaces this folder."
            ),
        ));
    }
    fs::create_dir_all(&out)?;
    let stage = tempfile::tempdir_in(&out)?;
    let (work, next) = (stage.path().join("work"), stage.path().join("next"));
    fs::create_dir(&work)?;
    fs::create_dir(&next)?;
    let files = app.statics.clone().unwrap_or_default();
    for name in &files.names {
        let to = next.join(name);
        fs::create_dir_all(to.parent().expect("a folder of the output"))?;
        files.copy(name, &to)?;
    }
    runtime::compile(app, &work)?;
    let tag = |page: &Page| format!("'{}'", to_snake_case(&page.name));
    let tags = |all: &mut dyn Iterator<Item = &Page>| all.map(tag).collect::<Vec<_>>().join(",");
    let call = |name: &str| {
        let (module, function) = name.split_once('.').expect("a judged name");
        format!("{{'{}','{function}'}}", backend::beam_name(module))
    };
    let names: Vec<_> = files
        .names
        .iter()
        .map(|name| binary(&format!("/{}", encoded(name))))
        .collect();
    let filed = || site.pages.iter().filter(|page| page.served().is_none());
    let pure = |name: &&String| app.effects.get(*name).is_some_and(|row| row.is_empty());
    let missing = site.missing.as_ref().filter(pure);
    let links = super::links(app);
    let linked = links.iter().zip(0..);
    let linked = linked.map(|(link, place)| format!("{{{},{place}}}", link.page));
    let linked: Vec<_> = linked.collect();
    let none = || "none".to_owned();
    let dress = site.looks.as_ref().map_or_else(none, |_| {
        let sheets: Vec<_> = files.looks().dress_files()
            .map(|name| binary(&format!("/{}", encoded(name))))
            .collect();
        format!("[{}]", sheets.join(","))
    });
    let plan = [
        ("dress", dress),
        ("view", call(&site.view)),
        ("tries", site.tries.to_string()),
        ("write", site.write.as_deref().map_or_else(none, call)),
        ("missing", missing.map_or_else(none, |name| call(name))),
        ("all", format!("[{}]", tags(&mut site.pages.iter()))),
        ("pure", format!("[{}]", tags(&mut site.pages.iter().filter(|page| page.effects.is_empty())))),
        ("written", format!("[{}]", tags(&mut filed()))),
        ("alone", format!("[{}]", tags(&mut filed().filter(|page| page.fields.is_empty())))),
        ("names", format!("[{}]", names.join(","))),
        ("links", format!("[{}]", linked.join(","))),
    ];
    let plan: String = plan.iter().map(|(key, value)| format!("{{{key},{value}}}.\n")).collect();
    fs::write(work.join("pages.plan"), plan)?;
    fs::write(work.join("pages.escript"), aiv_runtime::PAGES)?;
    let folder = next.canonicalize()?.to_string_lossy().into_owned();
    let ran = runtime::tool(app, "escript", &work, &["pages.escript".into(), folder]);
    if let Ok(why) = fs::read_to_string(work.join("pages.refused")) {
        return Err(refused(site, &links, &why));
    }
    ran?;
    // A host of files sends no policy, so nothing else keeps a browser from another site there.
    let images = fs::read_to_string(work.join("pages.images"))?;
    for one in images.lines().collect::<Vec<_>>().chunks(2) {
        if let [page, image] = one
            && let Some(why) = site.unlisted(image)
        {
            let message = format!("On the page {}, {why}", quote(page));
            return Err(Diagnostic::project("H008", message));
        }
    }
    let pages = fs::read_to_string(work.join("pages.done"))?
        .parse()
        .unwrap_or_default();
    crate::terms::directory(&next, &shown)?;
    let list = inventory(&next)?;
    let previous = stage.path().join("previous");
    if replace {
        fs::rename(&dest, &previous)?;
    }
    if let Err(error) = fs::rename(&next, &dest) {
        if replace && fs::rename(&previous, &dest).is_err() {
            return Err(Diagnostic::project(
                "B003",
                format!("Recover the previous output in {}", stage.keep().display()),
            ));
        }
        return Err(error.into());
    }
    fs::write(own, list)?;
    let other = |page: &Page| {
        let why = page.served().or_else(|| {
            let none = !page.fields.is_empty() && site.write.is_none();
            none.then(|| format!("it has fields, and nothing names its values. Give them with aivk form pages/{} write=MODULE.VALUE", site.module))
        });
        why.map(|why| format!("{} · No file, because {why}.", page.name))
    };
    let mut others: Vec<_> = site.pages.iter().filter_map(other).collect();
    if missing.is_none() && !files.names.contains("404.html") {
        others.push(match &site.missing {
            Some(name) => format!("404.html · No file, because {name} {}.", acts(&app.effects[name]).expect("an effect")),
            None => format!(
                "Nobody says what a person sees at an address that leads to no page. Name it with aivk form pages/{} missing=MODULE.VALUE.",
                site.module
            ),
        });
    }
    Ok(Built {
        folder: dest,
        pages,
        missing: missing.is_some(),
        files: files.names.len(),
        others,
    })
}

/// The same page twice in what `write` names.
pub(super) fn repeated(files: &str, page: &str, one: &str, two: &str) -> String {
    format!(
        "{files} has the page {page} twice, as number {one} and as number {two}. A page has one address, so one of the two would be nowhere. If they come from two things with the same name, give one of them another."
    )
}

fn refused(site: &Site, links: &[Link], why: &str) -> Diagnostic {
    let mut parts = why.split('\n');
    let (why, first, link) = (
        parts.next(),
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    );
    let files = site.write.as_deref().unwrap_or("write");
    let (first, own) = (quote(first).to_string(), first);
    let message = match why {
        Some("dress") => return Diagnostic::project("H009", format!(
            "The page {first} uses html.look but does not load the generated stylesheet. Put html.stylesheet(\"/look.css\") into head of Html or import it in a stylesheet of this page."
        )),
        Some("server") => {
            let page = site
                .pages
                .iter()
                .find(|page| to_snake_case(&page.name) == own);
            let name = page.map_or(own, |page| &page.name);
            let why = page.and_then(Page::served).unwrap_or_default();
            format!(
                "{files} holds {name}, and no file can hold that page: {why}. Take it out of {files}."
            )
        }
        Some("nowhere") => {
            let place = link.parse().ok().and_then(|place: usize| links.get(place));
            let why = format!(
                "This link leads to {first}, and {} gives an Error for that page. Link another page, or give this one a view.",
                site.view
            );
            let Link { module, at, .. } = place.expect("a link of the plan");
            return Diagnostic::at("H010", module, *at, why);
        }
        Some("repeated") => {
            let (one, two) = link.split_once(' ').unwrap_or_default();
            repeated(files, &first, one, two)
        }
        Some("absent") => format!(
            "{files} holds the page {first}, and {} gives an Error for it. Take the page out of {files}, or give it a view.",
            site.view
        ),
        Some("link") => format!(
            "The page {first} has a link to {}, which leads nowhere. If it is a page, add its value to {files}. If it is a file, put it in {DIR}/.",
            quote(link)
        ),
        Some("twice") => format!(
            "Two things have the address {first}: a page and a file in {DIR}/, or two pages whose names differ only in a way that this disk does not keep. Rename one."
        ),
        Some("slash") => format!(
            "The page {first} can have no file, because one of its values has a / in it, and a host of files would look in another folder. Give the field another value, or serve the site instead of its files."
        ),
        _ => format!(
            "The page {first} can have no file, because its address is no name that a folder can have. Give the field another value."
        ),
    };
    Diagnostic::project("H010", Message::from(message))
}
