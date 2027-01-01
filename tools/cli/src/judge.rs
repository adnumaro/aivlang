//! The judge of a page. It works out from the page what a person with a screen reader or a
//! keyboard gets, and refuses what is wrong with the repair. Only check also draws pages.
use crate::{Diagnostic, cache, describe, equations::html, project::Checked, runtime::shape_id};
use aiv_core::{
    ast::{
        TypedExpr, TypedFunction,
        visit::{self, Visit},
    },
    type_::{Type, collapse_links},
};
use aiv_transition::show::{self, Message, Name, Shown};
use aiv_transition::shown;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[cfg(feature = "server")]
pub(crate) mod compare;
mod pages;
mod rules;
#[cfg(test)]
mod tests;
mod tree;
pub(crate) use tree::quoted;
#[cfg(feature = "server")]
mod twice;
#[cfg(feature = "server")]
pub(crate) mod walk;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// Judge only this page or case: an address of the site, or an equation without parameters.
    #[arg(long, value_name = "PAGE")]
    page: Option<String>,
    /// Print what a screen reader gets from each page.
    #[arg(long)]
    tree: bool,
    #[arg(long)]
    pub json: bool,
}

/// Whether a function gives this type of aiv/html: a document, or a case about one.
fn gives(fun: &TypedFunction, ty: &str) -> bool {
    matches!(&*collapse_links(fun.return_type.clone()),
        Type::Named { module, name, .. } if module == "aiv/html" && name == ty)
}
fn gives_page(fun: &TypedFunction) -> bool {
    gives(fun, "Html")
}
fn gives_case(fun: &TypedFunction) -> bool {
    gives(fun, "Case")
}

/// A finding with everything that says where it is, once for all pages that have it.
struct Defect {
    code: &'static str,
    rule: &'static str,
    message: Message,
    place: Option<(String, u32)>,
    pages: BTreeSet<String>,
}

