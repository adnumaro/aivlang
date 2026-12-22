//! A form is judged by its definition, which the Kit owns: the fields, their
//! order and what each accepts. The author changes values and nothing else. A
//! value is a hole, `none`, a word, a number, a text for a constant header or
//! a reference to a shape. A form never declares a name.
use super::{Problem, Res, label, problem, split};
use crate::runtime::shape_id;
use aiv_transition::show::Message;
use aiv_transition::{dns_name, header_name, path_fault, request_header};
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
    /// What else has to be filled with it. A hole shows this too.
    needs: &'static str,
    /// For whoever asks about this field, and an example of its value.
    pub details: &'static str,
    pub example: &'static str,
}

impl Field {
    /// What an author can give, and what goes with it.
    pub fn takes(&self) -> String {
        format!("{}{}", self.accepts.replace(" [claimed]", ""), self.needs)
    }

    const fn with(mut self, needs: &'static str) -> Self {
        self.needs = needs;
        self
    }

    const fn told(mut self, details: &'static str, example: &'static str) -> Self {
        self.details = details;
        self.example = example;
        self
    }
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
        needs: "",
        details: "",
        example: "",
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
        needs: "",
        details: "",
        example: "",
    }
}

/// Every kind of form that the Kit defines, by its folder under contracts/. The
/// place says the kind, so no line of a file can say another one.
pub const KINDS: &[(&str, &[Field])] = &[("outbound", OUTBOUND), ("outbound/call", CALL)];

pub const OUTBOUND: &[Field] = &[
    sealed(
        "host",
        "lowercase.dns.name",
        "Write the name alone, without a scheme, port, path, credential, wildcard or numeric address.",
    )
    .told(
        "The one place that the calls of this destination reach. An operator gives it. For a test double on this machine it is localhost, with test_loopback=true.",
        "pay.example.com",
    ),
    sealed("port", "1..65535", "HTTPS uses 443.")
    .told(
        "The port of that place. A test double prints its own.",
        "443",
    ),
    sealed(
        "timeout_ms",
        "1..60000",
        "It is the whole budget for resolution, handshake, request and reply.",
    )
    .told(
        "One call ends within this time, from the lookup of the name to the last byte of the reply. After it the program reads outbound.Unknown if the request had left, because the provider may have acted, and outbound.Unsent if not.",
        "3000",
    ),
    sealed(
        "max_bytes",
        "1..1048576",
        "It is the largest reply that the host reads.",
    )
    .told(
        "A larger reply is not read, and the program gets Unknown.",
        "16384",
    ),
    sealed(
        "secret_env",
        "TOKEN_ENV_NAME | none",
        "Name the environment variable that holds a bearer credential, in uppercase and outside AIV_ and ERL_. Never write the credential.",
    )
    .told(
        "The name of a variable, never the credential. The host reads the variable and sends it as a bearer token. The program cannot read it. A test double that nobody approved gets the credential aiv-test-credential.",
        "SHOP_TOKEN",
    ),
    sealed(
        "test_loopback",
        "true | false",
        "true reaches a local test double, and only a loopback address.",
    )
    .told(
        "true reaches only a test double on this machine. false reaches only a public address.",
        "false",
    ),
    sealed(
        "body",
        "json | form",
        "It is the encoding of request bodies.",
    )
    .told(
        "How the values of a request are written. form is a=1&b[c]=2, and json is an object.",
        "json",
    ),
    sealed(
        "fixed",
        "request-header \"text\", .. | none",
        "Use lowercase header names. The host owns framing, cookies and authorization.",
    )
    .told(
        "Headers that every request carries with the same text, such as the version of an interface.",
        "api-version \"2026-11-01\"",
    ),
    open(
        "keep",
        "response-header [claimed], .. | none",
        "none",
        "Name up to 8 lowercase headers, each once. set-cookie is never kept.",
    )
    .told(
        "Headers of a reply that the program can read, with outbound.header(kept, \"request-id\"). The Kit marks one claimed until a recording has it.",
        "request-id",
    ),
    open(
        "error",
        "Record | none",
        "?",
        "Name a record of the destination's shape file. A call that lists refuse needs it.",
    )
    .told(
        "The type of the body of a refusal. Every call with a status in refuse reads it.",
        "ApiError",
    )
    .with(" (a Record if any call lists refuse)"),
];

