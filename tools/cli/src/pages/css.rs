//! The files of a project that a page can name: everything in `static/`, and what its
//! stylesheets say.
mod local;

use super::drawing::{self, Drawing};
use crate::Diagnostic;
use aiv_transition::{
    form::quote,
    show::{Name, Shown},
    shown,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    ops::Range,
    path::{Path, PathBuf},
};

pub(crate) const DIR: &str = "static";

/// The names of the files as an address has them after its first slash, and the classes of
/// each stylesheet.
#[derive(Clone, Default, PartialEq)]
pub struct Files {
    dir: PathBuf,
    pub(crate) names: BTreeSet<String>,
    styles: BTreeMap<String, String>,
    /// The original size where reading CRLF as a single line break shortened a sheet.
    original_bytes: BTreeMap<String, usize>,
    /// The stylesheet for the looks of a site.
    generated: Option<&'static str>,
    /// Only pages with a local form use these copies.
    local: local::Sheets,
    /// The files that stand in a page itself, as the Kit writes them. What no attribute of them
    /// can say is in a stylesheet of the Kit too.
    drawings: BTreeMap<String, Drawing>,
}

/// The stylesheet for the drawings of the site.
const DRAWN: &str = "drawing.css";

/// The classes and the values that a stylesheet has a rule for.
#[derive(Clone, Default)]
pub(crate) struct Look {
    pub(crate) classes: BTreeSet<String>,
    /// One file with an empty rule for the class, possibly an import.
    empty: BTreeMap<String, String>,
    pub(crate) data: BTreeSet<String>,
    /// Whether this sheet is the generated one or imports it, even indirectly.
    generated: bool,
}