impl Defect {
    /// What it says, without an example, the repair and its place.
    #[cfg(feature = "server")]
    fn sentence(&self) -> String {
        self.message.lines().next().unwrap_or_default().to_owned()
    }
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

/// The pages of the site, and those that equations without parameters give, with the cases. In
/// a site such an equation counts if no page uses it: it is there to be judged, with sample
/// values for a page whose data only a request gives.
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
    for (module, name, fun) in functions {
        let case = gives_case(fun);
        if !case && !gives_page(fun) {
            continue;
        }
        let key = format!("{module}.{name}");
        let pure = app.effects.get(&key).is_none_or(BTreeSet::is_empty);
        let own = wanted.is_none_or(|page| page == key) && !used.contains(&key);
        let given = match site.filter(|site| site.sign_in.as_ref() == Some(&key)) {
            Some(site) => asked_for(site),
            None => fun.arguments.is_empty().then(String::new),
        };
        if let Some(given) = given.filter(|_| pure && own) {
            all.push(pages::Equation {
                module: module.to_string(),
                name: name.to_string(),
                given,
                case,
            });
        }
    }
    all.sort_by(|a, b| (&a.module, &a.name).cmp(&(&b.module, &b.name)));
    let site = site.filter(|_| wanted.is_none());
    if all.is_empty() && site.is_none() {
        let why = match wanted {
            Some(page) if app.pages.is_some() => shown![Name(page), " is no equation without parameters and effects that gives an Html or a case, and an address of this site starts with /. aivk judge without --page finds all of them."],
            Some(page) => shown![Name(page), " is no equation without parameters and effects that gives an Html or a case. aivk judge without --page finds them all."],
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
    let address = of(true)
        .chain(of(false))
        .find_map(crate::pages::Page::fixed)?;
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

fn unread(name: &str) -> Diagnostic {
    Diagnostic::project(
        "N105",
        format!(
            "aiv/html wrote the page {name} in a way that the judge does not know. The Kit is at fault. Report it."
        ),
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
    tell_named(root, app, functions, found, quiet, |page| Name(page).into())
}

/// A design supplies its own names, which must be quoted like other foreign text.
fn tell_named(
    root: &Path,
    app: &Checked,
    functions: &Functions,
    found: &[Defect],
    quiet: bool,
    named: impl Fn(&str) -> Shown,
) -> Result<Vec<serde_json::Value>, Diagnostic> {
    let sources = crate::project::load(root)?;
    let mut report = Vec::new();
    for defect in found {
        let Defect {
            code, rule, place, ..
        } = defect;
        let message = &defect.message;
        let mut entry = json!({"code":code, "rule":rule, "message":message, "pages":defect.pages});
        if *rule == "same-color" {
            entry["contrast_ratio"] = json!(1);
        }
        let page = |holder: Option<&str>| match (defect.pages.first(), defect.pages.len()) {
            (Some(first), 1) if Some(first.as_str()) != holder => shown![" · ", named(first)],
            (Some(first), more @ 2..) => shown![" · ", named(first), " and ", more - 1, " more"],
            _ => "".into(),
        };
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
            lines.push(shown![
                "  ",
                Name(&file),
                ":",
                row,
                ":",
                column,
                " · ",
                Name(&holder),
                page(Some(&holder))
            ]);
            if !quiet {
                show::refusal(code, message, None);
                lines.into_iter().for_each(show::warn);
                show::excerpt(source.lines().nth(row - 1).unwrap_or_default(), column);
            }
        } else if !quiet {
            show::refusal(code, message, None);
            // Generated content can widen a page without a source position to point to.
            if matches!(*rule, "same-color" | "page-overflow" | "focus-outside")
                && !defect.pages.is_empty()
            {
                show::warn(shown!["  Page", page(None)]);
            }
        }
        report.push(entry);
    }
    Ok(report)
}

/// Keep only the sheet names. Two variants of a page may load different sets.
type LocalStyles = BTreeSet<(String, BTreeSet<String>)>;

fn local_styles(page: &tree::Page<'_>, looks: Option<&crate::pages::Looks>) -> BTreeSet<String> {
    page.nodes.iter().filter(|n| n.get("rel") == Some("stylesheet"))
        .filter_map(|n| looks?.named(n.get("href")?).map(str::to_owned))
        .collect()
}

/// The pages that were judged, with everything that is wrong on them.
struct Looked {
    judged: pages::Judged,
    names: Vec<String>,
    /// Pages and cases that load a stylesheet or have a local state.
    styled: Vec<usize>,
    /// The second state of a sample, named by its local control.
    toggled: Vec<(usize, String)>,
    /// The pages with a form that stays in the browser. The browser fills each of them in.
    local: Vec<(usize, String)>,
    sheets: LocalStyles,
    found: Vec<Defect>,
    /// What a screen reader gets from each page, if somebody asked for it.
    trees: Vec<String>,
    /// Whether one of these pages has a form that a service offers only to some people.
    forms: bool,
    /// The cases that nobody holds.
    unheld: Vec<(String, Message)>,
    /// How many pages of a service each person got, if somebody has walked through it.
    walked: Option<usize>,
    /// The kinds of its pages that were not all judged, each with how many were and how many the
    /// walk knows.
    partly: Vec<(String, usize, usize)>,
}

impl Looked {
    fn good(&self) -> bool {
        self.found.is_empty() && self.unheld.is_empty()
    }

    /// The number left comes from the walk when a service has one, even if only the sample
    /// pages were rendered again for Chromium.
    fn counts(&self, left: usize) -> Shown {
        let count = self.names.len() - self.judged.cases() + self.judged.stopped.len();
        let left = match left {
            0 => "".into(),
            left => shown![" · ", left, " not judged"],
        };
        let cases = match self.judged.cases() {
            0 => "".into(),
            1 => " · 1 case".into(),
            cases => shown![" · ", cases, " cases"],
        };
        let pages = |count| if count == 1 { " page" } else { " pages" };
        let walked = match self.walked {
            None => "".into(),
            Some(all) => shown![" · ", all, pages(all), " as each person gets them"],
        };
        // Of a service that shows only records there are none but those of a person.
        match self.walked {
            Some(all) if self.names.is_empty() && count == 0 => shown![all, pages(all), " as each person gets them", left],
            _ => shown![count, pages(count), cases, walked, left],
        }
    }

    fn left(&self) -> Vec<serde_json::Value> {
        let left = self.judged.left.iter();
        left.map(|left| json!({"pages":left.pages, "why":left.why})).collect()
    }

    fn failed(&self, findings: usize, left: usize) -> Shown {
        let what = if findings == 1 { " finding" } else { " findings" };
        shown![findings, what, " in ", self.counts(left)]
    }
}

fn look(app: &Checked, functions: &Functions, page: Option<&str>, tree: bool) -> Result<Looked, Diagnostic> {
    let judged = judged(app, functions, page)?;
    let names = judged.names();
    let mut styled = Vec::new();
    let mut toggled = Vec::new();
    let mut local = Vec::new();
    let mut sheets = LocalStyles::new();
    let mut trees = Vec::new();
    let mut forms = false;
    let mut found = Vec::<Defect>::new();
    let mut known = BTreeMap::new();
    let pages = names.len() - judged.cases();
    let page_named = page.is_some();
    let looks = app.statics.as_ref().map(crate::pages::Files::looks);
    for (at, name) in names.iter().enumerate() {
        let text = judged.tree(at);
        let page = tree::read(&text).ok_or_else(|| unread(name))?;
        let toggle = page.nodes.iter().find(|node| node.toggle());
        if let Some(node) = toggle {
            toggled.push((at, format!("{name} [{} checked]", node.get("id").unwrap_or_default())));
        }
        let fills = page.nodes.iter().any(tree::Node::local);
        if fills {
            sheets.insert((name.clone(), local_styles(&page, looks.as_ref())));
            local.push((at, format!("{name} [local forms filled in]")));
        }
        if toggle.is_some() || fills || page.nodes.iter().any(|node| node.get("rel") == Some("stylesheet")) {
            styled.push(at);
        }
        if let Some(missing) = judged.missing(at) {
            found.push(failed_case(functions, name, &missing));
        }
        for finding in rules::judge(&page, app.pages.as_ref(), looks.as_ref()) {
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
                        message: finding.message.into(),
                        place,
                        pages: BTreeSet::new(),
                    });
                    found.len() - 1
                });
            found[at].pages.insert(name.clone());
        }
        // The page of a case shows only if somebody asks for that case.
        if tree && (at < pages || page_named) {
            let sends =
                |node: &tree::Node| node.tag == "form" && node.get("method") == Some("post");
            forms |= app.service() && page.nodes.iter().any(sends);
            trees.push(page.lines.to_owned());
        }
    }
    for page in &judged.stopped {
        found.push(Defect {
            code: "Y015",
            rule: "failed-page",
            message: format!("The view {} for {}. A served page has a second and 32 MB, and it has to come for every value.", page.why, page.page).into(),
            place: None,
            pages: BTreeSet::from([page.page.clone()]),
        });
    }
    // One file after the other, as somebody repairs them.
    found.sort_by(|a, b| a.place.cmp(&b.place));
    let unheld = match page {
        None => unheld(functions, &names),
        Some(_) => Vec::new(),
    };
    Ok(Looked { judged, names, styled, toggled, local, sheets, found, trees, forms, unheld, walked: None, partly: Vec::new() })
}