pub const CALL: &[Field] = &[
    sealed("method", "GET | POST | PUT | PATCH | DELETE", "")
    .told(
        "GET and DELETE send no body.",
        "POST",
    ),
    sealed(
        "path",
        "/segment/{input}?name={input}",
        "Write an absolute path. {input} fills a whole segment or query value with an input that the shape marks path.",
    )
    .told(
        "What the call asks for. An input in braces fills a whole segment or the value of a parameter, and the host encodes it.",
        "/v1/orders/{id}?page={page}",
    ),
    open(
        "inputs",
        "Record | none",
        "none",
        "The application builds this record for the call, so its name follows from the call.",
    )
    .told(
        "The type that the program builds for this call, with one field for each value that it sends. Each field goes to one place: the body, a header or the path. A value that goes to two places is two fields of one type, as key Ticket and delivery Ticket.",
        "ChargeInput",
    ),
    open(
        "reply",
        "Record",
        "?",
        "Name a record of the destination's shape file.",
    )
    .told(
        "The type of the body of an accepted answer. The program reads outbound.Answered(reply, _). Record one reply first: the Kit then lists what it has.",
        "Charge",
    ),
    open(
        "accept",
        "200..299 [claimed], ..",
        "?",
        "List each status that means the call was answered, once.",
    )
    .told(
        "With one of these the call was answered. The program reads outbound.Answered. A status in neither list is outbound.Unknown.",
        "200",
    ),
    open(
        "refuse",
        "400..599 [claimed], .. | none",
        "?",
        "List each status that means nothing happened, once. A refusal carries the record that the outbound form names in error.",
    )
    .told(
        "With one of these the provider did nothing. The program reads outbound.Refused(status, problem, _). Leave a status out if something may have happened: the program then reads outbound.Unknown.",
        "402, 409",
    )
    .with(" (needs error in the outbound form)"),
];

/// The digest of a definition. The seal lists it, so a changed definition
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
    shape_id(&text)
}

struct Row<'a> {
    line: usize,
    text: &'a str,
}

/// A form has one level and no comment: every line is a name of the definition
/// and one value.
fn rows(source: &str) -> Res<Vec<Row<'_>>> {
    let mut rows = Vec::new();
    for (i, text) in source.lines().enumerate() {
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

pub fn fields(kind: &str) -> &'static [Field] {
    let found = KINDS.iter().find(|(name, _)| *name == kind);
    found.expect("a kind").1
}

/// The fields that nobody has to approve.
pub fn open_names(fields: &[Field]) -> String {
    let open = fields.iter().filter(|field| !field.sealed);
    open.map(|field| field.name).collect::<Vec<_>>().join(", ")
}

/// One value that somebody gives for a field, in the spelling of the Kit. What a
/// recording shows is the Kit's to say.
pub fn judge(field: &'static Field, value: &str) -> Res<String> {
    let plain = !value.is_empty() && value.trim() == value;
    let ascii = value.bytes().all(|b| b.is_ascii_graphic() || b == b' ');
    let text = format!("{}: {value}", field.name);
    let slot = Slot::new(
        &Row {
            line: 0,
            text: &text,
        },
        field,
        false,
    )?;
    if !plain || !ascii || slot.value.contains("claimed") {
        return Err(slot.refuse());
    }
    slot.check()?;
    Ok(match field.accepts.contains(", ..") {
        true if value != "none" => slot.items()?.join(", "),
        _ => value.into(),
    })
}

/// The line that the Kit writes for a field that nobody has filled.
pub fn written(field: &Field) -> String {
    let seal = if field.sealed { " (sealed)" } else { "" };
    format!("{}: ? {}{seal}{}", field.name, field.accepts, field.needs)
}

