//! The files of a project that a page can name: everything in `static/`, and what its
//! stylesheets say.
use crate::Diagnostic;
use aiv_transition::{form::quote, show::Name, shown};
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
                if name.ends_with(".css") {
                    let Ok(text) = fs::read_to_string(item.path()) else {
                        return refuse("The Kit cannot read this stylesheet as UTF-8 text.");
                    };
                    self.styles.insert(name.clone(), text);
                }
                self.names.insert(name);
            } else {
                return refuse("Only files and folders belong here. A symbolic link does not.");
            }
        }
        Ok(())
    }

    pub(crate) fn copy(&self, name: &str, to: &Path) -> Result<(), Diagnostic> {
        fs::copy(self.dir.join(name), to)?;
        Ok(())
    }

    /// The address of a file as a page has it. It holds a digest of the content, so a browser
    /// can keep the file for ever and still gets a new version at once.
    pub(crate) fn address(&self, name: &str, id: &str) -> Result<String, Diagnostic> {
        let sum = Sha256::digest(fs::read(self.dir.join(name))?);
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

    pub(crate) fn styles(&self) -> impl Iterator<Item = &str> {
        self.styles.keys().map(String::as_str)
    }

    /// Every class that a rule of a stylesheet names.
    pub(crate) fn classes(&self) -> BTreeSet<String> {
        self.styles
            .values()
            .flat_map(|text| Sheet::read(text).classes)
            .collect()
    }

    /// The first address of a stylesheet that leads to no file.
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
            for (at, address) in Sheet::read(text).addresses {
                let plain = address.split(['?', '#']).next().unwrap_or_default();
                let outside = plain.is_empty()
                    || plain.starts_with("//")
                    || plain
                        .split('/')
                        .next()
                        .is_some_and(|start| start.contains(':'));
                if outside
                    || self
                        .find(name, plain)
                        .is_some_and(|own| self.names.contains(&own))
                {
                    continue;
                }
                let line = text[..at].matches('\n').count() + 1;
                let message = shown![
                    quote(&format!("{DIR}/{name}")),
                    " · line ",
                    line,
                    " · No file is at ",
                    quote(&address),
                    ". Put one in static/, or correct the address."
                ];
                return Err(Diagnostic::project("H008", message));
            }
        }
        Ok(())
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

/// What a stylesheet names. It reads the tokens of CSS and no more: a name stands before `{`
/// in a selector and nowhere else, so a value such as `.5s` or `url(a.png)` is no class.
#[derive(Default)]
struct Sheet {
    classes: BTreeSet<String>,
    /// Each `url()` and `@import` with its place.
    addresses: Vec<(usize, String)>,
}

impl Sheet {
    fn read(text: &str) -> Sheet {
        let mut sheet = Sheet::default();
        let mut open: Vec<String> = Vec::new();
        let mut start = 0;
        let mut at = 0;
        let bytes = text.as_bytes();
        while at < bytes.len() {
            match bytes[at] {
                b'/' if text[at..].starts_with("/*") => {
                    at = text[at..].find("*/").map_or(text.len(), |end| at + end + 2);
                }
                b'"' | b'\'' => {
                    let end = string(bytes, at);
                    let inner = text.get(at + 1..end.saturating_sub(1)).unwrap_or_default();
                    let before = text[start..at].trim();
                    if before.eq_ignore_ascii_case("@import") {
                        sheet.addresses.push((at, inner.into()));
                    }
                    at = end;
                }
                b'{' => {
                    let own = text[start..at].trim_start();
                    // @media and @layer name no element. @scope does.
                    if !own.starts_with('@') || own.starts_with("@scope") {
                        sheet.classes.extend(open.drain(..));
                    }
                    open.clear();
                    (at, start) = (at + 1, at + 1);
                }
                b'}' | b';' => {
                    open.clear();
                    (at, start) = (at + 1, at + 1);
                }
                b'.' => {
                    let (name, end) = name(text, at + 1);
                    open.extend(name);
                    at = end;
                }
                b'\\' => at += 1 + text[at + 1..].chars().next().map_or(0, char::len_utf8),
                _ if text
                    .get(at..at + 4)
                    .is_some_and(|own| own.eq_ignore_ascii_case("url(")) =>
                {
                    let from = at + 4 + text[at + 4..].len() - text[at + 4..].trim_start().len();
                    let quoted = matches!(bytes.get(from), Some(b'"' | b'\''));
                    let end = match quoted {
                        true => string(bytes, from),
                        false => text[from..].find(')').map_or(text.len(), |end| from + end),
                    };
                    let inner = match quoted {
                        true => text.get(from + 1..end.saturating_sub(1)),
                        false => text.get(from..end),
                    };
                    sheet
                        .addresses
                        .push((at, inner.unwrap_or_default().trim().into()));
                    at = end;
                }
                _ => at += 1,
            }
        }
        sheet
    }
}

/// The end of a quoted string, after its last quote.
fn string(bytes: &[u8], start: usize) -> usize {
    let mut at = start + 1;
    while at < bytes.len() && bytes[at] != bytes[start] {
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    (at + 1).min(bytes.len())
}

/// The name that starts here, without its escapes, and its end.
fn name(text: &str, start: usize) -> (Option<String>, usize) {
    let mut name = String::new();
    let mut rest = text[start..].char_indices().peekable();
    while let Some((_, c)) = rest.peek().copied() {
        if c == '\\' {
            rest.next();
            let mut hex = String::new();
            while hex.len() < 6 && rest.peek().is_some_and(|(_, c)| c.is_ascii_hexdigit()) {
                hex.extend(rest.next().map(|(_, c)| c));
            }
            if hex.is_empty() {
                name.extend(rest.next().map(|(_, c)| c));
            } else {
                // One blank after the digits belongs to the escape.
                rest.next_if(|(_, c)| c.is_ascii_whitespace());
                name.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
            }
            continue;
        }
        let first = name.is_empty() && c.is_ascii_digit();
        if first || !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii()) {
            break;
        }
        name.push(c);
        rest.next();
    }
    let end = rest.peek().map_or(text.len(), |(at, _)| start + at);
    ((!name.is_empty()).then_some(name), end)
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
@media (min-width: 40.5em) { .sm\:flex { margin: .no; .nested & { } } }
@layer base.no { .deep { } }
.\32 xl { } .é-ü { src: url( "b c.woff2" ) } @scope (.card) { } a[href$=".no"] { }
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
        let addresses: Vec<_> = sheet
            .addresses
            .iter()
            .map(|(_, own)| own.as_str())
            .collect();
        assert_eq!(addresses, ["base.css", "img/a.no.png", "b c.woff2"]);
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