/// The same with the pages of a service that need a request, as `aivk walk` gets them.
#[cfg(feature = "server")]
fn walk_too(app: &Checked, functions: &Functions, looked: &mut Looked) -> Result<(), Diagnostic> {
    let walk::Judged { pages, found, left, partly, sheets } = walk::judged(app, functions)?;
    looked.sheets.extend(sheets);
    for one in found {
        let same = |old: &&mut Defect| old.rule == one.rule && old.place == one.place;
        match looked.found.iter_mut().find(same) {
            Some(old) => old.pages.extend(one.pages),
            None => looked.found.push(one),
        }
    }
    looked.found.sort_by(|a, b| a.place.cmp(&b.place));
    (looked.walked, looked.partly) = (Some(pages), partly);
    let why = "nobody comes to such a page".to_owned();
    looked.judged.left = Vec::from_iter((!left.is_empty()).then_some(pages::Left { pages: left, why }));
    Ok(())
}

/// Print each finding and each of these, or leave that to a report. All of them come back for one.
fn report(
    root: &Path,
    app: &Checked,
    functions: &Functions,
    looked: &Looked,
    unjudged: &[(String, Message)],
    quiet: bool,
) -> Result<Vec<serde_json::Value>, Diagnostic> {
    let mut report = tell(root, app, functions, &looked.found, quiet)?;
    for (name, message) in unjudged {
        if !quiet {
            show::refusal("Y010", message, None);
        }
        report.push(json!({"code":"Y010", "rule":"unjudged", "message":message, "pages":[], "function":name}));
    }
    Ok(report)
}

