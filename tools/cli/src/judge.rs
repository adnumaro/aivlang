//! The judge of a page. It works out from the page what a person with a screen reader or a
//! keyboard gets, and refuses what is wrong with the repair. No browser runs.
use crate::{Diagnostic, describe, project::Checked};
use aiv_core::{
    ast::TypedFunction,
    type_::{Type, collapse_links},
};
use aiv_transition::show::{self, Message, Name, Shown};
use aiv_transition::shown;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

mod pages;
mod rules;
#[cfg(test)]
mod tests;
mod tree;
#[cfg(feature = "server")]
pub(crate) mod walk;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// Judge only this page: an address of the site, or an equation without parameters.
    #[arg(long, value_name = "PAGE")]
    page: Option<String>,
    /// Print what a screen reader gets from each page.
    #[arg(long)]
    tree: bool,
    #[arg(long)]
    pub json: bool,
}

/// Whether a function gives a document of aiv/html.
fn gives_page(fun: &TypedFunction) -> bool {
    matches!(&*collapse_links(fun.return_type.clone()),
        Type::Named { module, name, .. } if module == "aiv/html" && name == "Html")
}

/// A finding with everything that says where it is, once for all pages that have it.
struct Defect {
    code: &'static str,
    rule: &'static str,
    message: String,
    place: Option<(String, u32)>,
    pages: BTreeSet<String>,
}

type Functions<'a> = Vec<(&'a String, &'a str, &'a TypedFunction)>;

/// These functions and all that they use.
fn reached(functions: &Functions, mut next: Vec<String>) -> BTreeSet<String> {
    let all = functions.iter();
    let all: BTreeMap<_, _> = all
        .map(|(module, name, fun)| (format!("{module}.{name}"), *fun))
        .collect();
    let mut reached = BTreeSet::new();
    while let Some(name) = next.pop() {
        if let Some(fun) = all.get(&name).filter(|_| reached.insert(name.clone())) {
            next.extend(describe::uses(fun));
        }
    }
    reached
}

/// The pages of the site, and those that equations without parameters give. In a site such an
/// equation counts if no page uses it: it is there to be judged, with sample values for a page
/// whose data only a request gives.
fn judged(
    app: &Checked,
    functions: &Functions,
    wanted: Option<&str>,
) -> Result<pages::Judged, Diagnostic> {
    let site = app.pages.as_ref();
    let address = wanted.is_some_and(|page| page.starts_with('/') || page == pages::LOST);
    if let Some(site) = site.filter(|_| address) {
        return pages::judged(app, Some((site, wanted)), &[]);
    }
    let used = match site {
        Some(site) if wanted.is_none() => {
            let own = [Some(&site.view), site.missing.as_ref()];
            reached(functions, own.into_iter().flatten().cloned().collect())
        }
        _ => BTreeSet::new(),
    };
    let mut all = Vec::new();
    for (module, name, fun) in functions.iter().filter(|(.., fun)| gives_page(fun)) {
        let key = format!("{module}.{name}");
        let pure = app.effects.get(&key).is_none_or(BTreeSet::is_empty);
        let own = wanted.is_none_or(|page| page == key) && !used.contains(&key);
        let given = match site.filter(|site| site.sign_in.as_ref() == Some(&key)) {
            Some(site) => asked_for(site),
            None => fun.arguments.is_empty().then(String::new),
        };
        if let Some(given) = given.filter(|_| pure && own) {
            all.push((module.to_string(), name.to_string(), given));
        }
    }
    all.sort();
    let site = site.filter(|_| wanted.is_none());
    if all.is_empty() && site.is_none() {
        let why = match wanted {
            Some(page) if app.pages.is_some() => shown![Name(page), " is no equation without parameters and effects that gives an Html, and an address of this site starts with /. aivk judge without --page finds all of them."],
            Some(page) => shown![Name(page), " is no equation without parameters and effects that gives an Html. aivk judge without --page finds them all."],
            None => "No equation without parameters gives an Html, so there is nothing to judge. Write one with example values, as front = page(\"Lima\", 30).".into(),
        };
        return Err(Diagnostic::project("Y010", why));
    }
    pages::judged(app, site.map(|site| (site, None)), &all)
}

