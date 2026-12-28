//! What the host of pages has to know about a checked program, as Erlang. Whether a page may
//! be kept and whether the script has something to do there follow from the program, so no
//! contract says it (packages/http/pages.hrl).
use super::{OWN, Page, Part, Site, binary};
use crate::{Diagnostic, backend, project::Checked};
use aiv_core::strings::to_snake_case;
use std::{collections::BTreeSet, fs, path::Path};

/// The folder of the archive with the files, each under a number: a name in `static/` can
/// have any character.
const FOLDER: &str = "static";

impl Page {
    /// Whether it can differ for somebody who has signed in. A form has hidden values for the
    /// person who gets it, and the words about an act stand on the page after it.
    fn personal(&self, app: &Checked, goals: &BTreeSet<String>) -> bool {
        self.reads()
            || self.effects.contains("Person")
            || self.session
            || goals.contains(&self.name)
            || app.acts.iter().any(|acts| self.asks.iter().any(|act| acts.does(act)))
    }

    /// Whether its text depends on the program and its address alone, for everybody who has
    /// not signed in. A panic comes each time.
    fn kept(&self) -> bool {
        let same = |effect: &String| matches!(effect.as_str(), "Abort" | "Person");
        self.effects.iter().all(same)
    }
}

/// Whether a host without a database can serve this program.
pub(crate) fn sited(app: &Checked) -> bool {
    use crate::project::Entry;
    app.pages.is_some() && matches!(app.mode, Entry::Pages | Entry::Console)
}

fn media(name: &str) -> &'static str {
    let (_, end) = name.rsplit_once('.').unwrap_or_default();
    match end.to_ascii_lowercase().as_str() {
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "txt" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "pdf" => "application/pdf",
        // A browser offers to store it, and never guesses what it is.
        _ => "application/octet-stream",
    }
}

/// The pages that a browser may fetch before somebody opens them: those that are the same for
/// everybody each time. A page with a field leaves out the words that belong to another page.
fn ahead(app: &Checked) -> Option<String> {
    let pages = app.pages.iter().flat_map(|site| &site.pages);
    let goals = crate::acts::goals(app);
    let pages = pages.filter(|page| page.kept() && !page.personal(app, &goals));
    let clause = |page: &Page| {
        // The names of the fields say nothing here, and a word can have a character of the pattern.
        let part = |(at, part): (usize, &Part)| match part {
            Part::Word(word) => {
                let special = |c: char| if c.is_ascii_alphanumeric() { c.into() } else { format!("\\{c}") };
                word.chars().map(special).collect()
            }
            Part::Field(..) => format!(":p{at}"),
        };
        let parts: Vec<String> = page.path.iter().enumerate().map(part).collect();
        let link = |parts: &[String]| {
            let path: String = parts.iter().map(|part| format!("{part}/")).collect();
            serde_json::json!({"href_matches":format!("/{path}")})
        };
        let mut all = vec![link(&parts)];
        for (at, own) in page.path.iter().enumerate() {
            let Part::Field(_, words) = own else { continue };
            for word in words {
                let mut other = parts.clone();
                other[at] = part((at, &Part::Word(word.clone())));
                all.push(serde_json::json!({"not":link(&other)}));
            }
        }
        match all.len() {
            1 => all.remove(0),
            _ => serde_json::json!({"and":all}),
        }
    };
    let all: Vec<_> = pages.map(clause).collect();
    let rule = serde_json::json!({"prefetch":[{"where":{"or":all},"eagerness":"moderate"}]});
    (!all.is_empty()).then(|| rule.to_string())
}

/// Put the files of the program into `dir`, where the packager takes them into the archive.
pub(crate) fn stage(app: &Checked, dir: &Path) -> Result<(), Diagnostic> {
    let folder = dir.join(FOLDER);
    fs::create_dir(&folder)?;
    let files = app.statics.clone().unwrap_or_default();
    for (at, name) in files.names.iter().enumerate() {
        files.copy(name, &folder.join(at.to_string()))?;
    }
    let own = files.names.len();
    fs::write(folder.join(own.to_string()), aiv_http::SCRIPT)?;
    if let Some(rules) = ahead(app) {
        fs::write(folder.join((own + 1).to_string()), rules)?;
    }
    Ok(())
}

