// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! The definition of each form, which the Kit owns: the fields, their order and
//! what each accepts. An author gives values and nothing else. `Kind::judge` is the
//! one place that says whether a value is one, by the whole name that it is for. It
//! serves whoever gives a value and whoever reads one from a file.
//!
//! A form is a file `contracts/FOLDER/NAME.aivf`. The folder says which kind of form
//! it is, so no line of a file can say another one.
pub mod file;
pub mod lower;
pub mod merge;
pub mod store;

use crate::{
    body_place, dns_name, fixed_headers, header_name, header_text, input_type, kept_headers,
    path_fault, request_header, rule, service_name,
    show::{Foreign, Message, Name, Shown},
    shown, text_name, type_name, valid_name,
};
use std::collections::{BTreeMap, BTreeSet};

/// The folder of a project that holds them all.
pub const DIR: &str = "contracts";

/// What is wrong with one value or one line of a contract.
#[derive(Clone, Debug)]
pub struct Problem {
    /// Of the Kit, or of the compiler for a file of types.
    pub code: String,
    /// Zero when the problem has no line of its own.
    pub line: usize,
    pub field: Shown,
    pub why: Message,
}

pub type Res<T> = Result<T, Problem>;

pub fn problem(code: &str, line: usize, field: &str, why: impl Into<Message>) -> Problem {
    Problem {
        code: code.into(),
        line,
        // A name has no blank and an end. Anything else is a text of somebody.
        field: match field {
            "" => Shown::default(),
            field if field.len() <= 200 && !field.contains(' ') => Name(field).into(),
            field => quote(field),
        },
        why: why.into(),
    }
}

/// A text that the Kit did not write and that no rule judged. It has one mark,
/// the quotes, and one limit.
pub fn quote(text: &str) -> Shown {
    let start: String = text.chars().take(64).collect();
    let more = text.chars().count() - start.chars().count();
    match more {
        0 => Foreign(text).into(),
        _ => shown![Foreign(&start), " and ", more, " more"],
    }
}

/// Split at separators outside quotes and parentheses. None when unbalanced
/// or when a piece is empty.
pub fn split(text: &str, separator: char) -> Option<Vec<&str>> {
    let (mut pieces, mut start, mut depth, mut quoted) = (Vec::new(), 0, 0usize, false);
    for (i, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.checked_sub(1)?,
            c if c == separator && !quoted && depth == 0 => {
                pieces.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    pieces.push(text[start..].trim());
    (!quoted && depth == 0 && pieces.iter().all(|p| !p.is_empty())).then_some(pieces)
}

/// One kind of form.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    /// Its folder under contracts/.
    pub folder: &'static str,
    /// What one of them is, for whoever asks which there are.
    pub about: &'static str,
    pub fields: &'static [Field],
    pub part: Part,
    /// What the form can say about names that somebody declared elsewhere.
    pub places: &'static [Field],
    /// Whether a form of this kind can have this name.
    pub named: fn(&str) -> bool,
    /// Which of `places` a name is about.
    pub placed: fn(&str) -> Option<usize>,
    /// What such a name says as long as nobody gives a value for it.
    pub said: fn(&str) -> Option<String>,
    /// The other files that a form of this kind can have beside it, by their ends.
    pub beside: &'static [&'static str],
    /// What does not go together in one form, although each value is one.
    pub fits: fn(&file::Sheet) -> Vec<Problem>,
}

/// The same fields again for each part that the author names, as a call.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub fields: &'static [Field],
    /// Whether a part can have this name.
    pub named: fn(&str) -> bool,
    /// What one is called, and one of its fields by its whole name.
    pub word: &'static str,
    pub example: &'static str,
}

/// A kind of form that has no parts.
const WHOLE: Part = Part {
    fields: &[],
    named: |_| false,
    word: "",
    example: "",
};

/// The kind of a folder. A test makes others of the same folder.
impl PartialEq for Kind {
    fn eq(&self, other: &Self) -> bool {
        self.folder == other.folder
    }
}

/// Every kind of form that the Kit defines.
pub static KINDS: &[&Kind] = &[&OUTBOUND, &QUEUE];