/// That of each stylesheet, by the name of its file, with the one of the dress and the one of the
/// drawings, if the Kit writes them.
#[derive(Clone, Default)]
pub(crate) struct Looks(
    pub(crate) BTreeMap<String, Look>,
    [Option<&'static str>; 2],
    /// Each copy has the classes and imports of its original.
    BTreeMap<String, String>,
);

impl Looks {
    /// Only the generated sheet says whether a look has a nonempty row.
    pub(crate) fn dresses(&self, name: &str) -> bool {
        self.1[0].and_then(|file| self.0.get(file))
            .is_some_and(|sheet| sheet.classes.contains(&format!("aiv-look-{name}")))
    }

    pub(crate) fn loads_dress(&self, loaded: &BTreeSet<&str>) -> bool {
        loaded.iter().any(|name| self.0.get(*name).is_some_and(|sheet| sheet.generated))
    }

    /// The same set of sheets for the static writer, including indirect imports.
    pub(super) fn dress_files(&self) -> impl Iterator<Item = &str> {
        let originals = self
            .0
            .iter()
            .filter(|(_, sheet)| sheet.generated)
            .map(|(name, _)| name.as_str());
        let copies = self.2.iter().filter(|(_, name)| self.0[*name].generated);
        originals.chain(copies.map(|(copy, _)| copy.as_str()))
    }

    /// The stylesheet that this address of a page names.
    pub(crate) fn named(&self, address: &str) -> Option<&str> {
        let name = decoded(plain(address).strip_prefix('/')?)?;
        if let Some(original) = self.2.get(&name) {
            return Some(original);
        }
        self.0.get_key_value(&name).map(|(name, _)| name.as_str())
    }

    /// Why a class or a value does nothing with only these stylesheets, if that is so.
    /// `page` says whether they are those of one page, or all that the program names.
    pub(crate) fn missing(
        &self,
        word: &Word,
        loaded: &BTreeSet<&str>,
        page: bool,
    ) -> Option<String> {
        let has = |look: &Look| match word {
            Word::Class(name) => look.classes.contains(*name),
            Word::Data(name) => look.data.contains(*name),
        };
        if loaded.iter().any(|name| self.0.get(*name).is_some_and(has)) {
            return None;
        }
        let (what, no, write, out) = match word {
            Word::Class(name) => (
                format!("The class {}", quote(name)),
                "a rule for it",
                "with a rule for the class".to_owned(),
                "class",
            ),
            Word::Data(name) => (
                format!("The value {}", quote(name)),
                "a rule that reads it",
                format!("with attr(data-{name}) or [data-{name}] in a rule"),
                "value",
            ),
        };
        let file = |name: &str| match self.1.contains(&Some(name)) {
            true => format!("the generated stylesheet /{name}"),
            false => format!("{DIR}/{name}"),
        };
        let other = self
            .0
            .iter()
            .find(|(_, look)| has(look))
            .map(|(name, _)| name.as_str());
        if other.is_none()
            && let Word::Class(class) = word
            && let Some(sheet) = loaded
                .iter()
                .find_map(|name| self.0.get(*name)?.empty.get(*class))
        {
            return Some(format!(
                "{what} does nothing, because its rules in {} are empty. Add a declaration, or take the class out.",
                file(sheet)
            ));
        }
        // A repair can add a rule only to a stylesheet of the author.
        let own = |name: &&str| !self.1.contains(&Some(*name));
        let mut sheets: Vec<_> = loaded.iter().copied().filter(own).collect();
        if sheets.is_empty() {
            sheets.extend(self.0.keys().map(String::as_str).filter(own));
        }
        let more = match word {
            Word::Class(_) => String::new(),
            Word::Data(_) => format!(" {write}"),
        };
        let why = match (other, &sheets[..]) {
            (Some(other), _) => {
                let who = if page {
                    "this page does not load"
                } else {
                    "no page loads"
                };
                format!(
                    "{who} {}, which has {no}. Put html.stylesheet(\"/{other}\") into head of Html",
                    file(other)
                )
            }
            (None, []) => {
                format!("there is no stylesheet in {DIR}/. Write one, as {DIR}/site.css {write}")
            }
            (None, [only]) => {
                format!(
                    "{} has no {}. Write one{more}",
                    file(only),
                    &no["a ".len()..]
                )
            }
            (None, [first, ..]) => format!(
                "no stylesheet in {DIR}/ has {no}. Write one{more}, as in {}",
                file(first)
            ),
        };
        Some(format!(
            "{what} does nothing, because {why}, or take the {out} out."
        ))
    }
}

/// What a page writes for its stylesheets.
pub(crate) enum Word<'a> {
    Class(&'a str),
    Data(&'a str),
}

/// An address without its version and without a place in the file.
fn plain(address: &str) -> &str {
    address.split(['?', '#']).next().unwrap_or_default()
}

fn digest(sum: &[u8]) -> String {
    sum.iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl Files {
    pub fn read(root: &Path) -> Result<Self, Diagnostic> {
        let dir = root.join(DIR);
        let mut files = Files::default();
        if dir.symlink_metadata().is_ok() {
            files.walk(&dir, "")?;
            files.dir = dir;
        }
        Ok(files)
    }

    /// The names of all files and the text of each stylesheet. Nothing else of them decides what
    /// the Kit says about a page.
    pub(crate) fn read_from(&self) -> (&BTreeSet<String>, &BTreeMap<String, String>) {
        (&self.names, &self.styles)
    }

    fn walk(&mut self, dir: &Path, start: &str) -> Result<(), Diagnostic> {
        for item in fs::read_dir(dir)? {
            let item = item?;
            let refuse = |why: &'static str| {
                let name = format!("{DIR}/{start}{}", item.file_name().to_string_lossy());
                Err(Diagnostic::project(
                    "H008",
                    shown![quote(&name), " · ", why],
                ))
            };
            let Ok(name) = item.file_name().into_string() else {
                return refuse("The name of this file is no UTF-8 text, so no address can say it.");
            };
            let (kind, name) = (item.file_type()?, format!("{start}{name}"));
            if name.ends_with(".DS_Store") {
                continue;
            }
            if kind.is_dir() {
                self.walk(&item.path(), &format!("{name}/"))?;
            } else if kind.is_file() {
                // The host serves each of them as a stylesheet, however its end is written.
                if name.to_ascii_lowercase().ends_with(".css") {
                    let Ok(text) = fs::read_to_string(item.path()) else {
                        return refuse("The Kit cannot read this stylesheet as UTF-8 text.");
                    };
                    // CSS knows one line break.
                    let size = text.len();
                    let text = text.replace("\r\n", "\n").replace(['\r', '\x0c'], "\n");
                    if text.len() != size {
                        self.original_bytes.insert(name.clone(), size);
                    }
                    self.styles.insert(name.clone(), text);
                }
                self.names.insert(name);
            } else {
                return refuse("Only files and folders belong here. A symbolic link does not.");
            }
        }
        Ok(())
    }

    /// The file that the Kit writes for a dress.
    pub(super) fn stylesheet(&mut self, text: String) -> Result<(), Diagnostic> {
        const NAME: &str = "look.css";
        self.written(NAME, "the looks", text)?;
        self.generated = Some(NAME);
        Ok(())
    }

    /// A file that the Kit writes shares the names of the files in static/.
    fn written(&mut self, own: &str, what: &str, text: String) -> Result<(), Diagnostic> {
        let taken = |name: &&String| name.split('/').next().is_some_and(|first| first.eq_ignore_ascii_case(own));
        if let Some(name) = self.names.iter().find(taken) {
            let why = shown![quote(&format!("{DIR}/{name}")), " · The Kit writes /", Name(own), " for ", Name(what), " of this site. Give the file or folder in static/ another name."];
            return Err(Diagnostic::project("H008", why));
        }
        self.names.insert(own.into());
        self.styles.insert(own.into(), text);
        Ok(())
    }

    /// Read the files that stand in a page itself. The answer to one that cannot is why.
    pub(super) fn draw(&mut self, name: &str) -> Result<(), String> {
        if self.drawings.contains_key(name) {
            return Ok(());
        }
        let shown = quote(&format!("{DIR}/{name}")).to_string();
        let text = fs::read_to_string(self.dir.join(name)).map_err(|_| format!("{shown} · The Kit cannot read this file as UTF-8 text."))?;
        let drawing = drawing::read(&text).map_err(|(at, why)| {
            let line = text[..at].matches('\n').count() + 1;
            format!("{shown} · line {line} · {why}")
        })?;
        self.drawings.insert(name.to_owned(), drawing);
        Ok(())
    }

    /// Write the rules of all drawings once they are read.
    pub(super) fn drawn(&mut self) -> Result<(), Diagnostic> {
        match self.has_rules() {
            true => self.written(DRAWN, "the drawings", drawing::stylesheet(self.drawings.values())),
            false => Ok(()),
        }
    }

    fn has_rules(&self) -> bool {
        self.drawings.values().any(|one| !one.rules.is_empty())
    }

    /// The files that stand in a page itself. A change of one changes the page.
    pub(crate) fn drawings(&self) -> &BTreeMap<String, Drawing> {
        &self.drawings
    }

    /// The address of the stylesheet for the drawings, if there is one.
    pub(super) fn drawn_sheet(&self) -> Result<String, Diagnostic> {
        match self.has_rules() {
            true => self.address(DRAWN, ""),
            false => Ok(String::new()),
        }
    }

    fn generated(&self, name: &str) -> Option<&[u8]> {
        let own = self.generated == Some(name)
            || name == DRAWN && self.has_rules()
            || self.local.is_copy(name);
        own.then(|| self.styles[name].as_bytes())
    }

    /// Give Chromium the exact stylesheets the Kit checked, including the generated sheet.
    #[cfg(feature = "server")]
    pub(crate) fn checked_styles(&self) -> BTreeMap<String, String> {
        self.styles.clone()
    }

    pub(crate) fn copy(&self, name: &str, to: &Path) -> Result<(), Diagnostic> {
        if let Some(bytes) = self.generated(name) {
            fs::write(to, bytes)?;
        } else {
            fs::copy(self.dir.join(name), to)?;
        }
        Ok(())
    }

    /// The address of a file as a page has it. It holds a digest of the content, so a browser
    /// can keep the file for ever and still gets a new version at once.
    pub(crate) fn address(&self, name: &str, id: &str) -> Result<String, Diagnostic> {
        let sum = match self.generated(name) {
            Some(bytes) => Sha256::digest(bytes),
            None => Sha256::digest(fs::read(self.dir.join(name))?),
        };
        let digest = digest(&sum);
        let id = if id.is_empty() {
            String::new()
        } else {
            format!("#{id}")
        };
        Ok(format!("/{}?v={digest}{id}", encoded(name)))
    }

    /// What each stylesheet has a rule for, with those that it imports.
    pub(crate) fn looks(&self) -> Looks {
        let read = |(name, text): (&String, &String)| (name.clone(), Sheet::read(text));
        let sheets: BTreeMap<_, _> = self
            .styles
            .iter()
            .filter(|(name, _)| !self.local.is_copy(name))
            .map(read)
            .collect();
        let whole = |name: &String| {
            let (mut look, mut open) = (Look::default(), vec![name.clone()]);
            let mut seen = BTreeSet::new();
            while let Some(name) = open.pop() {
                let Some(sheet) = sheets.get(&name).filter(|_| seen.insert(name.clone())) else {
                    continue;
                };
                look.classes.extend(sheet.classes.iter().cloned());
                look.empty.extend(
                    sheet
                        .empty
                        .iter()
                        .map(|class| (class.clone(), name.clone())),
                );
                look.data.extend(sheet.data.iter().cloned());
                look.generated |= self.generated == Some(name.as_str());
                let imports = sheet.addresses.iter().filter(|a| a.kind == Kind::Import);
                open.extend(
                    imports.filter_map(|a| self.find(&name, plain(a.found.as_ref().ok()?))),
                );
            }
            (name.clone(), look)
        };
        let drawn = self.has_rules().then_some(DRAWN);
        Looks(
            sheets.keys().map(whole).collect(),
            [self.generated, drawn],
            self.local.originals.clone(),
        )
    }

    /// The first address of a stylesheet that is no file of this folder. A rule can ask for
    /// another image for each text that a field holds, so another site would learn the text, and
    /// where the contract lists that site for images nothing else stops it.
    /// `base` is the first word of the addresses of the service.
    pub(crate) fn check(&self, bases: &[&str]) -> Result<(), Diagnostic> {
        let service = bases.iter().map(|base| (*base, "the service"));
        for (own, who) in [(super::OWN, "the host")].into_iter().chain(service) {
            let taken = |name: &&String| name.split('/').next() == Some(own);
            if let Some(name) = self.names.iter().find(taken) {
                let why = shown![
                    quote(&format!("{DIR}/{name}")),
                    " · The addresses that begin with /",
                    Name(own),
                    "/ are for ",
                    who,
                    ". Put the file in another folder."
                ];
                return Err(Diagnostic::project("H008", why));
            }
        }
        for (name, text) in &self.styles {
            // Only the Kit writes data: into a copy. Check every original, even one
            // that a page with a local form never loads.
            if !self.local.is_copy(name) {
                for address in Sheet::read(text).addresses {
                    address.target(self, name, false)?;
                }
            }
        }
        Ok(())
    }

    /// The file that this address names, if it is one of the project.
    fn own(&self, sheet: &str, address: &str) -> Option<String> {
        if outside(address) {
            return None;
        }
        self.find(sheet, plain(address))
            .filter(|own| self.names.contains(own) && !self.local.is_copy(own))
    }

    /// The file that an address of a stylesheet names. Without a slash in front it starts at
    /// the folder of the stylesheet.
    fn find(&self, sheet: &str, address: &str) -> Option<String> {
        let decoded = decoded(address)?;
        let mut parts: Vec<&str> = match decoded.starts_with('/') {
            true => Vec::new(),
            false => sheet.split('/').collect(),
        };
        parts.pop();
        for part in decoded.split('/') {
            match part {
                "" | "." => {}
                ".." => drop(parts.pop()?),
                part => parts.push(part),
            }
        }
        Some(parts.join("/"))
    }
}

/// Whether an address can lead away from this site: it has a scheme or a host. A browser drops
/// a line break or a tab, also between two slashes, and reads \ as one.
fn outside(address: &str) -> bool {
    let plain = address.split(['?', '#']).next().unwrap_or_default();
    let first = plain.split('/').next().unwrap_or_default();
    plain.starts_with("//")
        || first.contains(':')
        || plain.contains(|c: char| c.is_ascii_control() || c == '\\')
        || plain.trim() != plain
}

fn decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'%' => {
                let digits = [rest.next()?, rest.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
            }
            byte => byte,
        });
    }
    String::from_utf8(bytes).ok()
}

