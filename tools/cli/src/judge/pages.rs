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
pub(super) const LOST: &str = "404.html";

/// The texts of the pages, one file each, so that a large site is never in memory at once.
pub(super) struct Judged {
    dir: TempDir,
    /// The address of a page, or the equation that gives it, and its file.
    pages: Vec<(String, String)>,
    pub left: Vec<Left>,
    pub stopped: Vec<Stopped>,
}

/// A page whose view stopped, or took more than a view may.
pub(super) struct Stopped {
    pub page: String,
    pub why: String,
}

/// Pages that nobody could judge for one reason.
pub(super) struct Left {
    pub pages: Vec<String>,
    pub why: String,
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

/// The pages of the site, or the one at the address `wanted`, and those that these equations
/// without effects give. Each has its module, its name and what it gets.
pub(super) fn judged(
    app: &Checked,
    site: Option<(&Site, Option<&str>)>,
    equations: &[(String, String, String)],
) -> Result<Judged, Diagnostic> {
    let mut body = Vec::new();
    let mut lost = None;
    if let Some((site, wanted)) = site {
        body.push(asked(site, wanted));
        let any = |_: &&String| wanted.is_none_or(|own| own == LOST);
        let pure = |name: &&String| app.effects[*name].is_empty();
        lost = site.missing.as_ref().filter(any).filter(pure);
    }
    let render = |file: &str, name: &str, page: String, given: &str| {
        let name = binary(name);
        format!("alone(\"{file}\", {name}, fun() -> 'aiv@html':render({page}({given})) end)")
    };
    let mut own = Vec::new();
    if let Some(name) = lost {
        body.push(render("lost.html", LOST, called(name), ""));
        own.push((LOST.to_owned(), "lost.html".to_owned()));
    }
    let mut values = BTreeMap::<&str, Vec<String>>::new();
    for (at, (module, name, given)) in equations.iter().enumerate() {
        let file = format!("equation{at}.html");
        let key = format!("{module}.{name}");
        body.push(render(&file, &key, call(module, name), given));
        // The contract has the function with a parameter, so its module exports it already.
        if given.is_empty() {
            let value = escape_erlang_existing_name(name).to_owned();
            values.entry(module).or_default().push(value);
        }
        own.push((key, file));
    }
    let dir = runtime::judged(app, &body.join(",\n        "), &values)?;
    let told = fs::read_to_string(dir.path().join("pages")).unwrap_or_default();
    let stopped = |line: &str| match line.split('\t').collect::<Vec<_>>()[..] {
        ["failed", _, page, why, place] => Some(Stopped {
            page: page.to_owned(),
            why: super::stopped(why, place),
        }),
        _ => None,
    };
    let stopped: Vec<_> = told.lines().filter_map(stopped).collect();
    let (mut pages, left) = match site {
        Some((site, wanted)) => given(app, site, wanted, &told)?,
        None => Default::default(),
    };
    pages.extend(own.into_iter().filter(|(name, _)| stopped.iter().all(|page| page.page != *name)));
    if let Some((site, Some(address))) = site.filter(|_| pages.is_empty() && stopped.is_empty()) {
        let why = match left.first() {
            Some(Left { why, .. }) => format!("{address} cannot be judged, because {why}."),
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
    Ok(Judged {
        dir,
        pages,
        left,
        stopped,
    })
}

/// The call that writes the pages of a site: each one without a field in its path, with its
/// state at the start, and the values that the contract names for the others.
fn asked(site: &Site, wanted: Option<&str>) -> String {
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
    format!(
        "site([{}], {values}, [{}], fun(Page) -> {view} end)",
        addresses.join(","),
        tags.join(",")
    )
}

/// The pages that the program wrote into this folder, and the others with the reason.
fn given(
    app: &Checked,
    site: &Site,
    wanted: Option<&str>,
    told: &str,
) -> Result<(Vec<(String, String)>, Vec<Left>), Diagnostic> {
    let mut pages: Vec<(String, String)> = Vec::new();
    let (mut seen, mut absent) = (BTreeSet::new(), Vec::new());
    for line in told.lines() {
        let [what, tag, address, ..] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err(Diagnostic::project(
                "N105",
                "The judge has lost a page. The Kit is at fault. Report it.",
            ));
        };
        seen.insert(tag);
        match what {
            "page" => pages.push((address.to_owned(), format!("{}.html", pages.len()))),
            "absent" => absent.push(address.to_owned()),
            _ => {}
        }
    }
    let (mut acting, mut effects, mut open) = (Vec::new(), BTreeSet::new(), Vec::new());
    for page in &site.pages {
        let found = seen.contains(&*to_snake_case(&page.name));
        if !page.effects.is_empty() && (wanted.is_none() || found) {
            acting.push(page.name.clone());
            effects.extend(&page.effects);
        } else if wanted.is_none() && !found {
            open.push(page.name.clone());
        }
    }
    if let Some(name) = &site.missing
        && wanted.is_none_or(|own| own == LOST)
        && !app.effects[name].is_empty()
    {
        acting.push(LOST.to_owned());
        effects.extend(&app.effects[name]);
    }
    let effects = effects.into_iter().cloned().collect::<Vec<_>>().join(", ");
    let value = match &site.write {
        Some(files) => format!("{files} has no value for it. Add one there"),
        None => format!(
            "nothing names its values. Give them with aivk form pages/{} write=MODULE.VALUE",
            site.module
        ),
    };
    let left = [
        (
            acting,
            format!(
                "the data comes from an effect: {effects}. Put what builds the page into a function without effects that takes the data, and call it with sample values in an equation without parameters, as sample = tasks([Task(\"Paint\")])"
            ),
        ),
        (
            open,
            format!("the address has a field, and {value}, or judge one address with --page"),
        ),
        (absent, format!("{} gives an Error there", site.view)),
    ];
    let left = left.into_iter().filter(|(pages, _)| !pages.is_empty());
    let left = left.map(|(pages, why)| Left { pages, why }).collect();
    Ok((pages, left))
}