/// The kind of a form and its own name, from the name that a command takes, as
/// outbound/gateway.
pub fn find(whole: &str) -> Option<(&'static Kind, &str)> {
    let (folder, name) = whole.split_once('/')?;
    let kind = KINDS.iter().find(|kind| kind.folder == folder)?;
    (kind.named)(name).then_some((kind, name))
}

impl Kind {
    /// The file of a form, or another one beside it.
    pub fn place(&self, name: &str, extension: &str) -> String {
        format!("{DIR}/{}/{name}.{extension}", self.folder)
    }

    /// The definition of a field by its whole name: host, charge.path, Charge.order.
    /// The name alone says it, whatever a form or a file of types has.
    pub fn about(&self, name: &str) -> Option<&'static Field> {
        let find = |fields: &'static [Field], own: &str| fields.iter().find(|f| f.name == own);
        if let Some(own) = find(self.fields, name) {
            return Some(own);
        }
        let part = name.split_once('.');
        if let Some((_, own)) = part.filter(|(owner, _)| (self.part.named)(owner)) {
            return find(self.part.fields, own);
        }
        (self.placed)(name).map(|at| &self.places[at])
    }

    /// The part that a name belongs to, or nothing for a field of the form itself.
    pub fn owner<'a>(&self, name: &'a str) -> &'a str {
        let part = name.split_once('.');
        let own = part.filter(|(owner, _)| (self.part.named)(owner));
        own.map_or("", |(owner, _)| owner)
    }

    /// Whether a name is about something that somebody declared elsewhere.
    pub fn is_place(&self, name: &str) -> bool {
        self.fields.iter().all(|f| f.name != name)
            && self.owner(name).is_empty()
            && (self.placed)(name).is_some()
    }

    /// What a name says if nobody gives a value for it. Nothing says which text
    /// chooses.
    pub fn usual(&self, name: &str) -> Option<String> {
        (self.said)(name)
    }

    /// The fields that nobody has to approve.
    pub fn open_names(fields: &[Field]) -> String {
        let open = fields.iter().filter(|field| !field.sealed);
        open.map(|field| field.name).collect::<Vec<_>>().join(", ")
    }

    /// One value for a name of the form, in the spelling of the Kit. It is judged by
    /// itself. What does not go together is another question.
    pub fn judge(&self, name: &str, value: &str) -> Res<String> {
        let Some(field) = self.about(name) else {
            return Err(self.unknown(name));
        };
        let slot = Slot {
            name: name.into(),
            field,
            value: Some(value),
        };
        // The items of a list lose every blank of Unicode, so a list could hide one.
        let plain = |c: char| c.is_ascii_graphic() || c == ' ';
        if value.trim() != value || value.is_empty() || !value.chars().all(plain) {
            return Err(slot.refuse());
        }
        slot.check()?;
        if !field.lists() || slot.word() {
            return Ok(value.into());
        }
        let mut items = slot.items()?;
        if !matches!(field.take, Take::Outbound) {
            // Their order says nothing, so one set of them has one spelling.
            items.sort_unstable();
        }
        Ok(items.join(", "))
    }

    fn unknown(&self, name: &str) -> Problem {
        let names = |fields: &[Field]| {
            let names: Vec<_> = fields.iter().map(|f| f.name).collect();
            names.join(", ")
        };
        let (owner, own) = name.split_once('.').unwrap_or(("", name));
        let why = if !self.places.is_empty() && nominal(owner) {
            "There is no such name. A type has at most 64 letters and digits, and a field or a constructor of it follows, as Charge.order or Status.Failed.".into()
        } else if owner.is_empty() || self.part.fields.is_empty() {
            let Part { word, example, .. } = self.part;
            let part = match word {
                "" => String::new(),
                word => format!(" One of a {word} has its name in front, as {example}."),
            };
            let fields = names(self.fields);
            format!("There is no such field. The fields are {fields}.{part}")
        } else if (self.part.named)(owner) && !own.contains('.') {
            let fields = names(self.part.fields);
            let word = self.part.word;
            format!("There is no such field. The fields of a {word} are {fields}.")
        } else {
            let word = self.part.word;
            format!("This is no name for a {word}. It has at most 48 lowercase letters, digits and _, and is no word of the language.")
        };
        problem("U002", 0, name, why)
    }
}