/// Judge the pages of a project. The answer says whether all of them are right.
pub(crate) fn run(root: &Path, app: &Checked, args: &Args) -> Result<bool, Diagnostic> {
    let functions = functions(app);
    let looked = look(app, &functions, args.page.as_deref(), args.tree)?;
    let mut unjudged = match &app.pages {
        None if args.page.is_none() => unjudged(&functions, &looked.names),
        _ => Vec::new(),
    };
    unjudged.extend(looked.unheld.iter().cloned());
    if looked.names.is_empty() && looked.judged.stopped.is_empty() {
        unjudged.push(("".into(), "Nothing of this site was judged.".into()));
    }
    let report = report(root, app, &functions, &looked, &unjudged, args.json)?;
    let good = report.is_empty();
    if args.json {
        let mut answer = json!({"ok":good, "pages":looked.names, "findings":report, "not_judged":looked.left()});
        if args.tree {
            answer["trees"] = json!(looked.names.iter().zip(&looked.trees).collect::<BTreeMap<_, _>>());
        }
        show::json(&answer);
        return Ok(good);
    }
    for tree in &looked.trees {
        show::page(&format!("{tree}\n"));
    }
    if looked.forms {
        show::say("Nobody asks for a page here, so it has the forms of everybody. aivk walk judges it as each person gets it.".into());
    }
    let say = if good { show::say } else { show::warn };
    for left in &looked.judged.left {
        let pages = left.pages.iter().map(|page| Name(page).into());
        say(shown![
            Shown::list(pages, ", "),
            " · Not judged, because ",
            &Message::from(left.why.clone()),
            "."
        ]);
    }
    let left = looked.judged.left.iter().map(|left| left.pages.len()).sum();
    match good {
        true => show::say(shown!["OK · ", looked.counts(left)]),
        false => show::warn(looked.failed(report.len(), left)),
    }
    Ok(good)
}

/// What decides a verdict without a browser. A view that the judge calls has no effect, and
/// the records and the clock of a walk are the same each time.
fn made_of(app: &Checked) -> String {
    let files = app.statics.as_ref().map(|files| (files.read_from(), files.drawings()));
    let all = json!(["judged/v5", env!("AIV_KIT_SOURCES"), app.manifest_hash, app.files, files]);
    shape_id(&all.to_string())
}

/// What `aivk check` says about the pages of a site.
pub(crate) struct Verdict {
    pub good: bool,
    /// For a person.
    pub lines: Vec<Shown>,
    /// For a program.
    pub report: serde_json::Value,
}

/// The pages of a report without a finding, for a person: how many there are, and each one that
/// nobody has judged.
fn told(report: &serde_json::Value) -> Option<Vec<Shown>> {
    let many = |n: u64| shown![n as usize, if n == 1 { " page" } else { " pages" }];
    let cases = report["cases"].as_u64()?;
    let pages = (report["pages"].as_array()?.len() as u64).checked_sub(cases)?;
    let walked = report["walked"].as_u64();
    let mut line = vec!["Judged".into()];
    line.extend((pages > 0 || walked.is_none()).then(|| many(pages)));
    match cases {
        0 => {}
        1 => line.push("1 case".into()),
        n => line.push(shown![n as usize, " cases"]),
    }
    if let Some(all) = walked {
        line.push(shown![many(all), " as each person gets them"]);
    }
    let mut lines = vec![Shown::list(line, " · ")];
    for sheet in report.get("local_styles").into_iter().flat_map(|v| v.as_array()).flatten() {
        let kb = format!("{:.2}", sheet["bytes"].as_u64()? as f64 / 1000.0);
        lines.push(shown![Name(sheet["page"].as_str()?), " · Local form stylesheets · ", Name(&kb), " KB"]);
    }
    for left in report["not_judged"].as_array()? {
        let pages: Option<Vec<_>> = left["pages"].as_array()?.iter().map(|page| Some(Name(page.as_str()?).into())).collect();
        let why = Message::from(left["why"].as_str()?.to_owned());
        lines.push(shown![Shown::list(pages?, ", "), " · Not judged, because ", &why, "."]);
    }
    lines.extend(partly(report)?);
    Some(lines)
}

