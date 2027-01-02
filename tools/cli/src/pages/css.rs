//! The files of a project that a page can name: everything in `static/`, and what its
//! stylesheets say.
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
    /// This stylesheet comes from the Kit. The others keep their original bytes.
    generated: Option<&'static str>,
    /// The files that stand in a page itself, as the Kit writes them. What no attribute of them
    /// can say is in a stylesheet of the Kit too.
    drawings: BTreeMap<String, Drawing>,
}

/// The stylesheet that the Kit writes for a dress.
pub(super) const SHEET: &str = "look.css";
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
pub(crate) struct Looks(pub(crate) BTreeMap<String, Look>, [Option<&'static str>; 2]);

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
        self.0.iter().filter(|(_, sheet)| sheet.generated).map(|(name, _)| name.as_str())
    }

    /// The stylesheet that this address of a page names.
    pub(crate) fn named(&self, address: &str) -> Option<&str> {
        let name = decoded(plain(address).strip_prefix('/')?)?;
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

    /// Ask for both drawings if any sheet names a color scheme, even inside a nested rule.
    #[cfg(feature = "server")]
    pub(crate) fn mentions_scheme(&self) -> bool {
        self.styles.values().any(|text| Sheet::read(text).scheme)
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
                    let text = text.replace("\r\n", "\n").replace(['\r', '\x0c'], "\n");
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
        self.written(SHEET, "the looks", text)?;
        self.generated = Some(SHEET);
        Ok(())
    }

    /// A file that the Kit writes shares the names of the files in static/.
    fn written(&mut self, own: &'static str, what: &str, text: String) -> Result<(), Diagnostic> {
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
        let own = self.generated == Some(name) || name == DRAWN && self.has_rules();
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
        let digest: String = sum
            .iter()
            .take(6)
            .map(|byte| format!("{byte:02x}"))
            .collect();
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
        let sheets: BTreeMap<_, _> = self.styles.iter().map(read).collect();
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
                let imports = sheet.imports.iter();
                open.extend(imports.filter_map(|address| self.find(&name, plain(address))));
            }
            (name.clone(), look)
        };
        let drawn = self.has_rules().then_some(DRAWN);
        Looks(sheets.keys().map(whole).collect(), [self.generated, drawn])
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
            if let Some((at, why)) = self.refused(name, text) {
                let line = text[..at].matches('\n').count() + 1;
                let place = quote(&format!("{DIR}/{name}"));
                let message = shown![place, " · line ", line, " · ", why];
                return Err(Diagnostic::project("H008", message));
            }
        }
        Ok(())
    }

    /// The place of the first address in the text of this stylesheet that is no file of the
    /// folder, and why it is refused.
    pub(super) fn refused(&self, name: &str, text: &str) -> Option<(usize, Shown)> {
        for (at, found) in Sheet::read(text).addresses {
            let why = match found {
                Ok(address) if self.own(name, &address) => continue,
                Ok(address) if outside(&address) => shown![
                    quote(&address),
                    " is no file of static/. A stylesheet can name nothing else: a page loads no data:, and a rule could tell another site what a field holds. Put the file in static/ and write its address, as \"/image.svg\"."
                ],
                Ok(address) => shown![
                    "No file is at ",
                    quote(&address),
                    ". Put one in static/, or correct the address."
                ],
                Err(why) => why,
            };
            return Some((at, why));
        }
        None
    }

    /// Whether an address of this stylesheet names a file of the folder.
    fn own(&self, sheet: &str, address: &str) -> bool {
        !outside(address)
            && self
                .find(sheet, plain(address))
                .is_some_and(|own| self.names.contains(&own))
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
    scheme: bool,
    classes: BTreeSet<String>,
    empty: BTreeSet<String>,
    /// The names of the values that it reads or looks for, without `data-`.
    data: BTreeSet<String>,
    imports: Vec<String>,
    /// Each address that a browser can load, or why nobody can tell what it is, with its place.
    addresses: Vec<(usize, Result<String, Shown>)>,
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
                        "import" => {
                            if imports_open {
                                sheet.imports.push(own.clone());
                            }
                            Some(Ok(own))
                        }
                        "charset" if !own.eq_ignore_ascii_case("utf-8") => Some(Err("The Kit reads a stylesheet as UTF-8, and a browser would read this one in another way. Write @charset \"utf-8\"; or take the line out.".into())),
                        _ if LOAD.contains(&around) => Some(Ok(own)),
                        _ if around.is_empty() || TEXT.split(' ').any(|own| own == around) => None,
                        _ => Some(unknown(around)),
                    };
                    sheet.addresses.extend(found.map(|found| (at, found)));
                    at = end;
                }
                b'{' => {
                    imports_open = false;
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
                        sheet.scheme |= word.eq_ignore_ascii_case("prefers-color-scheme")
                            || word.eq_ignore_ascii_case("color-scheme");
                        // In brackets it is an attribute, for attr() or for a selector.
                        let value = word.strip_prefix("data-").filter(|_| !inside.is_empty());
                        sheet.data.extend(value.map(str::to_owned));
                        at = end;
                        continue;
                    }
                    let (word, within) = (word.to_ascii_lowercase(), &text[end + 1..]);
                    sheet.scheme |= word == "light-dark";
                    let first = text.len() - within.trim_ascii_start().len();
                    if word == "url" && !text[first..].starts_with(['"', '\'']) {
                        // Up to its ) this is one token, whatever stands in it.
                        let (own, end) = run(text, first, |c| c == ')');
                        if rule != "namespace" {
                            let own = own.trim_ascii_end().to_owned();
                            if imports_open && rule == "import" {
                                sheet.imports.push(own.clone());
                            }
                            sheet.addresses.push((at, Ok(own)));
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
                        sheet.addresses.push((at, unknown(&word)));
                    }
                    inside.push(word);
                    at = end + 1;
                }
            }
        }
        sheet
    }
}