/// Whether a word is a name of some kind.
type Good = fn(&str) -> bool;

/// What a value of a field is. Each of them can also be `none` or `any`, if the
/// field says so.
#[derive(Clone, Copy, Debug)]
pub enum Take {
    /// The rules of an outside service, by the name of the field.
    Outbound,
    /// One of the words that the field prints.
    Word,
    /// A whole number in the range that it prints.
    Number,
    One(Good),
    /// Names, each once. Their order says nothing.
    Each(Good),
    /// A name and what belongs to it, as in `flow flows`. Each name once.
    Pairs(Good, Good),
    /// A sentence for a reader.
    Text,
}

/// One field of a definition. A hole shows `accepts`, so a new file says what to
/// write. A filled line holds the value alone, and a refusal says the rest.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    pub name: &'static str,
    pub accepts: &'static str,
    pub start: &'static str,
    take: Take,
    pub rule: &'static str,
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

    /// It holds any number of entries.
    pub fn lists(&self) -> bool {
        self.accepts.contains(", ..")
    }

    /// Each entry is a name with what belongs to it.
    pub fn pairs(&self) -> bool {
        matches!(self.take, Take::Pairs(..)) || self.name == "fixed"
    }

    /// What a refusal of this field says, for whoever asks before filling it.
    pub fn whole_rule(&self) -> String {
        match self.name {
            "path" => format!("{} {} {}", self.rule, rule::PATH, rule::PERCENT),
            _ => self.rule.into(),
        }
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
        take: Take::Outbound,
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
        take: Take::Outbound,
        rule,
        sealed: false,
        needs: "",
        details: "",
        example: "",
    }
}

/// A service outside the program, with its calls.
pub static OUTBOUND: Kind = Kind {
    folder: "outbound",
    about: "a service outside the program",
    fields: SERVICE,
    part: Part {
        fields: CALL,
        named: plain,
        word: "call",
        example: "charge.path",
    },
    places: TYPES,
    named: plain,
    placed: titled,
    said,
    beside: &["aivl", "seal"],
    // The types have a part in it, so `aivk` judges the whole of it.
    fits: |_| Vec::new(),
};

/// A kind of form that says nothing about names of somebody else, stands alone and
/// has no rule between two values. Each one below changes what is different.
const PLAIN: Kind = Kind {
    folder: "",
    about: "",
    fields: &[],
    part: WHOLE,
    places: &[],
    named: plain,
    placed: |_| None,
    said: |_| None,
    beside: &[],
    fits: |_| Vec::new(),
};

/// A field with a rule of its own. It starts as a hole, or with the value that
/// grants least.
const fn field(
    name: &'static str,
    accepts: &'static str,
    start: &'static str,
    take: Take,
    rule: &'static str,
) -> Field {
    Field {
        name,
        accepts,
        start,
        take,
        rule,
        sealed: true,
        needs: "",
        details: "",
        example: "",
    }
}

/// `module.function` of the project, or `service.call`.
fn operation(name: &str) -> bool {
    name.split_once('.')
        .is_some_and(|(module, own)| valid_name(module) && service_name(own))
}

const NONE: &str = "none";