/// The kinds of pages of a report that a check has not judged as a whole, for a person.
fn partly(report: &serde_json::Value) -> Option<Vec<Shown>> {
    let line = |one: &serde_json::Value| {
        let [judged, known] = [&one["judged"], &one["known"]].map(|n| n.as_u64());
        Some(shown![Name(one["page"].as_str()?), " · Judged ", judged? as usize, " of the ", known? as usize, " pages that the check knows. aivk walk judges up to 1000 for each person."])
    };
    report["partly_judged"].as_array()?.iter().map(line).collect()
}

#[derive(clap::Args)]
pub(crate) struct Drawing {
    /// Require a fresh Chromium check of all rendered pages. By default the server Kit checks pages with stylesheets, html.toggle or html.local_form.
    #[arg(long)]
    pub browser: bool,
    /// Judge the pages without starting Chromium or reading earlier browser measurements.
    #[arg(long, conflicts_with = "browser")]
    no_browser: bool,
}

/// A successful judgment without a browser. Keep the number of views to draw, never their HTML.
#[derive(serde::Serialize, serde::Deserialize)]
struct Judgment {
    report: serde_json::Value,
    styled: usize,
    toggled: usize,
    local: usize,
    walked: Option<usize>,
}

impl Judgment {
    fn read(made: &str) -> Option<Self> {
        let saved: Self = serde_json::from_str(&cache::read(made)?).ok()?;
        let report = &saved.report;
        if report["ok"] != true || !report["findings"].as_array()?.is_empty()
            || report.get("browser").is_some() || report["walked"] != json!(saved.walked)
            || saved.styled > report["pages"].as_array()?.len()
            || saved.toggled.max(saved.local) > saved.styled
        {
            return None;
        }
        told(report)?;
        Some(saved)
    }

    fn new(looked: &Looked, app: &Checked) -> Self {
        let mut report = json!({"ok":true, "pages":looked.names, "cases":looked.judged.cases(), "walked":looked.walked,
            "findings":[], "not_judged":looked.left(),
            "partly_judged":looked.partly.iter().map(|(page, judged, known)| json!({"page":page, "judged":judged, "known":known})).collect::<Vec<_>>()});
        if !looked.sheets.is_empty() {
            report["local_styles"] = looked.sheets.iter().map(|(page, names)| {
                let bytes = app.statics.as_ref().map_or(0, |files| files.local_bytes(names));
                json!({"page":page, "bytes":bytes})
            }).collect::<Vec<_>>().into();
        }
        Self { report, styled: looked.styled.len(), toggled: looked.toggled.len(), local: looked.local.len(), walked: looked.walked }
    }
}

/// Judge the pages of a site for `aivk check`, those of a service as each person gets them. A page
/// that nobody can judge here fails nothing, and a line names it. Only a check trusts the cache.
pub(crate) fn check(root: &Path, app: &Checked, json: bool, drawing: &Drawing) -> Result<Verdict, Diagnostic> {
    let made = made_of(app);
    let mut rendered = None;
    let judged = match Judgment::read(&made) {
        Some(saved) => saved,
        None => {
            let functions = functions(app);
            #[cfg_attr(not(feature = "server"), expect(unused_mut))]
            let mut looked = look(app, &functions, None, false)?;
            #[cfg(feature = "server")]
            if app.service() {
                walk_too(app, &functions, &mut looked)?;
            }
            let judged = Judgment::new(&looked, app);
            if looked.good() {
                cache::write(&made, &serde_json::to_string(&judged).expect("a report of the judge"));
            }
            rendered = Some(looked);
            judged
        }
    };
    let measurement = if drawing.no_browser {
        None
    } else if drawing.browser || judged.styled > 0 {
        #[cfg(feature = "server")]
        { Some(compare::contrast(root, app, &made, &judged, &mut rendered, drawing.browser)?) }
        #[cfg(not(feature = "server"))]
        {
            if drawing.browser {
                return Err(crate::server_required());
            }
            Some((vec![shown!["Contrast not checked. Use the server Kit with Chromium."]], json!({"reason":"server Kit required"})))
        }
    } else if judged.walked.is_some() && app.statics.as_ref().is_some_and(|files| !files.read_from().1.is_empty()) {
        Some((vec![shown!["Contrast not checked. Pages from service requests are excluded."]],
            json!({"reason":"no styled sample page","walked_excluded":judged.walked})))
    } else {
        None
    };
    let mut answer = judged.report;
    let mut lines = if let Some(looked) = rendered.filter(|own| !own.good()) {
        let findings = report(root, app, &functions(app), &looked, &looked.unheld, json)?;
        let left = answer["not_judged"].as_array().expect("pages left").iter()
            .map(|group| group["pages"].as_array().expect("pages").len()).sum();
        let failed = looked.failed(findings.len(), left);
        answer["ok"] = json!(false);
        answer["findings"] = json!(findings);
        [vec![failed], partly(&answer).expect("a report of the judge")].concat()
    } else {
        told(&answer).expect("a report of the judge")
    };
    if let Some((measurements, details)) = measurement {
        lines.extend(measurements);
        answer["browser"] = details;
    }
    Ok(Verdict { good: answer["ok"] == true, lines, report: answer })
}

