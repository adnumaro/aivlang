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

/// The pages of the site, or without one those that equations without parameters give.
fn judged(
    app: &Checked,
    functions: &Functions,
    wanted: Option<&str>,
) -> Result<pages::Judged, Diagnostic> {
    if let Some(site) = &app.pages {
        return pages::site(app, site, wanted);
    }
    let mut all = Vec::new();
    for (module, name, fun) in functions.iter().filter(|(.., fun)| gives_page(fun)) {
        let key = format!("{module}.{name}");
        let pure = app.effects.get(&key).is_none_or(BTreeSet::is_empty);
        if fun.arguments.is_empty() && pure && wanted.is_none_or(|page| page == key) {
            all.push((module.to_string(), name.to_string()));
        }
    }
    if all.is_empty() {
        let why = match wanted {
            Some(page) => shown![Name(page), " is no equation without parameters and effects that gives an Html. aivk judge without --page finds them all."],
            None => "No equation without parameters gives an Html, so there is nothing to judge. Write one with example values, as front = page(\"Lima\", 30).".into(),
        };
        return Err(Diagnostic::project("Y010", why));
    }
    all.sort();
    pages::equations(app, &all)
}

/// Judge the pages of a project. The answer says whether all of them are right.
pub(crate) fn run(root: &Path, app: &Checked, args: &Args) -> Result<bool, Diagnostic> {
    let functions: Functions = app
        .modules
        .iter()
        .flat_map(|(module, ast)| {
            let all = ast.definitions.functions.iter();
            all.filter_map(move |fun| Some((module, fun.name.as_ref()?.1.as_str(), fun)))
        })
        .collect();
    let judged = judged(app, &functions, args.page.as_deref())?;
    let names = judged.names();
    let mut trees = Vec::new();
    let mut found = Vec::<Defect>::new();
    let mut known = BTreeMap::new();
    for (at, name) in names.iter().enumerate() {
        let text = judged.text(at)?;
        let page = tree::read(&text).ok_or_else(|| {
            Diagnostic::project("N105", format!("aiv/html wrote the page {name} in a way that the judge does not know. The Kit is at fault. Report it."))
        })?;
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
            trees.push(page.print());
        }
    }
    // One file after the other, as somebody repairs them.
    found.sort_by(|a, b| a.place.cmp(&b.place));
    let mut unjudged = match &app.pages {
        None if args.page.is_none() => unjudged(&functions, &names),
        _ => Vec::new(),
    };
    if names.is_empty() {
        unjudged.push(("".into(), "Nothing of this site was judged.".into()));
    }

    let sources = crate::project::load(root)?;
    let mut report = Vec::new();
    for defect in &found {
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
            if !args.json {
                show::refusal(code, &message, None);
                lines.into_iter().for_each(show::warn);
                show::excerpt(source.lines().nth(row - 1).unwrap_or_default(), column);
            }
        } else if !args.json {
            show::refusal(code, &message, None);
        }
        report.push(entry);
    }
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
            .map(|(page, why)| json!({"page":page, "why":why}))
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
    let say = if good { show::say } else { show::warn };
    for (name, why) in &judged.left {
        say(shown![
            Name(name),
            " · Not judged, because ",
            &Message::from(why.clone()),
            "."
        ]);
    }
    let count = names.len();
    let pages = shown![count, if count == 1 { " page" } else { " pages" }];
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
    let all = functions.iter();
    let all: BTreeMap<_, _> = all
        .map(|(module, name, fun)| (format!("{module}.{name}"), *fun))
        .collect();
    let mut reached: BTreeSet<String> = BTreeSet::new();
    let mut next: Vec<String> = pages.to_vec();
    while let Some(name) = next.pop() {
        if let Some(fun) = all.get(&name).filter(|_| reached.insert(name.clone())) {
            next.extend(describe::uses(fun));
        }
    }
    let left = all
        .iter()
        .filter(|(name, fun)| gives_page(fun) && !reached.contains(*name));
    left.map(|(name, _)| {
        let why: Shown = shown![Name(name), " gives an Html, and no page that was judged comes from it. Call it with example values in an equation without parameters."];
        (name.clone(), why.into())
    })
    .collect()
}
