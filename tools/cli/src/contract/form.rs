//! A form is judged by its definition, which the Kit owns: the fields, their
//! order and what each accepts. The author changes values and nothing else. A
//! value is a hole, `none`, a word, a number, a text for a constant header or
//! a reference to a shape. A form never declares a name.
use super::{Problem, Res, label, problem, split};
use crate::runtime::shape_id;
use std::collections::BTreeMap;

/// One field of a definition. `accepts` is printed in every file and compared
/// verbatim, so the file itself says what to write. `start` is what the Kit
/// writes: a hole when a value is required, else the default or `none`.
pub struct Field {
    pub name: &'static str,
    pub accepts: &'static str,
    pub start: &'static str,
    rule: &'static str,
    /// It grants authority, so a change of its value needs a new seal.
    pub sealed: bool,
}

const fn field(
    name: &'static str,
    accepts: &'static str,
    start: &'static str,
    rule: &'static str,
) -> Field {
    Field {
        name,
        accepts,
        start,
        rule,
        sealed: true,
    }
}

/// A field about what comes back. It grants nothing.
const fn open(
    name: &'static str,
    accepts: &'static str,
    start: &'static str,
    rule: &'static str,
) -> Field {
    let mut field = field(name, accepts, start, rule);
    field.sealed = false;
    field
}

/// Every kind of form that the Kit defines, as its header names it. The sealed
/// fields of a definition come first.
pub const KINDS: &[(&str, &[Field])] = &[("outbound", OUTBOUND), ("call", CALL)];

pub const OUTBOUND: &[Field] = &[
    field(
        "host",
        "lowercase.dns.name",
        "?",
        "Write the name alone, without a scheme, port, path, credential, wildcard or numeric address.",
    ),
    field("port", "1..65535", "443", ""),
    field(
        "timeout_ms",
        "1..60000",
        "?",
        "It is the whole budget for resolution, handshake, request and reply.",
    ),
    field(
        "max_bytes",
        "1..1048576",
        "?",
        "It is the largest reply that the host reads.",
    ),
    field(
        "secret_env",
        "TOKEN_ENV_NAME | none",
        "none",
        "Name the environment variable that holds a bearer credential, in uppercase and outside AIV_ and ERL_. Never write the credential.",
    ),
    field(
        "test_loopback",
        "true | false",
        "false",
        "true reaches a local test double, and only a loopback address.",
    ),
    field("body", "json | form", "json", ""),
    field(
        "fixed",
        "request-header \"text\", .. | none",
        "none",
        "Use lowercase header names. The host owns framing, cookies and authorization.",
    ),
    open(
        "keep",
        "response-header, .. | none",
        "none",
        "Name up to 8 lowercase headers, each once. set-cookie is never kept.",
    ),
    open(
        "error",
        "Record | none",
        "none",
        "Name a record of the destination's shape file. A call that lists refuse needs it.",
    ),
];

pub const CALL: &[Field] = &[
    field("method", "GET | POST | PUT | PATCH | DELETE", "?", ""),
    field(
        "path",
        "/segment/{input}?name={input}",
        "?",
        "Write an absolute path. {input} fills a whole segment or query value with an input that the shape marks path.",
    ),
    open(
        "inputs",
        "Record | none",
        "none",
        "The application builds this record for the call, so its name follows from the call.",
    ),
    open(
        "reply",
        "Record",
        "?",
        "Name a record of the destination's shape file.",
    ),
    open("accept", "200..299, ..", "200", "List each status once."),
    open(
        "refuse",
        "400..599, .. | none",
        "none",
        "List each status once. A refusal carries the record that the outbound form names in error.",
    ),
];

const SEALED: &str = "sealed";
const OPEN: &str = "open";

fn heading(field: &Field) -> &'static str {
    if field.sealed { SEALED } else { OPEN }
}

/// A short digest of a definition. It ties a file to the definition that the
/// Kit wrote it from, also when a change shows in no printed text.
fn mark(kind: &str, fields: &[Field]) -> String {
    let mut text = format!("aiv/form/v1 {kind}\n");
    for f in fields {
        text += &format!("{} {}: {} = {}\n", heading(f), f.name, f.accepts, f.start);
    }
    shape_id(&text)[..8].into()
}

struct Row<'a> {
    line: usize,
    text: &'a str,
    heading: &'a str,
}

