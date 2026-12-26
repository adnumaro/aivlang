//! The pages that the judge reads. A program of its own writes them, with the view and the
//! values of the project, and every part says where the source builds it.
use crate::{
    Diagnostic, backend,
    pages::{Page, Site, binary},
    project::Checked,
    runtime,
};
use aiv_core::{erlang::escape_erlang_existing_name, strings::to_snake_case};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};
use tempfile::TempDir;

/// What `aivk build` calls the page for an address that leads to none.
const LOST: &str = "404.html";

/// The texts of the pages, one file each, so that a large site is never in memory at once.
pub(super) struct Judged {
    dir: TempDir,
    /// The address of a page, or the equation that gives it, and its file.
    pages: Vec<(String, String)>,
    /// What nobody could judge, and why.
    pub left: Vec<(String, String)>,
}

impl Judged {
    pub fn names(&self) -> Vec<String> {
        self.pages.iter().map(|(name, _)| name.clone()).collect()
    }
    pub fn text(&self, at: usize) -> Result<String, Diagnostic> {
        Ok(fs::read_to_string(self.dir.path().join(&self.pages[at].1))?)
    }
}

/// The function in the program for one of the source.
fn call(module: &str, name: &str) -> String {
    let name = escape_erlang_existing_name(name);
    format!("'{}':{name}", backend::beam_name(module))
}
fn called(key: &str) -> String {
    let (module, name) = key.split_once('.').expect("a judged name");
    call(module, name)
}

/// The pages that these equations without parameters and effects give.
pub(super) fn equations(
    app: &Checked,
    equations: &[(String, String)],
) -> Result<Judged, Diagnostic> {
    let mut values = BTreeMap::<&str, Vec<String>>::new();
    let mut calls = Vec::new();
    let mut pages = Vec::new();
    for (at, (module, name)) in equations.iter().enumerate() {
        let file = format!("{at}.html");
        let page = call(module, name);
        calls.push(format!(
            "ok = file:write_file(\"{file}\", 'aiv@html':render({page}()))"
        ));
        let own = escape_erlang_existing_name(name).to_owned();
        values.entry(module).or_default().push(own);
        pages.push((format!("{module}.{name}"), file));
    }
    let dir = runtime::judged(app, &calls.join(",\n        "), "", &values)?;
    let left = Vec::new();
    Ok(Judged { dir, pages, left })
}

/// The pages of a site: each one without a field in its path, with its state at the start,
/// the values that the contract names for the others, and the page for a wrong address. Or
/// only the page at the address `wanted`.
pub(super) fn site(app: &Checked, site: &Site, wanted: Option<&str>) -> Result<Judged, Diagnostic> {
    let pure = || site.pages.iter().filter(|page| page.effects.is_empty());
    let addresses: Vec<String> = match wanted {
        None => pure().filter_map(Page::fixed).collect(),
        Some(LOST) => Vec::new(),
        Some(address) => vec![address.to_owned()],
    };
    let addresses: Vec<_> = addresses.iter().map(|address| binary(address)).collect();
    let values = site.write.as_ref().filter(|_| wanted.is_none());
    let values = values.map_or("[]".into(), |name| format!("{}()", called(name)));
    let tags: Vec<_> = pure()
        .map(|page| format!("'{}'", to_snake_case(&page.name)))
        .collect();
    let view = format!("{}(Page)", called(&site.view));
    // The same text as in a build, with the address of the page in its head.
    let view = match site.tries {
        true => format!(
            "case {view} of {{ok, Html}} -> 'aiv@pages':document(Page, Html); _ -> absent end"
        ),
        false => format!("'aiv@pages':document(Page, {view})"),
    };
    let mut body = format!(
        "site([{}], {values}, [{}], fun(Page) -> {view} end)",
        addresses.join(","),
        tags.join(",")
    );
    let mut left = Vec::new();
    let mut lost = None;
    if let Some(name) = site
        .missing
        .as_ref()
        .filter(|_| wanted.is_none_or(|own| own == LOST))
    {
        match crate::pages::acts(&app.effects[name]) {
            Some(why) => left.push((LOST.to_owned(), format!("{name} {why}"))),
            None => {
                body += &format!(
                    ",\n        ok = file:write_file(\"missing.html\", 'aiv@html':render({}()))",
                    called(name)
                );
                lost = Some((LOST.to_owned(), "missing.html".to_owned()));
            }
        }
    }
    let dir = runtime::judged(app, &body, aiv_runtime::JUDGE, &BTreeMap::new())?;
    let told = fs::read_to_string(dir.path().join("pages"))?;
    let mut pages: Vec<(String, String)> = Vec::new();
    let mut seen = BTreeSet::new();
    for line in told.lines() {
        let [what, tag, address] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err(Diagnostic::project(
                "N105",
                "The judge has lost a page. The Kit is at fault. Report it.",
            ));
        };
        seen.insert(tag);
        match what {
            "page" => pages.push((address.to_owned(), format!("{}.html", pages.len()))),
            "absent" => left.push((
                address.to_owned(),
                format!("{} gives an Error for it", site.view),
            )),
            _ => {}
        }
    }
    pages.extend(lost);
    for page in &site.pages {
        let tag = to_snake_case(&page.name);
        let why = page.acts().or_else(|| {
            (wanted.is_none() && !seen.contains(&*tag)).then(|| match &site.write {
                Some(files) => format!("its address has a field, and {files} has no value of it. Add one there, or judge one address with --page"),
                None => format!("its address has a field, and nothing names its values. Give them with aivk form pages/{} write=MODULE.VALUE, or judge one address with --page", site.module),
            })
        });
        if let Some(why) = why.filter(|_| wanted.is_none() || seen.contains(&*tag)) {
            left.push((page.name.clone(), why));
        }
    }
    if let Some(address) = wanted.filter(|_| pages.is_empty()) {
        let why = match left.pop() {
            Some((_, why)) => format!("{address} cannot be judged, because {why}."),
            None if address == LOST => format!(
                "This site names no page for an address that leads to none. Name one with aivk form pages/{} missing=MODULE.VALUE.",
                site.module
            ),
            None => format!(
                "{address} leads to no page of this site. aivk inspect lists the address of each page."
            ),
        };
        return Err(Diagnostic::project("Y010", why));
    }
    Ok(Judged { dir, pages, left })
}