/// A case that does not hold, at the line that a person does not hear.
fn failed_case(functions: &Functions, name: &str, missing: &pages::Missing) -> Defect {
    struct Line<'a>(&'a str, Option<u32>);
    impl<'ast> Visit<'ast> for Line<'_> {
        fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
            if let TypedExpr::String {
                value, location, ..
            } = expr
                && tree::collapsed(value) == self.0
            {
                self.1.get_or_insert(location.start);
            }
            visit::visit_typed_expr(self, expr);
        }
    }
    let (module, own) = name.split_once('.').expect("a judged name");
    let case = functions
        .iter()
        .find(|(other, name, _)| *other == module && *name == own);
    let (.., fun) = case.expect("a judged case");
    let mut line = Line(&missing.line, None);
    line.visit_typed_function(fun);
    let pages::Missing {
        why, line: text, ..
    } = missing;
    let around: Vec<_> = missing.around.iter().map(|line| quoted(line)).collect();
    let around = match around.is_empty() {
        true => String::new(),
        false => format!(" inside {}", around.join(", ")),
    };
    let text = quoted(text.strip_prefix("no ").unwrap_or(text));
    let first = missing.heard.first().map_or("", String::as_str);
    let (says, heard) = match &**why {
        "absent" if missing.heard.is_empty() => (
            format!("Nobody hears {text}{around}, and nothing like it."),
            false,
        ),
        "absent" => (
            format!("Nobody hears {text}{around}. What a person hears there:"),
            true,
        ),
        "there" => (
            format!(
                "A person hears {text}{around}, and the case says that nobody does. It is there:"
            ),
            true,
        ),
        "several" => (
            format!(
                "{text}{around} means more than one part, so nobody knows which one the lines inside it are about. Give the case names that only one of them has. The parts are:"
            ),
            true,
        ),
        "order" => (
            format!(
                "A person hears {text}{around}, but not after {}. The lines of a case stand in the order in which they are heard. What has no order goes into a case of its own.",
                quoted(first)
            ),
            false,
        ),
        why => (html::unfit(why, &missing.line), false),
    };
    let lines = missing.heard.iter().filter(|_| heard);
    let message = lines.fold(Message::from(says), |all, line| all.and(line.clone()));
    Defect {
        code: "Y019",
        rule: "failed-case",
        message,
        place: Some((module.to_owned(), line.1.unwrap_or(fun.location.start))),
        pages: BTreeSet::from([name.to_owned()]),
    }
}

/// The functions that give a case and that nobody holds, because they take a value or have an
/// effect. An author would take each for a case that holds.
fn unheld(functions: &Functions, held: &[String]) -> Vec<(String, Message)> {
    let reached = reached(functions, held.to_vec());
    let left = functions
        .iter()
        .filter(|(.., fun)| gives_case(fun))
        .map(|(module, name, _)| format!("{module}.{name}"))
        .filter(|name| !reached.contains(name));
    left.map(|name| {
        let why = shown![Name(&name), " gives a case, and nobody holds it. A case is an equation without parameters and without effects."];
        let why = why.into();
        (name, why)
    })
    .collect()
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
