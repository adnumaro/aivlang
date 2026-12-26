//! The judge of a page. It works out from the page what a person with a screen reader or a
//! keyboard gets, and refuses what is wrong with the repair. No browser runs.
use crate::{Diagnostic, describe, project::Checked, runtime};
use aiv_core::{
    ast::TypedFunction,
    type_::{Type, collapse_links},
};
use aiv_transition::show::{self, Message, Name, Shown};
use aiv_transition::shown;
use rules::Finding;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

mod rules;
#[cfg(test)]
mod tests;
mod tree;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// Judge only this page, an equation without parameters.
    #[arg(long, value_name = "MODULE.NAME")]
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
struct Defect<'a> {
    first: Finding<'a>,
    pages: BTreeSet<&'a str>,
}

/// Judge the pages of a project. The answer says whether all of them are right.
pub(crate) fn run(root: &Path, app: &Checked, args: &Args) -> Result<bool, Diagnostic> {
    let functions = || {
        app.modules.iter().flat_map(|(module, ast)| {
            let all = ast.definitions.functions.iter();
            all.filter_map(move |fun| Some((module, fun.name.as_ref()?.1.as_str(), fun)))
        })
    };
    let key = |module: &str, name: &str| format!("{module}.{name}");
    let mut pages = Vec::new();
    for (module, name, fun) in functions().filter(|(.., fun)| gives_page(fun)) {
        let key = key(module, name);
        let pure = app.effects.get(&key).is_none_or(BTreeSet::is_empty);
        if fun.arguments.is_empty() && pure && args.page.as_ref().is_none_or(|page| *page == key) {
            pages.push((module.clone(), name.to_string()));
        }
    }
    if pages.is_empty() {
        let why = match &args.page {
            Some(page) => shown![Name(page), " is no equation without parameters and effects that gives an Html. aivk judge without --page finds them all."],
            None => "No equation without parameters gives an Html, so there is nothing to judge. Write one with example values, as front = page(\"Lima\", 30).".into(),
        };
        return Err(Diagnostic::project("Y010", why));
    }
    pages.sort();
    let names: Vec<_> = pages
        .iter()
        .map(|(module, name)| key(module, name))
        .collect();
    let texts = runtime::pages(app, &pages)?;
    let mut trees = Vec::new();
    let mut found = Vec::<Defect>::new();
    let mut known = BTreeMap::new();
    for (name, text) in names.iter().zip(&texts) {
        let page = tree::read(text).ok_or_else(|| {
            Diagnostic::project("N105", format!("aiv/html wrote the page {name} in a way that the judge does not know. The Kit is at fault. Report it."))
        })?;
        for finding in rules::judge(&page) {
            // A layout has its defects once, however many pages use it.
            let at = *known
                .entry((finding.rule, finding.place))
                .or_insert_with(|| {
                    found.push(Defect {
                        first: finding,
                        pages: BTreeSet::new(),
                    });
                    found.len() - 1
                });
            found[at].pages.insert(name);
        }
        if args.tree {
            trees.push(page.print());
        }
    }
    // One file after the other, as somebody repairs them.
    found.sort_by_key(|defect| defect.first.place);
    let unjudged = if args.page.is_some() {
        Vec::new()
    } else {
        unjudged(functions(), &names)
    };

    let sources = crate::project::load(root)?;
    let mut report = Vec::new();
    for defect in &found {
        let Finding {
            code,
            rule,
            place,
            message,
        } = &defect.first;
        let message = Message::from(message.clone());
        let mut entry = json!({"code":code, "rule":rule, "message":message, "pages":defect.pages});
        let mut lines = Vec::new();
        if let Some((module, offset)) = place
            && let Some(source) = sources.get(*module)
        {
            let at = app.corrections.place(module, *offset as usize);
            let (row, column) = crate::position(source, at);
            let file = format!("src/{module}.{}", crate::EXT);
            let holder = functions()
                .filter(|(other, _, fun)| other == module && fun.location.start <= *offset);
            let holder = holder.max_by_key(|(.., fun)| fun.location.start);
            let holder = holder.map_or(module.to_string(), |(_, name, _)| key(module, name));
            entry["function"] = json!(holder);
            entry["file"] = json!(file);
            entry["line"] = json!(row);
            entry["column"] = json!(column);
            let many = defect.pages.len();
            let many = if many > 1 {
                shown![" · ", many, " pages"]
            } else {
                "".into()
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
                many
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
        let mut answer = json!({"ok":good, "pages":names, "findings":report});
        if args.tree {
            answer["trees"] = json!(names.iter().zip(&trees).collect::<BTreeMap<_, _>>());
        }
        show::json(&answer);
        return Ok(good);
    }
    for tree in &trees {
        show::page(tree);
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
fn unjudged<'a>(
    functions: impl Iterator<Item = (&'a String, &'a str, &'a TypedFunction)>,
    pages: &[String],
) -> Vec<(String, Message)> {
    let all: BTreeMap<_, _> = functions
        .map(|(module, name, fun)| (format!("{module}.{name}"), fun))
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