/// The calls that wait in the database until something sends them.
pub static QUEUE: Kind = Kind {
    folder: "queue",
    about: "the calls that a record asks for, one for each state",
    fields: &[
        field(
            "on",
            "field",
            "?",
            Take::One(service_name),
            "Name a field of the record whose type is a set of states.",
        )
        .told(
            "The field that says what a record waits for. A record waits for one call at a time.",
            "stage",
        ),
        field(
            "deadline_seconds",
            "1..2592000",
            "?",
            Take::Number,
            "After it a person takes over a delivery that nobody knows anything about.",
        )
        .told(
            "How long the lookup may ask about an unknown delivery before a person has to look.",
            "86400",
        ),
        field(
            "people",
            "State, .. | none",
            NONE,
            Take::Each(nominal),
            "Name states of the field in `on`. Every other one records an outcome, and only the queue writes it.",
        )
        .told(
            "The states that a person may write in a service with roles, with the one that asks for the call. Without roles every client is trusted, and it stays none.",
            "Draft, Pending",
        ),
    ],
    part: Part {
        fields: &[
            field(
                "send",
                "service.call",
                "?",
                Take::One(operation),
                "Name a call of a form in contracts/outbound.",
            )
            .told(
                "The call that a record in this state asks for. One decision sends it once at most.",
                "gateway.charge",
            ),
            field(
                "key",
                "input",
                "?",
                Take::One(service_name),
                "Name an input of the call that is a text.",
            )
            .told(
                "The input in which the host puts the key of the delivery. The provider sees by it that two requests are one.",
                "key",
            ),
            field("request", "module.function", "?", Take::One(operation), "It is a pure function of the project.").told(
                "The function that builds the request from the key and the record: (String, Payment) -> ChargeInput.",
                "adapter.charge",
            ),
            field("settle", "module.function", "?", Take::One(operation), "It is a pure function of the project.").told(
                "The function that says what the record is after the outcome: (Payment, Outcome(Charge, Problem)) -> Payment.",
                "adapter.charged",
            ),
            field(
                "lookup",
                "service.call | none",
                NONE,
                Take::One(operation),
                "Name a call with GET, which changes nothing.",
            )
            .told(
                "A call that asks the provider about a delivery of which nobody knows the outcome. Each pass makes it until there is an answer.",
                "gateway.search",
            ),
            field("lookup_key", "input | none", NONE, Take::One(service_name), "Name an input of the lookup that is a text.").told(
                "The input of the lookup in which the host puts the key of the delivery.",
                "delivery",
            ),
            field("lookup_request", "module.function | none", NONE, Take::One(operation), "It is a pure function of the project.").told(
                "The function that builds the request of the lookup.",
                "adapter.search",
            ),
            field("lookup_settle", "module.function | none", NONE, Take::One(operation), "It is a pure function of the project.").told(
                "The function that says what the record is after the answer to the lookup.",
                "adapter.found",
            ),
        ],
        named: nominal,
        word: "state",
        example: "Pending.send",
    },
    fits: |sheet| {
        let mut found = Vec::new();
        for state in sheet.parts() {
            let own = |field: &str| sheet.get(&format!("{state}.{field}"));
            let asks = own("lookup") != Some(NONE);
            for field in ["lookup_key", "lookup_request", "lookup_settle"] {
                if asks != (own(field) != Some(NONE)) {
                    let name = format!("{state}.{field}");
                    let why = format!("Give lookup, lookup_key, lookup_request and lookup_settle together, or none of them. {state}.lookup is {}.", own("lookup").unwrap_or("open"));
                    found.push(problem("U003", 0, &name, why));
                }
            }
        }
        found
    },
    ..PLAIN
};