/// What a stylesheet names. It splits the text into tokens as a browser does, because nobody sees
/// an address in what this takes for a comment or for another text. A name stands before `{` in a
/// selector and nowhere else, so a value such as `.5s` or `url(a.png)` is no class.
#[derive(Default)]
struct Sheet {
    classes: BTreeSet<String>,
    empty: BTreeSet<String>,
    /// The names of the values that it reads or looks for, without `data-`.
    data: BTreeSet<String>,
    /// Each address that a browser can load, or why nobody can tell what it is, with its place.
    addresses: Vec<Address>,
}

/// Only the address changes in a copy. Its quotes, the function around it and any conditions
/// of the import stay where they were.
struct Address {
    range: Range<usize>,
    found: Result<String, Shown>,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Import,
    /// An import after a block or another statement. Check it, as for any other page.
    Late,
    Shape,
    File,
}

impl Address {
    fn refuse(&self, files: &Files, name: &str, why: Shown) -> Diagnostic {
        let line = files.styles[name][..self.range.start].matches('\n').count() + 1;
        let place = quote(&format!("{DIR}/{name}"));
        Diagnostic::project("H008", shown![place, " · line ", line, " · ", why])
    }

    fn target<'a>(
        &'a self,
        files: &Files,
        name: &str,
        local: bool,
    ) -> Result<(&'a str, String), Diagnostic> {
        let why = match &self.found {
            Ok(address)
                if self.kind == Kind::Shape
                    && address.contains('#')
                    && (local || plain(address).is_empty()) =>
            {
                shown![
                    quote(address),
                    " names part of a drawing in filter, mask or clip-path. A browser may lose that part when the file is in the stylesheet. Put the shape into an inline drawing, or take the rule out."
                ]
            }
            Ok(address) if outside(address) => shown![
                quote(address),
                " is no file of static/. A stylesheet can name nothing else: a page loads no data:, and a rule could tell another site what a field holds. Put the file in static/ and write its address, as \"/image.svg\"."
            ],
            Ok(address) => {
                if let Some(file) = files.own(name, address) {
                    return Ok((address, file));
                }
                shown![
                    "No file is at ",
                    quote(address),
                    ". Put one in static/, or correct the address."
                ]
            }
            Err(why) => why.clone(),
        };
        Err(self.refuse(files, name, why))
    }
}

