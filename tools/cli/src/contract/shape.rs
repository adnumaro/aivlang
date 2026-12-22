//! A shape is the provider's data: names that only the provider knows. It holds
//! declarations and no value, grant or setting. No definition can judge it. The
//! recorded samples do, in `evidence`.
use super::{Problem, Res, label, problem, split};
use crate::infra::identifier;

/// The closed list of what a shape file may contain, as every refusal says it.
const HOLDS: &str = "A shape holds newtype Name String, set Name with one text a line, record Name with lines name Type, then at body.place, header name, path, key or value, and choice Name by place with one text a line and its lines under it.";

/// The version of this closed list, as a seal names it.
pub fn mark() -> String {
    crate::runtime::shape_id("aiv/shape/v2")[..8].into()
}

/// Where a value travels. Only an input of a call uses a header or the path.
/// Only a reply has an object whose keys are data. There a line reads the key
/// of an entry, or the whole value beside it.
#[derive(Debug, PartialEq)]
pub enum Place {
    Body(Option<String>),
    Header(String),
    Path,
    Key,
    Value,
}

/// A field of a record, or one text of a closed set.
pub struct Item {
    pub line: usize,
    pub name: String,
    pub claimed: bool,
    /// The type as the manifest writes it, and the innermost name in it.
    kind: String,
    pub base: String,
    pub place: Place,
}

#[derive(Default)]
pub struct Decl {
    pub line: usize,
    pub name: String,
    pub set: bool,
    /// The plain type under a newtype. It has no lines of its own.
    pub wraps: Option<String>,
    /// A choice: the place of the text that chooses, and the name that carries
    /// a text without a line of its own. Its alternatives follow it.
    pub by: Option<(String, Option<String>)>,
    /// An alternative of the choice with this name. It is called `Choice.text`.
    pub of: Option<String>,
    /// It has a hole.
    pub open: bool,
    /// No recording reaches any of it.
    pub claimed: bool,
    pub items: Vec<Item>,
    /// Keys that the provider sends and the program does not receive.
    pub unread: Vec<(usize, String)>,
    /// Its last line, where the Kit adds one.
    pub end: usize,
    /// One of its lines is wrong, so nobody can judge the whole.
    pub broken: bool,
}

impl Item {
    fn row(&self) -> String {
        match self.kind.as_str() {
            "" => self.name.clone(),
            kind => self.row_as(kind),
        }
    }

    /// The manifest's row with a plain type in place of a newtype.
    pub fn row_as(&self, kind: &str) -> String {
        match &self.place {
            Place::Body(Some(place)) => format!("{}:{kind}@{place}", self.name),
            Place::Key => format!("{}:{kind}@{{key}}", self.name),
            Place::Value => format!("{}:{kind}@{{value}}", self.name),
            _ => format!("{}:{kind}", self.name),
        }
    }

    /// What this line states about the provider's data, for a seal.
    pub fn states(&self) -> String {
        match self.kind.is_empty() {
            true => String::new(),
            false => self.travels(&spelled(&self.kind)),
        }
    }

    /// An input as the seal states it: what leaves and where it travels.
    pub fn travels(&self, kind: &str) -> String {
        match &self.place {
            Place::Body(None) => kind.into(),
            Place::Body(Some(place)) => format!("{kind} at {place}"),
            Place::Header(header) => format!("{kind} header {header}"),
            Place::Path => format!("{kind} path"),
            Place::Key => format!("{kind} key"),
            Place::Value => format!("{kind} value"),
        }
    }

    /// Neither a list nor optional.
    pub fn single(&self) -> bool {
        self.kind == self.base
    }

    /// The place in the body, as the provider spells it.
    pub fn key(&self) -> &str {
        match &self.place {
            Place::Body(Some(place)) => place,
            _ => &self.name,
        }
    }

    /// An item of this list can be lost alone.
    pub fn lenient(&self) -> bool {
        self.kind.contains('~')
    }