const SERVICE: &[Field] = &[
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
        "Name the environment variable that holds a bearer credential, in uppercase and outside AIV_, ERL_, LD_ and DYLD_. Never write the credential.",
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
        "Use lowercase header names, at most 16. The host owns framing, cookies and authorization.",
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

const CALL: &[Field] = &[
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
    // One call for one decision is what holds without a word, and nothing grants
    // less. So this one starts with a value.
    Field {
        start: "1",
        ..sealed(
            "sequence",
            "1..1000",
            "It is how often one decision may lead to this call through the queue.",
        )
    }
    .told(
        "Only the delivery queue of [dispatch] reads it. An answer can ask for the next call, as for the next page of a list, until one decision has led to this many. After that the program reads outbound.Unsent(Exhausted).",
        "5",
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
const TYPES: &[Field] = &[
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

/// A name of a destination or of a call.
pub fn plain(name: &str) -> bool {
    name.len() <= 48 && service_name(name)
}

/// The name of a type or a constructor.
pub fn nominal(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The text of a constructor if nobody says another one.
pub fn text_of(constructor: &str) -> String {
    let mut text = String::new();
    for c in constructor.chars() {
        if c.is_ascii_uppercase() && !text.is_empty() {
            text.push('_');
        }
        text.push(c.to_ascii_lowercase());
    }
    text
}

/// The name of a field of a type, or of one of its constructors: Charge.order,
/// Status.Failed, Datum.Quantity.amount, or Datum.by for the text that chooses.
fn titled(name: &str) -> Option<usize> {
    let parts: Vec<_> = name.split('.').collect();
    let constructor = |name: &str| nominal(name) && name.len() <= 64;
    let field = |name: &str| service_name(name) && name != "by";
    let known = match parts[..] {
        [ty, own] => type_name(ty) && (constructor(own) || field(own) || own == "by"),
        [ty, case, own] => type_name(ty) && constructor(case) && field(own),
        _ => false,
    };
    let last = parts.last().copied().unwrap_or("");
    known.then_some(match last {
        "by" => 2,
        last => usize::from(nominal(last)),
    })
}

/// A field has its own name with the provider, and a constructor is there in
/// lowercase. Nothing says which text chooses.
fn said(name: &str) -> Option<String> {
    let last = name.rsplit('.').next().unwrap_or("");
    match last {
        "by" => None,
        last if nominal(last) => Some(text_of(last)),
        last => Some(last.into()),
    }
}

/// Where a value travels. Only an input of a call uses a header or the path.
/// Only a reply has an object whose keys are data. There a field reads the key
/// of an entry, or the whole value beside it.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Body(Option<String>),
    Header(String),
    Path,
    Key,
    Value,
}

/// A place as an author gives it.
pub fn placed(text: &str) -> Option<Place> {
    match text {
        "{key}" => Some(Place::Key),
        "{value}" => Some(Place::Value),
        text => match text.strip_prefix("header ") {
            Some(header) => header_name(header).then(|| Place::Header(header.into())),
            None => body_place(text)
                .is_some()
                .then(|| Place::Body(Some(text.into()))),
        },
    }
}

/// Nobody has given a value for this name.
pub fn still_open(name: &str, field: &Field) -> Problem {
    let why = format!("Still open. It takes {}", field.takes());
    problem("U001", 0, name, why)
}

/// A field of a definition and the value that somebody gave it.
pub struct Slot<'a> {
    /// As a reader names it: host, or charge.path.
    pub name: String,
    pub field: &'static Field,
    /// Nobody has given it yet.
    pub value: Option<&'a str>,
}

impl<'a> Slot<'a> {
    fn text(&self) -> &'a str {
        self.value.unwrap_or("none")
    }

    pub fn wrong(&self, why: impl Into<Message>) -> Problem {
        problem("U003", 0, &self.name, why)
    }

    pub fn open(&self) -> Problem {
        still_open(&self.name, self.field)
    }

    /// A word that stands for no entry or for every one.
    fn word(&self) -> bool {
        let known = |word: &str| self.field.accepts.split(" | ").any(|own| own == word);
        matches!(self.value, Some(word @ ("none" | "any")) if known(word))
    }

    fn check(&self) -> Res<()> {
        let good = |good: bool| good.then_some(()).ok_or_else(|| self.refuse());
        let each = |good: Good| {
            let mut items = self.items()?;
            if let Some((_, n)) = items.iter().zip(1..).find(|(item, _)| !good(item)) {
                return Err(self.wrong(format!("Item {n}. {}", self.rule())));
            }
            items.sort_unstable();
            match items.windows(2).any(|two| two[0] == two[1]) {
                true => Err(self.wrong("List each entry once.")),
                false => Ok(()),
            }
        };
        match self.field.take {
            Take::Outbound => self.outbound(),
            _ if self.word() => Ok(()),
            Take::Word => self.choice().map(|_| ()),
            Take::Number => self.number::<u32>().map(|_| ()),
            Take::One(one) => good(one(self.text())),
            Take::Each(one) => each(one),
            Take::Pairs(name, own) => {
                let mut names = BTreeSet::new();
                for (item, n) in self.items()?.iter().zip(1..) {
                    let pair = item.split_once(' ');
                    let Some((first, _)) = pair.filter(|(a, b)| name(a) && own(b)) else {
                        return Err(self.wrong(format!("Item {n}. {}", self.rule())));
                    };
                    if !names.insert(first) {
                        return Err(self.wrong(format!("Name {first} once.")));
                    }
                }
                Ok(())
            }
            Take::Text => good(!self.text().contains('"') && self.text().len() <= 400),
        }
    }

    /// What the field takes and why, without its value.
    fn rule(&self) -> String {
        let Field { name, rule, .. } = self.field;
        format!("{name} takes {}. {rule}", self.field.accepts)
    }

    /// One value by the rule of its field. A refusal points at the item and the
    /// character. It shows one character at most, and none of a credential.
    fn outbound(&self) -> Res<()> {
        let odd =
            |text: &str, good: fn(char) -> bool| text.chars().zip(1..).find(|(c, _)| !good(*c));
        let name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let rule = self.field.rule;
        let value = self.text();
        let good = |good: bool| good.then_some(()).ok_or_else(|| self.refuse());
        // For a type it is a word of the provider like any other.
        let word = matches!(self.field.name, "place" | "text" | "by");
        if value == "none" && !word && !self.field.accepts.ends_with(" | none") {
            return Err(self.refuse());
        }
        match self.field.name {
            "host" => {
                if let Some((c, at)) = odd(value, |c| {
                    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.')
                }) {
                    return Err(self.wrong(format!("Character {at} is {c:?}. {rule}")));
                }
                good(dns_name(value))
            }
            "secret_env" if value != "none" => {
                if let Some((_, at)) = odd(value, |c| {
                    c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'
                }) {
                    return Err(self.wrong(format!(
                        "Character {at} is no uppercase letter, digit or _. {rule}"
                    )));
                }
                good(crate::secret_name(value))
            }
            "path" => match path_fault(value) {
                Some((at, why)) => Err(self.wrong(format!("Character {at}{why}"))),
                None => Ok(()),
            },
            "port" | "timeout_ms" | "max_bytes" | "sequence" => self.number::<u32>().map(|_| ()),
            "accept" | "refuse" => {
                let all = self.numbers::<u16>()?;
                let once = all.iter().collect::<BTreeSet<_>>().len() == all.len();
                once.then_some(())
                    .ok_or_else(|| self.wrong("List each status once."))
            }
            "method" | "test_loopback" | "body" => self.choice().map(|_| ()),
            // The application already builds this record by name.
            "inputs" if value != "none" => {
                let record = input_type(self.name.split('.').next().unwrap_or(""));
                (value == record).then_some(()).ok_or_else(|| {
                    self.wrong(format!(
                        "The application builds the inputs of this call as {record}. Write {record}, or none for a call without inputs."
                    ))
                })
            }
            // Nobody has to have declared it yet, so only the name can be wrong.
            "reply" | "error" if value != "none" => good(type_name(value)),
            "text" => good(text_name(value)),
            "by" => good(body_place(value).is_some()),
            "place" => good(placed(value).is_some()),
            "fixed" | "keep" => {
                let fixed = self.field.name == "fixed";
                for (item, n) in self.items()?.iter().zip(1..) {
                    let header = item.split(' ').next().unwrap_or("");
                    if let Some((c, at)) = odd(header, name) {
                        return Err(
                            self.wrong(format!("Item {n}, character {at} is {c:?}. {rule}"))
                        );
                    }
                    let host = match fixed {
                        true => !request_header(header),
                        false => !kept_headers(&[header.to_owned()]),
                    };
                    if host {
                        return Err(self.wrong(format!("Item {n}. {rule}")));
                    }
                }
                good(match fixed {
                    true => fixed_headers(&self.texts()?),
                    false => {
                        let kept: Vec<_> = self.stated()?.into_iter().map(str::to_owned).collect();
                        kept_headers(&kept)
                    }
                })
            }
            _ => Ok(()),
        }
    }

    /// Never repeat the value: a pasted credential must not reach a log.
    pub fn refuse(&self) -> Problem {
        self.wrong(format!("This value is not accepted. {}", self.rule()))
    }

    pub fn optional(&self) -> Option<String> {
        self.value.filter(|text| *text != "none").map(str::to_owned)
    }

    /// One of the literal alternatives that the definition prints.
    fn choice(&self) -> Res<&'a str> {
        let value = self.text();
        self.field
            .accepts
            .split(" | ")
            .any(|option| option == value)
            .then_some(value)
            .ok_or_else(|| self.refuse())
    }

    pub fn items(&self) -> Res<Vec<&'a str>> {
        if self.text() == "none" {
            return Ok(Vec::new());
        }
        split(self.text(), ',')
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
        if self.text().contains(' ') {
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