/// The functions in which a string is an address.
const LOAD: [&str; 5] = ["url", "src", "image-set", "-webkit-image-set", "image"];
/// Those in which it is a text. A browser can learn others, so any other is refused.
const TEXT: &str = "attr counter counters env format if lang local path style symbols type var";

impl Sheet {
    fn read(text: &str) -> Sheet {
        let mut sheet = Sheet::default();
        let mut open: Vec<String> = Vec::new();
        // A statement inside a nested rule also counts for every enclosing selector.
        // Count statements, without trying to validate their properties or values.
        let mut blocks = Vec::new();
        let (mut statements, mut started) = (0usize, false);
        // The word after @ in this statement, and for each open ( or [ the function that it
        // belongs to, if there is one.
        let (mut rule, mut inside) = (String::new(), Vec::<String>::new());
        let mut kind = Kind::File;
        // A block ends the imports of this sheet, even inside that block. Keep checking
        // every address, including those in imports that the browser ignores.
        let mut imports_open = true;
        let mut at = 0;
        let bytes = text.as_bytes();
        let unknown = |name: &str| {
            Err(shown![
                "The Kit cannot tell whether ",
                quote(name),
                " gives an address here. Write each address itself, as url(\"/image.svg\") or image-set(\"/image.avif\" 1x)."
            ])
        };
        while at < bytes.len() || !blocks.is_empty() {
            // End of input closes any remaining blocks.
            let byte = bytes.get(at).copied().unwrap_or(b'}');
            if byte == b'/' && text[at..].starts_with("/*") {
                let end = text[at + 2..].find("*/");
                at = end.map_or(text.len(), |end| at + 2 + end + 2);
                continue;
            }
            let first_word = !started && !blocks.is_empty();
            if !byte.is_ascii_whitespace() && !matches!(byte, b'}' | b';') {
                started = true;
            }
            let around = inside.last().map_or("", String::as_str);
            match byte {
                b'"' | b'\'' => {
                    let (own, end) = string(text, at);
                    let found = match &*rule {
                        // It gives a language its name, and nothing loads that.
                        "namespace" => None,
                        "import" if matches!(kind, Kind::Import | Kind::Late) => Some(Ok(own)),
                        "import" if matches!(around, "supports" | "selector") => None,
                        "charset" if !own.eq_ignore_ascii_case("utf-8") => Some(Err("The Kit reads a stylesheet as UTF-8, and a browser would read this one in another way. Write @charset \"utf-8\"; or take the line out.".into())),
                        _ if LOAD.contains(&around) => Some(Ok(own)),
                        _ if around.is_empty() || TEXT.split(' ').any(|own| own == around) => None,
                        _ => Some(unknown(around)),
                    };
                    if let Some(found) = found {
                        sheet.addresses.push(Address {
                            range: at + 1..end,
                            found,
                            kind,
                        });
                        // Only the first address of @import names a stylesheet. A condition
                        // such as supports(content: "wide") can have strings of its own.
                        if matches!(kind, Kind::Import | Kind::Late) {
                            kind = Kind::File;
                        }
                    }
                    at = end + usize::from(bytes.get(end) == Some(&byte));
                }
                b'{' => {
                    imports_open = false;
                    kind = Kind::File;
                    // @media and @layer name no element. @scope does.
                    if !rule.is_empty() && rule != "scope" {
                        open.clear();
                    }
                    blocks.push((statements, std::mem::take(&mut open)));
                    started = false;
                    rule.clear();
                    at += 1;
                }
                b'}' | b';' => {
                    kind = Kind::File;
                    if started && !matches!(&*rule, "charset" | "layer" | "import") {
                        imports_open = false;
                    }
                    statements += usize::from(started);
                    started = false;
                    if byte == b'}'
                        && let Some((before, classes)) = blocks.pop()
                    {
                        if statements == before {
                            sheet.empty.extend(classes);
                        } else {
                            sheet.classes.extend(classes);
                        }
                    }
                    open.clear();
                    rule.clear();
                    at += 1;
                }
                b'(' | b'[' => {
                    inside.push(String::new());
                    at += 1;
                }
                b')' | b']' => {
                    inside.pop();
                    at += 1;
                }
                // A number has its unit with it, and a hash its name, so no function starts there.
                b'0'..=b'9' | b'#' => at = name(text, at + 1).1,
                b'@' => {
                    let (word, end) = name(text, at + 1);
                    rule = word.unwrap_or_default().to_ascii_lowercase();
                    if rule == "import" {
                        kind = if imports_open {
                            Kind::Import
                        } else {
                            Kind::Late
                        };
                    }
                    at = end;
                }
                b'.' => match name(text, at + 1) {
                    (Some(class), end) if !text[end..].starts_with('(') => {
                        open.push(class);
                        at = end;
                    }
                    _ => at += 1,
                },
                _ => {
                    let (Some(word), end) = name(text, at) else {
                        at += 1;
                        continue;
                    };
                    if !text[end..].starts_with('(') {
                        if first_word {
                            let property = word.to_ascii_lowercase();
                            let property = property.strip_prefix("-webkit-").unwrap_or(&property);
                            if matches!(
                                property,
                                "filter"
                                    | "backdrop-filter"
                                    | "clip-path"
                                    | "mask"
                                    | "mask-image"
                                    | "mask-border"
                                    | "mask-border-source"
                            ) {
                                kind = Kind::Shape;
                            }
                        }
                        // In brackets it is an attribute, for attr() or for a selector.
                        let value = word.strip_prefix("data-").filter(|_| !inside.is_empty());
                        sheet.data.extend(value.map(str::to_owned));
                        at = end;
                        continue;
                    }
                    let (word, within) = (word.to_ascii_lowercase(), &text[end + 1..]);
                    let first = text.len() - within.trim_ascii_start().len();
                    if word == "url" && !text[first..].starts_with(['"', '\'']) {
                        // Up to its ) this is one token, whatever stands in it.
                        let (own, end) = run(text, first, |c| c == ')');
                        if rule != "namespace" {
                            let own = own.trim_ascii_end().to_owned();
                            let stop = first + text[first..end].trim_ascii_end().len();
                            sheet.addresses.push(Address {
                                range: first..stop,
                                found: Ok(own),
                                kind,
                            });
                            if matches!(kind, Kind::Import | Kind::Late) {
                                kind = Kind::File;
                            }
                        }
                        at = (end + 1).min(text.len());
                        continue;
                    }
                    // What another function gives there can be an address too. And not every
                    // browser takes every letter for a part of a name.
                    let known = LOAD.contains(&&*word)
                        || matches!(&*word, "type" | "calc")
                        || word.ends_with("gradient");
                    if !word.is_ascii() || (LOAD.contains(&around) && !known) {
                        sheet.addresses.push(Address {
                            range: at..end,
                            found: unknown(&word),
                            kind,
                        });
                    }
                    inside.push(word);
                    at = end + 1;
                }
            }
        }
        sheet
    }
}