/// The lines after the header. A form has one level and no comment: every line
/// is a heading, or the definition's text and one value.
fn rows(source: &str) -> Res<Vec<Row<'_>>> {
    let mut rows = Vec::new();
    let mut heading = "";
    for (i, text) in source.lines().enumerate().skip(1) {
        if text.is_empty() {
            continue;
        }
        if text.trim() != text || !text.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
            return Err(problem(
                "U002",
                i + 1,
                label(text.trim()),
                "A form has one field on each line. Use printable ASCII without indentation or a trailing space.",
            ));
        }
        match (heading, text) {
            ("", SEALED) | (SEALED, OPEN) => heading = text,
            (_, SEALED | OPEN) => {
                return Err(problem(
                    "U002",
                    i + 1,
                    text,
                    "A form has the heading sealed once, then open once. They belong to the definition.",
                ));
            }
            _ => rows.push(Row {
                line: i + 1,
                text,
                heading,
            }),
        }
    }
    Ok(rows)
}

fn written(field: &Field) -> String {
    format!("{}: {} = VALUE", field.name, field.accepts)
}

/// Require exactly the fields of the definition, in its order.
fn align(rows: &[Row], fields: &[Field], kind: &str, end: usize) -> Res<()> {
    let names: Vec<_> = rows.iter().map(|row| label(row.text)).collect();
    let list = fields.iter().map(|f| f.name).collect::<Vec<_>>().join(", ");
    let mut next = 0;
    for (row, name) in rows.iter().zip(&names) {
        let expected = fields.get(next);
        if expected.is_some_and(|f| f.name == *name) {
            next += 1;
            continue;
        }
        let known = fields.iter().position(|f| f.name == *name);
        let why = match (known, expected) {
            _ if matches!(*name, "record" | "set" | "type") => {
                "A form takes values and references, never a declaration. Declare the provider's data in the destination's shape file.".into()
            }
            (Some(at), _) if at < next => {
                format!("{name} appears twice. Keep one line for each field.")
            }
            (Some(_), Some(e)) if names.contains(&e.name) => format!(
                "{name} is out of order. {} belongs on this line. The fields keep the order of the definition: {list}.",
                e.name
            ),
            (Some(_), Some(e)) => {
                return Err(problem(
                    "U002",
                    row.line,
                    e.name,
                    format!(
                        "{} is missing before {name}. Every field of the definition appears, also when it is empty. Insert this line: {}",
                        e.name,
                        written(e)
                    ),
                ));
            }
            (None, Some(e)) if !names.contains(&e.name) => format!(
                "{name} is not a field of form {kind}. The field on this line is {}. Names belong to the definition. Only the value changes.",
                e.name
            ),
            _ => format!(
                "{name} is not a field of form {kind}. Remove this line. The fields are {list}."
            ),
        };
        return Err(problem("U002", row.line, name, why));
    }
    match fields.get(next) {
        Some(e) => Err(problem(
            "U002",
            end,
            e.name,
            format!(
                "{} is missing. Every field of the definition appears, also when it is empty. Add this line: {}",
                e.name,
                written(e)
            ),
        )),
        None => Ok(()),
    }
}

/// A checked line of a definition and the value that the author gave it.
pub struct Slot<'a> {
    pub line: usize,
    pub field: &'static Field,
    pub value: &'a str,
}

/// The values of a form, one for each field of its definition.
pub fn read<'a>(source: &'a str, kind: &str, fields: &'static [Field]) -> Res<Vec<Slot<'a>>> {
    let rows = rows(source)?;
    align(&rows, fields, kind, source.lines().count() + 1)?;
    for (row, field) in rows.iter().zip(fields) {
        if row.heading != heading(field) {
            return Err(problem(
                "U002",
                row.line,
                field.name,
                format!(
                    "This field belongs under the heading {}. The definition says which values the seal covers.",
                    heading(field)
                ),
            ));
        }
    }
    let header = format!("form {kind} {}", mark(kind, fields));
    if source.lines().next() != Some(&header) {
        return Err(problem(
            "U002",
            1,
            "form",
            format!(
                "This file does not carry the mark of this Kit's definition. The definition may have changed since. Compare the file with a new one from aivk contract {kind} NAME, then write: {header}"
            ),
        ));
    }
    rows.iter()
        .zip(fields)
        .map(|(row, field)| Slot::new(row, field))
        .collect()
}

