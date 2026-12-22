//! A form is judged by its definition, which the Kit owns: the fields, their
//! order and what each accepts. The author changes values and nothing else. A
//! value is a hole, `none`, a word, a number, a text for a constant header or
//! a reference to a shape. A form never declares a name.
use super::{Problem, Res, label, problem, split};
use crate::runtime::shape_id;
use std::collections::BTreeMap;

/// One field of a definition. A hole shows `accepts`, so a new file says what to
/// write. A filled line holds the value alone, and a refusal says the rest.
pub struct Field {
    pub name: &'static str,
    pub accepts: &'static str,
    pub start: &'static str,
    rule: &'static str,
    /// It grants authority, so its value rests on an approval.
    pub sealed: bool,
}

/// A field that grants or withholds authority. It always starts as a hole:
/// also `none` and a usual port are somebody's decision and never the Kit's.
const fn sealed(name: &'static str, accepts: &'static str, rule: &'static str) -> Field {
    Field {
        name,
        accepts,
        start: "?",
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
    Field {
        name,
        accepts,
        start,
        rule,
        sealed: false,
    }
}

/// Every kind of form that the Kit defines, as its header names it.
pub const KINDS: &[(&str, &[Field])] = &[("outbound", OUTBOUND), ("call", CALL)];

pub const OUTBOUND: &[Field] = &[
    sealed(
        "host",
        "lowercase.dns.name",
        "Write the name alone, without a scheme, port, path, credential, wildcard or numeric address.",
    ),
    sealed("port", "1..65535", "HTTPS uses 443."),
    sealed(
        "timeout_ms",
        "1..60000",
        "It is the whole budget for resolution, handshake, request and reply.",
    ),
    sealed(
        "max_bytes",
        "1..1048576",
        "It is the largest reply that the host reads.",
    ),
    sealed(
        "secret_env",
        "TOKEN_ENV_NAME | none",
        "Name the environment variable that holds a bearer credential, in uppercase and outside AIV_ and ERL_. Never write the credential.",
    ),
    sealed(
        "test_loopback",
        "true | false",
        "true reaches a local test double, and only a loopback address.",
    ),
    sealed(
        "body",
        "json | form",
        "It is the encoding of request bodies.",
    ),
    sealed(
        "fixed",
        "request-header \"text\", .. | none",
        "Use lowercase header names. The host owns framing, cookies and authorization.",
    ),
    open(
        "keep",
        "response-header [claimed], .. | none",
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
    sealed("method", "GET | POST | PUT | PATCH | DELETE", ""),
    sealed(
        "path",
        "/segment/{input}?name={input}",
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
    open(
        "accept",
        "200..299 [claimed], ..",
        "?",
        "List each status that means the call was answered, once.",
    ),
    open(
        "refuse",
        "400..599 [claimed], .. | none",
        "none",
        "List each status that means nothing happened, once. A refusal carries the record that the outbound form names in error.",
    ),
];

/// A short digest of a definition. The seal lists it, so a changed definition
/// asks for a new approval of the values that were written for the old one.
pub fn mark(kind: &str) -> String {
    let (_, fields) = KINDS
        .iter()
        .find(|(name, _)| *name == kind)
        .expect("a kind");
    let mut text = format!("aiv/form/v2 {kind}\n");
    for f in *fields {
        text += &format!("{} {} {}\n", f.sealed, f.name, f.accepts);
    }
    shape_id(&text)[..8].into()
}

struct Row<'a> {
    line: usize,
    text: &'a str,
}

/// The lines after the header. A form has one level and no comment: every line
/// is a name of the definition and one value.
fn rows(source: &str) -> Res<Vec<Row<'_>>> {
    let mut rows = Vec::new();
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
        rows.push(Row { line: i + 1, text });
    }
    Ok(rows)
}

/// The line that the Kit writes for a field that nobody has filled.
fn written(field: &Field) -> String {
    let seal = if field.sealed { " (sealed)" } else { "" };
    format!("{}: ? {}{seal}", field.name, field.accepts)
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

/// The values of a form, one for each field of its definition. In a draft what
/// comes back may still be unknown, and its fields may be holes.
pub fn read<'a>(
    source: &'a str,
    kind: &str,
    fields: &'static [Field],
    draft: bool,
) -> Res<Vec<Slot<'a>>> {
    let rows = rows(source)?;
    align(&rows, fields, kind, source.lines().count() + 1)?;
    rows.iter()
        .zip(fields)
        .map(|(row, field)| Slot::new(row, field, draft && !field.sealed))
        .collect()
}

impl<'a> Slot<'a> {
    fn new(row: &Row<'a>, field: &'static Field, unknown: bool) -> Res<Self> {
        let Field {
            name,
            accepts,
            rule,
            ..
        } = field;
        let value = row
            .text
            .strip_prefix(name)
            .and_then(|t| t.strip_prefix(": "))
            .ok_or_else(|| {
                let why = format!("Write this line as {name}: VALUE. {name} takes {accepts}.");
                problem("U002", row.line, name, why)
            })?;
        let hole = value.split(' ').next() == Some("?");
        if hole && !unknown {
            return Err(problem(
                "U001",
                row.line,
                name,
                format!(
                    "{name} is still a hole. Replace ? and what follows it with {accepts}. {rule}"
                ),
            ));
        }
        let slot = Self {
            line: row.line,
            field,
            value: if hole { "?" } else { value },
        };
        if value == "none" && !accepts.ends_with(" | none") {
            return Err(slot.refuse());
        }
        Ok(slot)
    }

    /// Only in a draft.
    pub fn hole(&self) -> bool {
        self.value == "?"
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

    /// Statements about the provider, each with its marker for a claim.
    pub fn stated(&self) -> Res<Vec<(&'a str, bool)>> {
        let split = |item: &'a str| match item.strip_suffix(" claimed") {
            Some(text) => (text, true),
            None => (item, false),
        };
        let items = self.items()?.into_iter().map(split).collect::<Vec<_>>();
        let words = items.iter().all(|(text, _)| !text.contains(' '));
        words.then_some(items).ok_or_else(|| self.refuse())
    }

    /// Whole numbers inside the range that the definition prints.
    pub fn numbers<T: TryFrom<u32>>(&self) -> Res<Vec<T>> {
        let range = self.field.accepts.split([',', ' ']).next().unwrap_or("");
        let (low, high) = range.split_once("..").expect("a printed range");
        let (low, high): (u32, u32) = (low.parse().unwrap(), high.parse().unwrap());
        self.stated()?
            .into_iter()
            .map(|(item, _)| {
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
        if self.value.contains(' ') {
            return Err(self.refuse());
        }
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
    let mut out = format!("form {kind}\n\n");
    for field in *fields {
        out += &match inputs.filter(|_| field.name == "inputs") {
            Some(inputs) => format!("inputs: {inputs}"),
            None if field.start == "?" => written(field),
            None => format!("{}: {}", field.name, field.start),
        };
        out.push('\n');
    }
    Some(out)
}