/// The declarations of this text, each with its name and its value, or why no rule can hold them.
/// Nothing that stands in them may end the rule around them. So each bracket and each string has its
/// end here, and where two browsers could read a text in two ways it is refused.
pub(super) fn declarations(text: &str) -> Result<Vec<(String, String)>, String> {
    if text.contains(|c: char| c.is_control() && !matches!(c, '\n' | '\t')) {
        return Err("Take the control character out of Css.".into());
    }
    let bytes = text.as_bytes();
    let (mut found, mut open) = (Vec::new(), Vec::new());
    let (mut start, mut at) = (0, 0);
    loop {
        match bytes.get(at) {
            None | Some(b';') if open.is_empty() => {
                let own = text[start..at].trim_ascii();
                let named = |name: &str| name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '-')
                    && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
                let parts = own.split_once(':').map(|(name, value)| (name.trim_ascii(), value.trim_ascii()));
                match parts.filter(|(name, value)| named(name) && !value.is_empty() && !value.ends_with('\\')) {
                    Some((name, value)) => found.push((name.to_owned(), value.to_owned())),
                    None if own.is_empty() => {}
                    None => return Err(format!("{} is no declaration. Write a name, a colon and a value, as \"gap: 12px\".", quote(own))),
                }
                if at == bytes.len() {
                    break;
                }
                at += 1;
                start = at;
            }
            None => return Err("A bracket in Css has no end. Close it.".into()),
            Some(b'{' | b'}' | b'@') => return Err("Css takes declarations alone, as \"gap: 12px; padding: 0 24px\". Take {, } and @ out.".into()),
            Some(b'/') if bytes.get(at + 1) == Some(&b'*') => return Err("Write a comment in Aiv, not in Css.".into()),
            Some(quote @ (b'"' | b'\'')) => {
                let end = char::from(*quote);
                at = run(text, at + 1, |c| c == end || c == '\n').1;
                if !text[at..].starts_with(end) {
                    return Err("A text in Css has no end. Close its quotation mark.".into());
                }
                at += 1;
            }
            Some(b'(') => { open.push(b')'); at += 1 }
            Some(b'[') => { open.push(b']'); at += 1 }
            Some(end @ (b')' | b']')) => {
                if open.pop() != Some(*end) {
                    return Err("A bracket in Css closes none that is open. Take it out.".into());
                }
                at += 1;
            }
            // As above, a number has its unit with it, and a hash its name.
            Some(b'0'..=b'9' | b'#') => at = name(text, at + 1).1,
            Some(_) => {
                let (Some(word), end) = name(text, at) else {
                    at += 1;
                    continue;
                };
                at = end;
                let Some(within) = text[end..].strip_prefix('(') else { continue };
                if !word.is_ascii() {
                    return Err(format!("No browser has the function {} of Css.", quote(&word)));
                }
                // Without quotation marks an address is one token up to its ), and a " in it starts no text.
                let within = within.trim_ascii_start();
                if word.eq_ignore_ascii_case("url") && !within.starts_with(['"', '\'']) {
                    at = run(text, text.len() - within.len(), |c| matches!(c, ')' | '(' | '"' | '\'')).1;
                    if !text[at..].starts_with(')') {
                        return Err("Write the address in Css as url('/image.svg').".into());
                    }
                    at += 1;
                }
            }
        }
    }
    if found.is_empty() {
        return Err("Css has no declaration. Write one, as \"gap: 12px\", or take it out of the row.".into());
    }
    Ok(found)
}