    pub fn travels_out(&self) -> bool {
        matches!(self.place, Place::Header(_) | Place::Path)
    }
}

impl Decl {
    pub fn rows(&self) -> Vec<String> {
        self.items.iter().map(Item::row).collect()
    }

    /// The provider's text for an alternative.
    pub fn text(&self) -> &str {
        self.name.split_once('.').map_or("", |(_, text)| text)
    }

    /// How a choice reads its object, as a reader and a seal see it.
    pub fn chooses(&self) -> String {
        match &self.by {
            Some((by, None)) => format!("by {by}"),
            Some((by, Some(other))) => format!("by {by} or {other}"),
            None => String::new(),
        }
    }
}

pub fn plain(name: &str) -> bool {
    matches!(name, "String" | "Int" | "Bool")
}

/// `inner` holds `outer`, or is the same place.
pub fn covers(outer: &str, inner: &str) -> bool {
    inner
        .strip_prefix(outer)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The manifest's text for an Aiv type and the innermost name it refers to.
/// Aiv writes a value that may be missing as Result(T, Nil). The manifest
/// writes T? for a field, and T~ for an item of a list.
fn kind(text: &str) -> Option<(String, String)> {
    match missing(text) {
        Some(inner) => complete(inner).map(|(kind, base)| (format!("{kind}?"), base)),
        None => complete(text),
    }
}

fn missing(text: &str) -> Option<&str> {
    text.strip_prefix("Result(")?.strip_suffix(", Nil)")
}

fn complete(text: &str) -> Option<(String, String)> {
    if let Some(item) = text.strip_prefix("List(").and_then(|t| t.strip_suffix(')')) {
        let (kind, base) = complete(missing(item).unwrap_or(item))?;
        let mark = missing(item).map_or("", |_| "~");
        return Some((format!("List({kind}{mark})"), base));
    }
    nominal(text).then(|| (text.to_owned(), text.to_owned()))
}

/// The same type as Aiv writes it.
fn spelled(kind: &str) -> String {
    if let Some(inner) = kind.strip_suffix(['?', '~']) {
        return format!("Result({}, Nil)", spelled(inner));
    }
    match kind.strip_prefix("List(").and_then(|t| t.strip_suffix(')')) {
        Some(item) => format!("List({})", spelled(item)),
        None => kind.to_owned(),
    }
}

fn nominal(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// `name Type`, `name Type at a.b`, `name Type header h` or `name Type path`.
fn item(line: usize, text: &str, claimed: bool) -> Option<Item> {
    let words = split(text, ' ')?;
    let (name, ty, place) = match words[..] {
        [name, ty] => (name, ty, Place::Body(None)),
        [name, ty, "at", place] if !place.contains([':', '@', '"']) => {
            (name, ty, Place::Body(Some(place.into())))
        }
        [name, ty, "header", header] => (name, ty, Place::Header(header.into())),
        [name, ty, "path"] => (name, ty, Place::Path),
        [name, ty, "key"] => (name, ty, Place::Key),
        [name, ty, "value"] => (name, ty, Place::Value),
        _ => return None,
    };
    let (kind, base) = kind(ty)?;
    identifier(name).then(|| Item {
        line,
        name: name.into(),
        claimed,
        kind,
        base,
        place,
    })
}

/// In a draft a hole says that nobody has chosen yet what to read.
/// What could be read, and everything that is wrong.
pub fn parse(source: &str, draft: bool) -> (Vec<Decl>, Vec<Problem>) {
    let mut decls: Vec<Decl> = Vec::new();
    let mut wrong = Vec::new();
    // The lines under one that nobody could read belong to it.
    let mut lost: Option<usize> = None;
    for (raw, line) in source.lines().zip(1..).filter(|(raw, _)| !raw.is_empty()) {
        let level = depth(raw);
        if lost.is_some_and(|above| level > above) {
            continue;
        }
        lost = None;
        let of = decls.last().and_then(Decl::choice);
        let read = match (&of, level) {
            (Some(choice), 1) => alternative(&mut decls, choice, line, raw.trim_start(), draft),
            _ => declare(&mut decls, line, raw, draft),
        };
        if let Err(why) = read {
            wrong.push(why);
            let opens = level == 0 || level == 1 && of.is_some();
            lost = opens.then_some(level);
            if let (false, Some(decl)) = (opens, decls.last_mut()) {
                decl.broken = true;
            }
        }
    }
    // `fill` writes these lines anew, so a draft may disagree with its fields.
    for decl in decls.iter().filter(|_| !draft) {
        for (i, (line, key)) in decl.unread.iter().enumerate() {
            let meets = |other: &str| covers(key, other) || covers(other, key);
            let read = decl.items.iter().any(|f| meets(f.key()));
            if read || decl.unread[..i].iter().any(|(_, other)| meets(other)) {
                wrong.push(problem(
                    "U004",
                    *line,
                    &decl.name,
                    "A key on this line is already covered by a field or by another unread key. An unread key covers everything under it. aivk contract fill writes these lines.",
                ));
                break;
            }
        }
    }
    (decls, wrong)
}

impl Decl {
    /// The choice that a line after this one can belong to.
    fn choice(&self) -> Option<String> {
        let own = self.by.is_some().then(|| self.name.clone());
        self.of.clone().or(own)
    }
}

/// 0 for a declaration, 1 for a line of it and 2 for one of an alternative.
fn depth(raw: &str) -> usize {
    let spaces = raw.len() - raw.trim_start_matches(' ').len();
    (spaces / 2).min(2)
}

const CHOSEN: &str = "Replace ? with one line for each text that the provider can send. aivk contract fill writes those that it recorded.";

/// One text of a choice. The fields of an object with it stand under it.
fn alternative(
    decls: &mut Vec<Decl>,
    choice: &str,
    line: usize,
    text: &str,
    draft: bool,
) -> Res<()> {
    if text == "?" {
        let head = decls.iter_mut().find(|decl| decl.name == choice);
        let head = head.expect("the choice of this line");
        head.open = true;
        if !draft {
            return Err(problem("U001", line, choice, CHOSEN));
        }
        decls.last_mut().expect("the same or a later one").end = line;
        return Ok(());
    }
    let (text, claimed) = match text.strip_suffix(" claimed") {
        Some(text) => (text, true),
        None => (text, false),
    };
    let name = format!("{choice}.{text}");
    let plain = !text.is_empty() && text.bytes().all(|b| b.is_ascii_graphic());
    if !plain || text.contains([':', '@', '"']) {
        let why = "A line under a choice is one text of the provider. The fields that come with it stand under it, two spaces further in.";
        return Err(problem(
            "U004",
            line,
            &format!("{choice}.{}", label(text)),
            why,
        ));
    }
    if decls.iter().any(|decl| decl.name == name) {
        return Err(problem(
            "U004",
            line,
            &name,
            "This text has two lines. Keep one.",
        ));
    }
    let whole = decls.iter().any(|d| d.name == choice && d.claimed);
    if claimed && whole && !draft {
        return Err(problem("U004", line, &name, CLAIMED));
    }
    decls.push(Decl {
        line,
        name,
        claimed,
        of: Some(choice.into()),
        end: line,
        ..Decl::default()
    });
    Ok(())
}

const CLAIMED: &str = "The whole set, record or choice is a claim already, or this is an unread key, which only a recording shows. aivk contract fill writes the markers.";

/// One line: a declaration, or a line of the last one.
fn declare(decls: &mut Vec<Decl>, line: usize, raw: &str, draft: bool) -> Res<()> {
    // The fields of an alternative stand one step further in.
    let inside = decls.last().is_some_and(|decl| decl.of.is_some());
    let text = match depth(raw) {
        2 if inside => &raw[4..],
        0 => raw,
        _ => &raw[2..],
    };
    let refuse = |field: &str| problem("U004", line, field, format!("Not accepted here. {HOLDS}"));
    if text == "?" && draft {
        if let Some(decl) = decls.last_mut().filter(|_| raw != text) {
            decl.end = line;
            decl.open = true;
        }
        return Ok(());
    }
    if text == "?" {
        let (field, why) = match decls.last().filter(|_| raw != text) {
            Some(decl) => (
                decl.name.as_str(),
                "Replace ? with one line for each key that the program reads. aivk contract fill prints them.".into(),
            ),
            None => (
                "shape",
                format!("Replace ? with what the calls send. {HOLDS}"),
            ),
        };
        return Err(problem("U001", line, field, why));
    }
    if text.trim() != text || !text.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
        return Err(refuse(label(text.trim())));
    }
    if raw == text {
        let (bare, claimed) = match text.strip_suffix(" claimed") {
            Some(bare) if !text.starts_with("newtype ") => (bare, true),
            _ => (text, false),
        };
        let words: Vec<_> = bare.split(' ').collect();
        let mut by = None;
        let (set, name, wraps) = match words[..] {
            ["set", name] if nominal(name) => (true, name, None),
            ["record", name] if nominal(name) => (false, name, None),
            ["newtype", name, under] if nominal(name) && plain(under) => {
                (false, name, Some(under.to_owned()))
            }
            ["choice", name, "by", place, ref or @ ..] if nominal(name) => {
                let other = match or[..] {
                    [] => None,
                    ["or", other] if nominal(other) => Some(other.to_owned()),
                    _ => return Err(refuse(name)),
                };
                by = Some((place.to_owned(), other));
                (false, name, None)
            }
            _ => return Err(refuse(label(text))),
        };
        if decls.iter().any(|d| d.name == name) {
            return Err(problem(
                "U004",
                line,
                name,
                format!("{name} is declared twice. Keep one declaration."),
            ));
        }
        decls.push(Decl {
            line,
            name: name.into(),
            set,
            wraps,
            by,
            claimed,
            end: line,
            ..Decl::default()
        });
        return Ok(());
    }
    let decl = decls
        .last_mut()
        .filter(|decl| decl.wraps.is_none() && decl.by.is_none())
        .filter(|decl| (depth(raw) == 2) == decl.of.is_some())
        .ok_or_else(|| refuse(label(text)))?;
    decl.end = line;
    let refuse = || refuse(&format!("{}.{}", decl.name, label(text)));
    let (text, claimed) = match text.strip_suffix(" claimed") {
        Some(text) => (text, true),
        None => (text, false),
    };
    if claimed && !draft && (decl.claimed || text.ends_with(" unread")) {
        return Err(problem(
            "U004",
            line,
            &format!("{}.{}", decl.name, label(text)),
            CLAIMED,
        ));
    }
    if decl.set {
        // The provider's own text. The program sees it in PascalCase.
        if text.contains([' ', ':', '@']) {
            return Err(refuse());
        }
        decl.items.push(Item {
            line,
            name: text.into(),
            claimed,
            kind: String::new(),
            base: String::new(),
            place: Place::Body(None),
        });
    } else if let Some(keys) = text.strip_suffix(" unread") {
        // shortcut: a key with a space, comma or non-ASCII letter cannot be
        // written. Quote it when a provider needs one.
        for key in keys.split(", ") {
            if key.is_empty() || key.contains([' ', ',', '"']) {
                return Err(refuse());
            }
            decl.unread.push((line, key.into()));
        }
    } else {
        // The word after at or header is a name and no place.
        let mut words = text.split(' ').skip(2);
        let mut places = 0;
        while let Some(word) = words.next() {
            places += usize::from(matches!(word, "at" | "header" | "path" | "key" | "value"));
            if matches!(word, "at" | "header") {
                words.next();
            }
        }
        if places > 1 {
            let field = format!("{}.{}", decl.name, label(text));
            let why = "An input travels to one place. For the other, declare a second input of the same newtype.";
            return Err(problem("U004", line, &field, why));
        }
        decl.items
            .push(item(line, text, claimed).ok_or_else(refuse)?);
    }
    Ok(())
}