/// The text of a string and the position of its closing quote. A line break ends it too.
fn string(text: &str, start: usize) -> (String, usize) {
    let quote = char::from(text.as_bytes()[start]);
    run(text, start + 1, |c| c == quote || c == '\n')
}

/// The name that starts here, without its escapes, and its end.
fn name(text: &str, start: usize) -> (Option<String>, usize) {
    if text[start..].starts_with(|c: char| c.is_ascii_digit()) {
        return (None, start);
    }
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii();
    let (own, end) = run(text, start, |c| !part(c));
    ((!own.is_empty()).then_some(own), end)
}

/// The text up to the first character that ends it, without its escapes, and the place of that
/// character. One behind \ ends nothing.
fn run(text: &str, start: usize, ends: impl Fn(char) -> bool) -> (String, usize) {
    let (mut own, mut at) = (String::new(), start);
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at + c.len_utf8()..];
        if c != '\\' || rest.starts_with('\n') {
            if ends(c) {
                break;
            }
            // A string goes on in the next line after \, and has neither of the two.
            if c == '\\' {
                at += 2;
            } else {
                own.push(c);
                at += c.len_utf8();
            }
            continue;
        }
        let digits = rest.bytes().take(6).take_while(u8::is_ascii_hexdigit);
        let digits = digits.count();
        if digits == 0 {
            let next = rest.chars().next();
            own.extend(next);
            at += 1 + next.map_or(0, char::len_utf8);
            continue;
        }
        let code = u32::from_str_radix(&rest[..digits], 16).ok();
        let code = code.and_then(char::from_u32);
        own.push(code.unwrap_or(char::REPLACEMENT_CHARACTER));
        // One blank after the digits belongs to the escape.
        at += 1 + digits + usize::from(rest[digits..].starts_with([' ', '\t', '\n']));
    }
    (own, at)
}