/// What this condition of a When says outside its brackets, or why it is none. It speaks of the
/// element itself or of the screen, so a look reaches no other element.
pub(super) fn condition(text: &str) -> Result<String, String> {
    let wrong = || format!("{} is no condition of When. Write a state or a part of the element itself, as \":hover\" or \"::before\", or a screen, as \"@media (max-width: 40rem)\".", quote(text));
    let query = text.strip_prefix("@media ");
    let own = query.unwrap_or(text);
    let hides = |c: char| c.is_control() || "{};@\\".contains(c);
    if query.is_none() && !own.starts_with([':', '[']) || own.contains(hides) || own.contains("/*")
        || own.to_ascii_lowercase().contains("url(")
    {
        return Err(wrong());
    }
    let (mut outside, mut open, mut string) = (String::new(), Vec::new(), None);
    for c in own.chars() {
        match c {
            _ if string == Some(c) => string = None,
            _ if string.is_some() => {}
            '"' | '\'' => string = Some(c),
            '(' => open.push(')'),
            '[' => open.push(']'),
            ')' | ']' if open.pop() != Some(c) => return Err(wrong()),
            _ if open.is_empty() && !matches!(c, ')' | ']') => outside.push(c),
            _ => {}
        }
    }
    let known = match query {
        Some(_) => outside.split([' ', ',']).all(|word| ["", "and", "or", "not", "only", "all", "screen", "print"].contains(&word)),
        None => outside.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'-' | b'_')),
    };
    if !known || !open.is_empty() || string.is_some() || own.trim().is_empty() {
        return Err(wrong());
    }
    Ok(outside)
}