/// The functions of this program for the host.
pub(crate) fn host(app: &Checked) -> String {
    let site = app.pages.as_ref().expect("a program with pages");
    let files = app.statics.clone().unwrap_or_default();
    let script = format!("{OWN}/page.mjs");
    let rules = ahead(app).map(|_| format!("{OWN}/ahead.json"));
    let row = |(at, name): (usize, &String)| {
        let path = binary(&format!("/{name}"));
        let media = match Some(name) == rules.as_ref() {
            true => "application/speculationrules+json",
            false => media(name),
        };
        format!("{{{path},\"{FOLDER}/{at}\",<<\"{media}\">>}}")
    };
    let all = files.names.iter().chain([&script]).chain(&rules);
    let rows: Vec<_> = all.enumerate().map(row).collect();
    let mut kinds = String::new();
    for kind in &app.kinds {
        let shown = kind.shown.iter().map(|(field, plain)| format!("<<\"{field}\">> => {plain}"));
        let shown: Vec<_> = shown.collect();
        for (own, value) in [
            ("own_shape", kind.shape().to_owned()),
            ("own_open", kind.open().to_string()),
            ("own_shown", format!("#{{{}}}", shown.join(","))),
        ] {
            kinds += &format!("{own}(<<\"{}\">>) -> {value};\n", kind.name);
        }
    }
    // The clauses of one function stand together.
    let mut kinds: Vec<_> = kinds.lines().map(str::to_owned).collect();
    kinds.sort();
    let kinds: String = ["own_open", "own_shape", "own_shown"]
        .iter()
        .map(|own| {
            let all = kinds.iter().filter(|line| line.starts_with(own));
            all.map(|line| format!("{line}\n")).collect::<String>() + &format!("{own}(_) -> error(no_kind).\n")
        })
        .collect();
    format!(
        "{}{}own_files() -> [{}].\n{kinds}",
        functions(app, site),
        crate::acts::host(app),
        rows.join(",\n    "),
    )
}

fn functions(app: &Checked, site: &Site) -> String {
    let called = |name: &str| {
        let (module, function) = name.split_once('.').expect("a judged name");
        format!("'{}':'{function}'", backend::beam_name(module))
    };
    let view = called(&site.view);
    let view = match site.tries {
        true => format!("own_view(Page) -> {view}(Page).\n"),
        false => format!("own_view(Page) -> {{ok, {view}(Page)}}.\n"),
    };
    let goals = crate::acts::goals(app);
    let page = |page: &Page| {
        format!(
            "own_page('{}') -> {{<<\"{}\">>, {}, {}, {}, {}}}",
            to_snake_case(&page.name),
            page.name,
            match (page.closed, page.kept()) {
                (true, _) => "closed",
                (_, true) => "kept",
                _ => "asked",
            },
            page.personal(app, &goals),
            page.has_state(),
            !page.asks.is_empty()
        )
    };
    let mut pages: Vec<_> = site.pages.iter().map(page).collect();
    if pages.is_empty() {
        pages.push("own_page(_) -> error(no_page)".into());
    }
    let value = |own: &str, name: &Option<String>| match name {
        Some(name) => format!("{own}() -> {{ok, {}()}}.\n", called(name)),
        None => format!("{own}() -> none.\n"),
    };
    let img: String = site.img.iter().map(|origin| format!(" {origin}")).collect();
    format!(
        "{view}{}.\nown_img() -> {}.\n{}{}{}own_session_minutes() -> {}.\n",
        pages.join(";\n"),
        binary(&img),
        value("own_missing", &site.missing),
        value("own_failed", &site.failed),
        match &site.sign_in {
            Some(name) => format!("own_sign_in(Page) -> {{ok, {}(Page)}}.\n", called(name)),
            None => "own_sign_in(_) -> none.\n".into(),
        },
        site.session_minutes
    )
}