/// A page for the function that asks somebody to sign in: one that needs it, or any other. An
/// address with a field says nothing about its value, so then somebody calls it with one.
fn asked_for(site: &crate::pages::Site) -> Option<String> {
    let of = |closed: bool| site.pages.iter().filter(move |page| page.closed == closed);
    let address = of(true).chain(of(false)).find_map(crate::pages::Page::fixed)?;
    let address = crate::pages::binary(&address);
    Some(format!("element(2, 'aiv@pages':read({address}))"))
}

fn functions(app: &Checked) -> Functions<'_> {
    app.modules
        .iter()
        .flat_map(|(module, ast)| {
            let all = ast.definitions.functions.iter();
            all.filter_map(move |fun| Some((module, fun.name.as_ref()?.1.as_str(), fun)))
        })
        .collect()
}

/// What a view did instead of giving a page, in the words of the program that asked it.
fn stopped(why: &str, place: &str) -> String {
    match why {
        "time" => "takes more than a second".into(),
        "memory" => "needs too much memory".into(),
        "asks" => "asks the service more than 32 times".into(),
        _ if place.is_empty() => "stops".into(),
        _ => format!("stops in {place}"),
    }
}

/// What helps against that.
fn repair(why: &str) -> &'static str {
    match why {
        "time" | "memory" => {
            "A served page has a second and 32 MB for every value, so show fewer things on one page or compute less for each."
        }
        "asks" => {
            "A page may ask 32 times. Read the records with list, which asks once, and not one by one."
        }
        _ => {
            "The service accepts the records that this page shows, so the view needs a row for each of them."
        }
    }
}

fn unread(name: &str) -> Diagnostic {
    Diagnostic::project(
        "N105",
        format!("aiv/html wrote the page {name} in a way that the judge does not know. The Kit is at fault. Report it."),
    )
}

/// Print each finding with its place, or leave that to a report. It comes back for one.
fn tell(
    root: &Path,
    app: &Checked,
    functions: &Functions,
    found: &[Defect],
    quiet: bool,
) -> Result<Vec<serde_json::Value>, Diagnostic> {
    let sources = crate::project::load(root)?;
    let mut report = Vec::new();
    for defect in found {
        let Defect {
            code, rule, place, ..
        } = defect;
        let message = Message::from(defect.message.clone());
        let mut entry = json!({"code":code, "rule":rule, "message":message, "pages":defect.pages});
        let mut lines = Vec::new();
        if let Some((module, offset)) = place
            && let Some(source) = sources.get(module)
        {
            let at = app.corrections.place(module, *offset as usize);
            let (row, column) = crate::position(source, at);
            let file = format!("src/{module}.{}", crate::EXT);
            let holder = functions
                .iter()
                .filter(|(other, _, fun)| *other == module && fun.location.start <= *offset);
            let holder = holder.max_by_key(|(.., fun)| fun.location.start);
            let holder = holder.map_or(module.clone(), |(_, name, _)| format!("{module}.{name}"));
            entry["function"] = json!(holder);
            entry["file"] = json!(file);
            entry["line"] = json!(row);
            entry["column"] = json!(column);
            let first = defect.pages.first().expect("a page with the defect");
            let page = match defect.pages.len() - 1 {
                0 if *first == holder => "".into(),
                0 => shown![" · ", Name(first)],
                more => shown![" · ", Name(first), " and ", more, " more"],
            };
            lines.push(shown![
                "  ",
                Name(&file),
                ":",
                row,
                ":",
                column,
                " · ",
                Name(&holder),
                page
            ]);
            if !quiet {
                show::refusal(code, &message, None);
                lines.into_iter().for_each(show::warn);
                show::excerpt(source.lines().nth(row - 1).unwrap_or_default(), column);
            }
        } else if !quiet {
            show::refusal(code, &message, None);
        }
        report.push(entry);
    }
    Ok(report)
}