impl<'a> Slot<'a> {
    fn new(row: &Row<'a>, field: &'static Field) -> Res<Self> {
        let Field {
            name,
            accepts,
            start,
            rule,
            ..
        } = field;
        let value = row
            .text
            .strip_prefix(name)
            .and_then(|t| t.strip_prefix(": "))
            .and_then(|t| t.strip_prefix(accepts))
            .and_then(|t| t.strip_prefix(" = "))
            .ok_or_else(|| {
                problem(
                    "U002",
                    row.line,
                    name,
                    format!(
                        "The text before the value belongs to the definition. Write this line as: {}",
                        written(field)
                    ),
                )
            })?;
        let slot = Self {
            line: row.line,
            field,
            value,
        };
        match value {
            "?" => Err(problem(
                "U001",
                row.line,
                name,
                format!("{name} is still a hole. Replace ? with {accepts}. {rule}"),
            )),
            "none" if *start != "none" => Err(slot.refuse()),
            _ => Ok(slot),
        }
    }

    pub fn wrong(&self, why: impl Into<String>) -> Problem {
        problem("U003", self.line, self.field.name, why)
    }

    /// Never repeat the value: a pasted credential must not reach a log.
    pub fn refuse(&self) -> Problem {
        let Field {
            name,
            accepts,
            rule,
            ..
        } = self.field;
        self.wrong(format!(
            "This value is not accepted. {name} takes {accepts}. {rule}"
        ))
    }

    pub fn word(&self) -> Res<String> {
        (!self.value.is_empty() && !self.value.contains([' ', '"']))
            .then(|| self.value.to_owned())
            .ok_or_else(|| self.refuse())
    }

    pub fn optional(&self) -> Res<Option<String>> {
        (self.value != "none").then(|| self.word()).transpose()
    }

    /// One of the literal alternatives that the definition prints.
    pub fn choice(&self) -> Res<&'a str> {
        self.field
            .accepts
            .split(" | ")
            .any(|option| option == self.value)
            .then_some(self.value)
            .ok_or_else(|| self.refuse())
    }

    pub fn items(&self) -> Res<Vec<&'a str>> {
        if self.value == "none" {
            return Ok(Vec::new());
        }
        split(self.value, ',')
            .filter(|items| !items.is_empty())
            .ok_or_else(|| self.refuse())
    }

    /// Whole numbers inside the range that the definition prints.
    pub fn numbers<T: TryFrom<u32>>(&self) -> Res<Vec<T>> {
        let range = self.field.accepts.split([',', ' ']).next().unwrap_or("");
        let (low, high) = range.split_once("..").expect("a printed range");
        let (low, high): (u32, u32) = (low.parse().unwrap(), high.parse().unwrap());
        self.items()?
            .into_iter()
            .map(|item| {
                let digits = !item.starts_with('0') && item.bytes().all(|b| b.is_ascii_digit());
                item.parse()
                    .ok()
                    .filter(|n| digits && (low..=high).contains(n))
                    .and_then(|n| T::try_from(n).ok())
                    .ok_or_else(|| self.refuse())
            })
            .collect()
    }

    pub fn number<T: TryFrom<u32>>(&self) -> Res<T> {
        let mut found = self.numbers()?;
        match found.pop() {
            Some(n) if found.is_empty() => Ok(n),
            _ => Err(self.refuse()),
        }
    }

    /// `name "text"` pairs.
    pub fn texts(&self) -> Res<BTreeMap<String, String>> {
        let mut pairs = BTreeMap::new();
        for item in self.items()? {
            let (name, text) = item
                .split_once(' ')
                .and_then(|(name, text)| Some((name, text.strip_prefix('"')?.strip_suffix('"')?)))
                .filter(|(_, text)| !text.contains('"'))
                .ok_or_else(|| self.refuse())?;
            if pairs.insert(name.to_owned(), text.to_owned()).is_some() {
                return Err(self.refuse());
            }
        }
        Ok(pairs)
    }
}

/// The form that the Kit writes. `inputs` is the only value it can fill in.
pub fn blank(kind: &str, inputs: Option<&str>) -> Option<String> {
    let (_, fields) = KINDS.iter().find(|(name, _)| *name == kind)?;
    let mut out = format!("form {kind} {}\n", mark(kind, fields));
    let mut under = "";
    for field in *fields {
        if under != heading(field) {
            under = heading(field);
            out += &format!("\n{under}\n");
        }
        let value = inputs
            .filter(|_| field.name == "inputs")
            .unwrap_or(field.start);
        out += &format!("{}: {} = {value}\n", field.name, field.accepts);
    }
    Some(out)
}