/// The host and the local stylesheet give a file the same media type.
pub(super) fn media(name: &str) -> &'static str {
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

/// The same encoding for files in a stylesheet and pictures in a comparison.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for group in bytes.chunks(3) {
        let all = group
            .iter()
            .fold(0, |all, byte| all << 8 | u32::from(*byte))
            << (8 * (3 - group.len()));
        for at in 0..4 {
            text.push(match at <= group.len() {
                true => SIGNS[(all >> (18 - 6 * at) & 63) as usize] as char,
                false => '=',
            });
        }
    }
    text
}

/// The path of a file as an address says it.
pub(crate) fn encoded(path: &str) -> String {
    let one = |byte: u8| match byte {
        b'/' | b'-' | b'.' | b'_' | b'~' => (byte as char).to_string(),
        byte if byte.is_ascii_alphanumeric() => (byte as char).to_string(),
        byte => format!("%{byte:02X}"),
    };
    path.bytes().map(one).collect()
}

/// Where the Kit puts the pages and the files of a program.
pub(crate) fn output(entry: &str) -> String {
    let file = crate::runtime::worker_file(entry);
    format!("build/{}", file.trim_end_matches(".escript"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stylesheet_names_its_classes_and_nothing_else() {
        let text = r#"
@import "base.css"; @charset "utf-8";
/* .no { } */
.lead, p.wide > .plan:hover::before { animation: x .5s; content: ".no"; background: url(img/a.no.png) }
@media (min-width: 40.5em) { .sm\:flex { margin: .no; .nested & { display: flex } } }
@layer base.no { .deep { color: red } }
.\32 xl { margin: 0 } .é-ü { src: url( "b c.woff2" ) } @scope (.card) { a { color: blue } } a[href$=".no"] { }
.last{color:red}
"#;
        let sheet = Sheet::read(text);
        let classes: Vec<_> = sheet.classes.iter().map(String::as_str).collect();
        assert_eq!(
            classes,
            [
                "2xl", "card", "deep", "last", "lead", "nested", "plan", "sm:flex", "wide", "é-ü"
            ]
        );
        assert_eq!(addresses(text), ["base.css", "img/a.no.png", "b c.woff2"]);
    }

    #[test]
    fn a_nested_rule_counts_only_when_it_has_content() {
        let text = r#"
.empty { &.child:hover { /* color: red; } */ } @media print { .blank { ; } } }
.panel { .title {} @media print { .link[href]:focus { color: blue } } .footer {} }
.card.wide, :is(.action, .button) a { content: "}" }
.other { color: green; .last {} }
"#;
        let sheet = Sheet::read(text);
        assert_eq!(
            sheet.classes,
            ["action", "button", "card", "link", "other", "panel", "wide"]
                .map(str::to_owned)
                .into()
        );
        assert_eq!(
            sheet.empty,
            ["blank", "child", "empty", "footer", "last", "title"]
                .map(str::to_owned)
                .into()
        );
    }

    /// The addresses of a stylesheet, with a ? for one that the Kit cannot tell.
    fn addresses(text: &str) -> Vec<String> {
        let all = Sheet::read(text).addresses.into_iter();
        all.map(|address| address.found.unwrap_or("?".into())).collect()
    }

    /// A browser loads X in each of these, or could.
    #[test]
    fn no_spelling_hides_an_address() {
        for text in [
            "a { b: URL( X ) }",
            r"a { b: \75 rl(X) }",
            r#"a { b: u\00072\l("X") }"#,
            r"a { b: url(\58 ) }",
            "a { b: url('\\\nX') }",
            "@IMPORT/**/'X';",
            r#"/* a */ @\69mport "X" print;"#,
            "@font-face { src: local('a'), url(X) format('woff2') }",
            "a { b: image-set('a' type('image/avif') 1x, \"X\" 2x) }",
            r"a { b: -webkit-image\2dset('X' 1x) }",
            "a { b: src('X') }",
            "a { --b: image-set(linear-gradient(red, blue) 1x, 'X' 2x) }",
            // What ends a comment, a string, a number and a name decides what comes after it.
            "/*/ ' */ a { b: url(X) } /* ' */",
            "a { b: '\n; c: url(X); d: ' }",
            "a { b: 1url(c'd) e') } a { b: url(X) } a { b: '' }",
            "a { b: #url(c'd) e') } a { b: url(X) } a { b: '' }",
            "a { b: .url(c'd) } a { b: url(X) } a { b: '' }",
            "a { b: c\\\nurl(X) }",
            "@namespace url(a); a { b: url(X) }",
        ] {
            assert!(addresses(text).contains(&"X".into()), "{text}");
        }
        for text in [
            "a { b: image-set(var(--c) 1x) }",
            "a { b: src(var(--c)) }",
            "a { b: ×url(c) }",
            "a { b: later('c') }",
            "@charset 'shift_jis';",
        ] {
            assert!(addresses(text).contains(&"?".into()), "{text}");
        }
        for text in [
            "@namespace url(http://www.w3.org/1999/xhtml); @namespace a \"http://b.example\"; @namespace url('c');",
            "a { content: \"url(X)\" 'X' attr(b, 'X') } /* url(X) */ a:not([b='X']) { c: var(--d) curl(X) }",
            "@supports (content: 'X') { :lang('X') { content: counters(a, 'X'); offset-path: path('X') } }",
            "@charset \"UTF-8\"; @font-face { src: local(\"X\") }",
        ] {
            assert_eq!(addresses(text), [""; 0], "{text}");
        }
    }

    /// A browser reads each of these as an address on another site, or as none that it loads,
    /// although a file here can have such a name.
    #[test]
    fn an_address_of_another_site_is_no_file() {
        let names = [
            "x",
            "a/x",
            " /a/x",
            "\\\\a/x",
            "\\a/x",
            "\t/a/x",
            "https:/a/x",
            "a:x",
        ];
        let files = Files {
            names: names.map(str::to_owned).into(),
            ..Files::default()
        };
        for address in ["x", "/x", "./x?b#c", "/a/x", "a/../x"] {
            assert!(files.own("site.css", address).is_some(), "{address}");
        }
        for address in [
            "https://a/x",
            "HTTPS:a/x",
            "//a/x",
            " //a/x",
            "/\t/a/x",
            "\\\\a/x",
            "/\\a/x",
            "a:x",
            "\n//a/x",
            "data:,x",
            "",
            "#x",
            "?x",
            "y",
        ] {
            assert!(files.own("site.css", address).is_none(), "{address:?}");
        }
    }

    #[test]
    fn an_address_of_a_stylesheet_starts_at_its_folder() {
        let files = Files::default();
        let find = |address| files.find("css/site.css", address);
        assert_eq!(find("a.png").as_deref(), Some("css/a.png"));
        assert_eq!(find("../img/./a%20b.png").as_deref(), Some("img/a b.png"));
        assert_eq!(find("/a.png").as_deref(), Some("a.png"));
        assert_eq!(find("../../a.png"), None);
    }
}
