//! What the host of pages has to know about a checked program, as Erlang. Whether a page may
//! be kept and whether the script has something to do there follow from the program, so no
//! contract says it (packages/http/pages.hrl).
use super::{OWN, Page, Site, binary};
use crate::{Diagnostic, backend, project::Checked};
use aiv_core::strings::to_snake_case;
use std::{fs, path::Path};

/// The folder of the archive with the files, each under a number: a name in `static/` can
/// have any character.
const FOLDER: &str = "static";

impl Page {
    /// Whether its text depends on the program and its address alone. A panic comes each time.
    fn kept(&self) -> bool {
        self.effects.iter().all(|effect| effect == "Abort")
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

/// The functions of this program for the host. Its files go into `dir`, where the packager
/// takes them into the archive.
pub(crate) fn host(app: &Checked, dir: &Path) -> Result<String, Diagnostic> {
    let site = app.pages.as_ref().expect("a program with pages");
    let folder = dir.join(FOLDER);
    fs::create_dir(&folder)?;
    let files = app.statics.clone().unwrap_or_default();
    let mut rows = Vec::new();
    for name in &files.names {
        let entry = rows.len().to_string();
        files.copy(name, &folder.join(&entry))?;
        rows.push(row(&format!("/{name}"), &entry, media(name)));
    }
    let entry = rows.len().to_string();
    fs::write(folder.join(&entry), aiv_http::SCRIPT)?;
    rows.push(row(&format!("/{OWN}/page.mjs"), &entry, media("page.mjs")));
    Ok(format!(
        "{}own_files() -> [{}].\n",
        functions(site),
        rows.join(",\n    ")
    ))
}

fn row(path: &str, entry: &str, media: &str) -> String {
    format!(
        "{{{},\"{FOLDER}/{entry}\",<<\"{media}\">>}}",
        binary(path)
    )
}

fn functions(site: &Site) -> String {
    let called = |name: &str| {
        let (module, function) = name.split_once('.').expect("a judged name");
        format!("'{}':'{function}'", backend::beam_name(module))
    };
    let view = called(&site.view);
    let view = match site.tries {
        true => format!("own_view(Page) -> {view}(Page).\n"),
        false => format!("own_view(Page) -> {{ok, {view}(Page)}}.\n"),
    };
    let page = |page: &Page| {
        format!(
            "own_page('{}') -> {{<<\"{}\">>, {}, {}}}",
            to_snake_case(&page.name),
            page.name,
            if page.kept() { "kept" } else { "asked" },
            page.has_state()
        )
    };
    let pages: Vec<_> = site.pages.iter().map(page).collect();
    let value = |own: &str, name: &Option<String>| match name {
        Some(name) => format!("{own}() -> {{ok, {}()}}.\n", called(name)),
        None => format!("{own}() -> none.\n"),
    };
    format!(
        "{view}{}.\n{}{}",
        pages.join(";\n"),
        value("own_missing", &site.missing),
        value("own_failed", &site.failed)
    )
}