/// Require exactly the fields of the definition, in its order.
fn align(rows: &[Row], fields: &[Field], end: usize) -> Res<()> {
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
                "{name} is not a field of this form. The field on this line is {}. Names belong to the definition. Only the value changes.",
                e.name
            ),
            _ => format!(
                "{name} is not a field of this form. Remove this line. The fields are {list}."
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

/// The values of a form, one for each field of its definition, or everything
/// that is wrong with them. In a draft what comes back may still be unknown, and
/// its fields may be holes.
pub fn read<'a>(
    source: &'a str,
    fields: &'static [Field],
    draft: bool,
) -> Result<Vec<Slot<'a>>, Vec<Problem>> {
    let rows = rows(source).map_err(|p| vec![p])?;
    align(&rows, fields, source.lines().count() + 1).map_err(|p| vec![p])?;
    let (mut slots, mut wrong) = (Vec::new(), Vec::new());
    for (row, field) in rows.iter().zip(fields) {
        let slot = Slot::new(row, field, draft && !field.sealed);
        match slot.and_then(|slot| slot.check().map(|()| slot)) {
            Ok(slot) => slots.push(slot),
            Err(why) => wrong.push(why),
        }
    }
    if wrong.is_empty() {
        Ok(slots)
    } else {
        Err(wrong)
    }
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

    pub fn wrong(&self, why: impl Into<Message>) -> Problem {
        problem("U003", self.line, self.field.name, why)
    }

    /// One value by the rule of its field. A refusal points at the item and the
    /// character. It shows one character at most, and none of a credential.
    fn check(&self) -> Res<()> {
        let odd =
            |text: &str, good: fn(char) -> bool| text.chars().zip(1..).find(|(c, _)| !good(*c));
        let name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let rule = self.field.rule;
        if self.hole() {
            return Ok(());
        }
        match self.field.name {
            "host" => {
                if let Some((c, at)) = odd(self.value, |c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.')
                }) {
                    return Err(self.wrong(format!("Character {at} is {c:?}. {rule}")));
                }
                dns_name(self.value)
                    .then_some(())
                    .ok_or_else(|| self.refuse())
            }
            "secret_env" if self.value != "none" => {
                if let Some((_, at)) = odd(self.value, |c| {
                    c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'
                }) {
                    return Err(self.wrong(format!(
                        "Character {at} is no uppercase letter, digit or _. {rule}"
                    )));
                }
                crate::outbound::secret_name(self.value)
                    .then_some(())
                    .ok_or_else(|| self.refuse())
            }
            "path" => match path_fault(self.value) {
                Some((at, why)) => Err(self.wrong(format!("Character {at}{why}"))),
                None => Ok(()),
            },
            "port" | "timeout_ms" | "max_bytes" => self.number::<u32>().map(|_| ()),
            "accept" | "refuse" => self.numbers::<u16>().map(|_| ()),
            "method" | "test_loopback" | "body" => self.choice().map(|_| ()),
            "fixed" | "keep" => {
                let fixed = self.field.name == "fixed";
                let items = self.items()?;
                for (item, n) in items.iter().zip(1..) {
                    let header = item.split(' ').next().unwrap_or("");
                    if let Some((c, at)) = odd(header, name) {
                        return Err(
                            self.wrong(format!("Item {n}, character {at} is {c:?}. {rule}"))
                        );
                    }
                    let owned = if fixed {
                        !request_header(header)
                    } else {
                        header == "set-cookie"
                    };
                    if !header_name(header) || owned {
                        return Err(self.wrong(format!("Item {n}. {rule}")));
                    }
                }
                if fixed {
                    self.texts().map(|_| ())
                } else {
                    self.stated().map(|_| ())
                }
            }
            _ => self.optional().map(|_| ()),
        }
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
        let items = self.stated()?;
        let many = items.len() > 1;
        items
            .into_iter()
            .zip(1..)
            .map(|((item, _), n)| {
                let digits = !item.starts_with('0') && item.bytes().all(|b| b.is_ascii_digit());
                item.parse()
                    .ok()
                    .filter(|n| digits && (low..=high).contains(n))
                    .and_then(|n| T::try_from(n).ok())
                    .ok_or_else(|| match many {
                        true => self.wrong(format!("Item {n} is no whole number in {range}.")),
                        false => self.refuse(),
                    })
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
    let mut out = String::new();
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
