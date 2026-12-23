//! A form is judged by its definition, which the Kit owns: the fields, their
//! order and what each accepts. The author changes values and nothing else. A
//! value is a hole, `none`, a word, a number, a text for a constant header or
//! a reference to a shape. A form never declares a name.
use super::{Problem, Res, problem, split, types};
use crate::runtime::shape_id;
use aiv_transition::show::Message;
use aiv_transition::{dns_name, header_name, header_text, path_fault, request_header, type_name};
use std::collections::{BTreeMap, BTreeSet};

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
        format!("{}{}", self.accepts, self.needs)
    }

    /// Each item is a statement about the provider. A recording shows it, or it is
    /// a claim that the seal lists.
    pub fn claims(&self) -> bool {
        matches!(self.name, "keep" | "accept" | "refuse")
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
pub const KINDS: &[(&str, &[Field])] = &[
    ("outbound", OUTBOUND),
    ("outbound/call", CALL),
    ("types", TYPES),
];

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
        "response-header, .. | none",
        "none",
        "Name up to 8 lowercase headers, each once. set-cookie is never kept.",
    )
    .told(
        "Headers of a reply that the program can read, with outbound.header(kept, \"request-id\").",
        "request-id",
    ),
    open(
        "error",
        "Record | none",
        "?",
        "Name a record of the destination's types. A call that lists refuse needs it.",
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
        "Write an absolute path. {input} fills a whole segment or query value with a field of the inputs.",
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
        "Name a record of the destination's types.",
    )
    .told(
        "The type of the body of an accepted answer. The program reads outbound.Answered(reply, _). Record one reply first: the Kit then lists what it has.",
        "Charge",
    ),
    open(
        "accept",
        "200..299, ..",
        "?",
        "List each status that means the call was answered, once.",
    )
    .told(
        "With one of these the call was answered. The program reads outbound.Answered. A status in neither list is outbound.Unknown.",
        "200",
    ),
    open(
        "refuse",
        "400..599, .. | none",
        "?",
        "List each status that means nothing happened, once. A refusal carries the record that the outbound form names in error.",
    )
    .told(
        "With one of these the provider did nothing. The program reads outbound.Refused(status, problem, _). Leave a status out if something may have happened: the program then reads outbound.Unknown.",
        "402, 409",
    )
    .with(" (needs error in the outbound form)"),
];

/// What the form can say about a type of the destination: where a field is, the
/// text of a constructor, and which text chooses one. Without a word the names
/// say it.
pub const TYPES: &[Field] = &[
    open(
        "place",
        "key.key | header name | {key} | {value}",
        "",
        "Write the keys from the outside in, as metadata.order. A field has one place. A value that goes to two is two fields of one type.",
    )
    .told(
        "Where the provider has this value. Without a place it is under the name of the field. An input can travel in a header, or in the path if the path of its call names it. In an object whose keys are data, {key} is the key of an entry and {value} the whole value beside it. The Kit fills a place that a recording shows.",
        "metadata.order",
    ),
    open(
        "text",
        "the provider's text",
        "",
        "It starts with a letter and holds letters, digits, _ - and .",
    )
    .told(
        "What the provider writes for this constructor. Without a text it is the name in lowercase, as requires_action for RequiresAction.",
        "requires-action",
    ),
    open("by", "key.key", "", "Write the keys from the outside in, as type.").told(
        "The place of the text that says which constructor an object is. Every other field is found under the object.",
        "type",
    ),
];

/// What a name such as Charge.order or Status.Failed takes.
pub fn about(name: &str) -> &'static Field {
    let last = name.rsplit('.').next().unwrap_or("");
    &TYPES[usize::from(types::nominal(last))]
}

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
    let slot = Slot {
        owner: "",
        field,
        value,
    };
    let plain = !value.is_empty() && value.trim() == value;
    let ascii = value.bytes().all(|b| b.is_ascii_graphic() || b == b' ');
    if !plain || !ascii || slot.hole() {
        return Err(slot.refuse());
    }
    slot.check()?;
    Ok(match field.accepts.contains(", ..") {
        true if value != "none" => slot.items()?.join(", "),
        _ => value.into(),
    })
}

/// A field of a definition and the value that somebody gave it.
pub struct Slot<'a> {
    /// The call that it belongs to, or nothing for the destination.
    owner: &'a str,
    pub field: &'static Field,
    pub value: &'a str,
}

/// The values of a form, one for each field of its definition, or everything
/// that is wrong with them. In a draft what comes back may still be unknown, and
/// its fields may be open.
pub fn read<'a>(
    kind: &str,
    owner: &'a str,
    values: &'a [Option<String>],
    draft: bool,
) -> Result<Vec<Slot<'a>>, Vec<Problem>> {
    let (mut slots, mut wrong) = (Vec::new(), Vec::new());
    for (field, value) in fields(kind).iter().zip(values) {
        let value = value.as_deref().unwrap_or("?");
        let slot = Slot {
            owner,
            field,
            value,
        };
        let checked = match slot.hole() {
            true if draft && !field.sealed => Ok(()),
            true => Err(slot.open()),
            false => slot.check(),
        };
        match checked {
            Ok(()) => slots.push(slot),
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
    /// Only in a draft.
    pub fn hole(&self) -> bool {
        self.value == "?"
    }

    /// The field as a reader names it: host, or charge.path.
    pub fn name(&self) -> String {
        match self.owner {
            "" => self.field.name.into(),
            call => format!("{call}.{}", self.field.name),
        }
    }

    pub fn wrong(&self, why: impl Into<Message>) -> Problem {
        problem("U003", 0, &self.name(), why)
    }

    fn open(&self) -> Problem {
        let why = format!("Still open. It takes {}", self.field.takes());
        problem("U001", 0, &self.name(), why)
    }

    /// One value by the rule of its field. A refusal points at the item and the
    /// character. It shows one character at most, and none of a credential.
    fn check(&self) -> Res<()> {
        let odd =
            |text: &str, good: fn(char) -> bool| text.chars().zip(1..).find(|(c, _)| !good(*c));
        let name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let rule = self.field.rule;
        if self.value == "none" && !self.field.accepts.ends_with(" | none") {
            return Err(self.refuse());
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
            "accept" | "refuse" => {
                let all = self.numbers::<u16>()?;
                let once = all.iter().collect::<BTreeSet<_>>().len() == all.len();
                once.then_some(())
                    .ok_or_else(|| self.wrong("List each status once."))
            }
            "method" | "test_loopback" | "body" => self.choice().map(|_| ()),
            // In a draft nobody has declared it yet, so only the name can be wrong.
            "reply" | "error" if self.value != "none" => type_name(self.value)
                .then_some(())
                .ok_or_else(|| self.refuse()),
            "place" | "text" | "by" => {
                let good = match self.field.name {
                    "text" => types::text(self.value),
                    "by" => types::body(self.value),
                    _ => types::place(self.value).is_some(),
                };
                good.then_some(()).ok_or_else(|| self.refuse())
            }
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

    /// Statements about the provider, one word each.
    pub fn stated(&self) -> Res<Vec<&'a str>> {
        let items = self.items()?;
        let words = items.iter().all(|text| !text.contains(' '));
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
            .map(|(item, n)| {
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
                .filter(|(_, text)| header_text(text))
                .ok_or_else(|| self.refuse())?;
            if pairs.insert(name.to_owned(), text.to_owned()).is_some() {
                return Err(self.refuse());
            }
        }
        Ok(pairs)
    }
}