/// The text of a string and its end. As in a browser, a line break ends it too.
fn string(text: &str, start: usize) -> (String, usize) {
    let quote = char::from(text.as_bytes()[start]);
    let (own, end) = run(text, start + 1, |c| c == quote || c == '\n');
    (own, end + usize::from(text[end..].starts_with(quote)))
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
    fn a_color_scheme_is_a_css_name_not_a_piece_of_text() {
        assert!(Sheet::read(r"@media (Prefers-Color-\53 cheme: dark) { }").scheme);
        assert!(Sheet::read(":root { COLOR-SCHEME /**/ : light dark }").scheme);
        assert!(Sheet::read("p { color: LIGHT-DARK(black, white) }").scheme);
        assert!(!Sheet::read(r#"/* prefers-color-scheme */ .color-scheme { content: "light-dark(" }"#).scheme);
    }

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

    /// What these leave open would end the rule, or hide the declaration behind them.
    #[test]
    fn a_declaration_never_ends_the_rule_around_it() {
        let read = |text| declarations(text).map(|all| all.into_iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>());
        for (text, all) in [
            ("gap: 12px; padding: 0 24px", &["gap=12px", "padding=0 24px"][..]),
            (" ;GAP :1px;\n --pale: #eee !important ;; ", &["GAP=1px", "--pale=#eee !important"]),
            ("content: \"a; } b\" / 'it\\'s'; color: red", &["content=\"a; } b\" / 'it\\'s'", "color=red"]),
            ("background: url(a;b.png) no-repeat, url( 'c)d.png' )", &["background=url(a;b.png) no-repeat, url( 'c)d.png' )"]),
            ("grid-template-columns: [a] repeat(2, minmax(0, 1fr)) [b]", &["grid-template-columns=[a] repeat(2, minmax(0, 1fr)) [b]"]),
            // No address, because a number has its unit with it. So a text starts inside.
            ("width: 1url(c'd) } e')", &["width=1url(c'd) } e')"]),
            ("font-family: Café, \\31 a", &["font-family=Café, \\31 a"]),
        ] {
            assert_eq!(read(text).unwrap(), all, "{text}");
        }
        for (text, why) in [
            ("", "no declaration"), (" ; ", "no declaration"), ("gap", "is no declaration"), ("gap:", "is no declaration"),
            ("1gap: 2px", "is no declaration"), ("&:hover: red", "is no declaration"), ("color: red\\", "is no declaration"),
            ("color: red } p { color: blue", "declarations alone"), ("@media print { color: red }", "declarations alone"),
            ("color: red /* dark", "comment"), ("color: red /* dark */", "comment"),
            ("content: \"a", "no end"), ("content: 'a\nb'", "no end"), ("content: 'a\\", "no end"),
            ("width: calc(1px", "no end"), ("width: [1px)", "closes none"), ("width: 1px)", "closes none"),
            ("background: url(a\"b)} p { x: y } c\")", "url('/image.svg')"), (r"background: \75 rl(a'b) } c')", "url('/image.svg')"),
            ("background: url(a", "url('/image.svg')"), ("width: 1url(c) } e", "declarations alone"),
            ("background: ×url(a'b) } c')", "No browser"), ("color: red\r", "control"), ("color: \0", "control"),
        ] {
            let said = read(text).expect_err(text);
            assert!(said.contains(why), "{text:?}: {said}");
        }
    }

    #[test]
    fn a_condition_speaks_of_the_element_itself_or_of_the_screen() {
        for (text, outside) in [
            (":hover", ":hover"), (":hover::before", ":hover::before"), ("[aria-current=\"a) b\"]:focus-visible", ":focus-visible"),
            (":not(:disabled)", ":not"), (":is(.card:hover > *, [open])", ":is"),
            ("@media (max-width: 40rem)", ""), ("@media print", "print"),
            ("@media not all and (400px <= width < 70em), print", "not all and , print"),
        ] {
            assert_eq!(condition(text).as_deref(), Ok(outside), "{text}");
        }
        for text in [
            "", "hover", "&:hover", ".card", ":hover a", ":hover, p", ":hover > p", ":hover + p", ":hover.card", ":hover#x", ":hover*",
            ":is(a", ":is(a]", ":is a)", "[a='b]", ":is(a) b", ":hover { } p", ":hover;", r":hover\2c p", ":is(/* a */)",
            "@media", "@media ", "@media prnt", "@media (a", "@media (a) { p", "@media (url(a\"b)) { } (\")", "@supports (a: b)", "@media a @media b", "@media (a)\n",
        ] {
            assert!(condition(text).is_err(), "{text:?}");
        }
    }

    /// The addresses of a stylesheet, with a ? for one that the Kit cannot tell.
    fn addresses(text: &str) -> Vec<String> {
        let all = Sheet::read(text).addresses.into_iter();
        all.map(|(_, own)| own.unwrap_or("?".into())).collect()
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
            assert!(files.own("site.css", address), "{address}");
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
            assert!(!files.own("site.css", address), "{address:?}");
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