/// Judge the pages of a project. The answer says whether all of them are right.
pub(crate) fn run(root: &Path, app: &Checked, args: &Args) -> Result<bool, Diagnostic> {
    let functions = functions(app);
    let judged = judged(app, &functions, args.page.as_deref())?;
    let names = judged.names();
    let mut trees = Vec::new();
    let mut forms = false;
    let mut found = Vec::<Defect>::new();
    let mut known = BTreeMap::new();
    for (at, name) in names.iter().enumerate() {
        let text = judged.text(at)?;
        let page = tree::read(&text).ok_or_else(|| unread(name))?;
        for finding in rules::judge(&page) {
            let place = finding
                .place
                .map(|(module, offset)| (module.to_owned(), offset));
            // A layout has its defects once, however many pages use it.
            let at = *known
                .entry((finding.rule, place.clone()))
                .or_insert_with(|| {
                    found.push(Defect {
                        code: finding.code,
                        rule: finding.rule,
                        message: finding.message,
                        place,
                        pages: BTreeSet::new(),
                    });
                    found.len() - 1
                });
            found[at].pages.insert(name.clone());
        }
        if args.tree {
            let sends = |node: &tree::Node| node.tag == "form" && node.get("method") == Some("post");
            forms |= app.web.is_some() && page.nodes.iter().any(sends);
            trees.push(page.print());
        }
    }
    for page in &judged.stopped {
        found.push(Defect {
            code: "Y015",
            rule: "failed-page",
            message: format!("The view {} for {}. A served page has a second and 32 MB, and it has to come for every value.", page.why, page.page),
            place: None,
            pages: BTreeSet::from([page.page.clone()]),
        });
    }
    // One file after the other, as somebody repairs them.
    found.sort_by(|a, b| a.place.cmp(&b.place));
    let mut unjudged = match &app.pages {
        None if args.page.is_none() => unjudged(&functions, &names),
        _ => Vec::new(),
    };
    if names.is_empty() && judged.stopped.is_empty() {
        unjudged.push(("".into(), "Nothing of this site was judged.".into()));
    }

    let mut report = tell(root, app, &functions, &found, args.json)?;
    for (name, message) in &unjudged {
        if !args.json {
            show::refusal("Y010", message, None);
        }
        report.push(json!({"code":"Y010", "rule":"unjudged", "message":message, "pages":[], "function":name}));
    }
    let good = report.is_empty();
    if args.json {
        let left = judged.left.iter();
        let left: Vec<_> = left
            .map(|left| json!({"pages":left.pages, "why":left.why}))
            .collect();
        let mut answer = json!({"ok":good, "pages":names, "findings":report, "not_judged":left});
        if args.tree {
            answer["trees"] = json!(names.iter().zip(&trees).collect::<BTreeMap<_, _>>());
        }
        show::json(&answer);
        return Ok(good);
    }
    for tree in &trees {
        show::page(tree);
    }
    if forms {
        show::say("Nobody asks for a page here, so it has the forms of everybody. aivk walk judges it as each person gets it.".into());
    }
    let say = if good { show::say } else { show::warn };
    for left in &judged.left {
        let pages = left.pages.iter().map(|page| Name(page).into());
        say(shown![
            Shown::list(pages, ", "),
            " · Not judged, because ",
            &Message::from(left.why.clone()),
            "."
        ]);
    }
    let count = names.len() + judged.stopped.len();
    let left: usize = judged.left.iter().map(|left| left.pages.len()).sum();
    let left = match left {
        0 => "".into(),
        left => shown![" · ", left, " not judged"],
    };
    let pages = shown![count, if count == 1 { " page" } else { " pages" }, left];
    if good {
        show::say(shown!["OK · ", pages]);
    } else {
        let count = report.len();
        show::warn(shown![
            count,
            if count == 1 { " finding" } else { " findings" },
            " in ",
            pages
        ]);
    }
    Ok(good)
}

/// The functions that give a page from parameters and that no judged page comes from.
fn unjudged(functions: &Functions, pages: &[String]) -> Vec<(String, Message)> {
    let reached = reached(functions, pages.to_vec());
    let left = functions
        .iter()
        .filter(|(.., fun)| gives_page(fun))
        .map(|(module, name, _)| format!("{module}.{name}"))
        .filter(|name| !reached.contains(name));
    left.map(|name| {
        let why: Shown = shown![Name(&name), " gives an Html, and no page that was judged comes from it. Call it with example values in an equation without parameters."];
        let why = why.into();
        (name, why)
    })
    .collect()
}
