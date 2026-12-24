//! The definition of a form, which the Kit owns: the fields, their order and what
//! each accepts. The author gives values and nothing else. `judge` is the one
//! place that says whether a value is one, by the whole name that it is for. It
//! serves whoever gives a value and whoever reads one from a file.
use super::{Problem, Res, file::Sheet, problem, split, types};
use aiv_transition::{
    body_place, dns_name, fixed_headers, header_text, input_type, kept_headers, path_fault,
    request_header, rule, service_name, show::Message, text_name, type_name,
};
use std::collections::{BTreeMap, BTreeSet};

/// One field of a definition. A hole shows `accepts`, so a new file says what to
/// write. A filled line holds the value alone, and a refusal says the rest.
#[derive(Clone, Copy)]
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

    #[cfg(test)]
    pub fn rule(&self) -> &'static str {
        self.rule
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

/// A name of a destination or of a call.
pub fn plain(name: &str) -> bool {
    name.len() <= 48 && service_name(name)
}

/// The name of a field of a type, or of one of its constructors: Charge.order,
/// Status.Failed, Datum.Quantity.amount, or Datum.by for the text that chooses.
fn titled(name: &str) -> bool {
    let parts: Vec<_> = name.split('.').collect();
    let constructor = |name: &str| types::nominal(name) && name.len() <= 64;
    let field = |name: &str| service_name(name) && name != "by";
    match parts[..] {
        [ty, own] => type_name(ty) && (constructor(own) || field(own) || own == "by"),
        [ty, case, own] => type_name(ty) && constructor(case) && field(own),
        _ => false,
    }
}

/// The definition of a field by its whole name: host, charge.path, Charge.order.
/// The name alone says it, whatever a form or a file of types has.
pub fn about(name: &str) -> Option<&'static Field> {
    let find = |kind: &str, own: &str| fields(kind).iter().find(|field| field.name == own);
    let Some((owner, own)) = name.split_once('.') else {
        return find(super::OUTBOUND, name);
    };
    if plain(owner) {
        return find(super::CALL, own);
    }
    let last = name.rsplit('.').next().unwrap_or("");
    let kind = match last {
        "by" => 2,
        last => usize::from(types::nominal(last)),
    };
    titled(name).then(|| &fields("types")[kind])
}

/// What a name says if nobody gives a value for it: the field has it as its own
/// name, and a constructor in lowercase. Nothing says which text chooses.
pub fn usual(name: &str) -> Option<String> {
    let last = name.rsplit('.').next().unwrap_or("");
    match last {
        "by" => None,
        last if types::nominal(last) => Some(types::text_of(last)),
        last => Some(last.into()),
    }
}

pub fn fields(kind: &str) -> &'static [Field] {
    #[cfg(test)]
    if let Some(planted) = PLANTED.with(|planted| planted.borrow().get(kind).copied()) {
        return planted;
    }
    let found = KINDS.iter().find(|(name, _)| *name == kind);
    found.expect("a kind").1
}

#[cfg(test)]
thread_local! {
    /// Another definition than this Kit has, to ask what it does to a seal.
    static PLANTED: std::cell::RefCell<BTreeMap<String, &'static [Field]>> = const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// What `ask` answers under a changed definition of this kind.
#[cfg(test)]
pub fn plant<T>(kind: &str, change: impl Fn(&mut Vec<Field>), ask: impl Fn() -> T) -> T {
    let mut own = fields(kind).to_vec();
    change(&mut own);
    let own: &'static [Field] = Box::leak(own.into_boxed_slice());
    PLANTED.with(|planted| planted.borrow_mut().insert(kind.into(), own));
    let answer = ask();
    PLANTED.with(|planted| planted.borrow_mut().remove(kind));
    answer
}

/// The fields that nobody has to approve.
pub fn open_names(fields: &[Field]) -> String {
    let open = fields.iter().filter(|field| !field.sealed);
    open.map(|field| field.name).collect::<Vec<_>>().join(", ")
}

/// One value for a name of the form, in the spelling of the Kit. It is judged by
/// itself. `judge` in its own file says what does not go together.
pub fn judge(name: &str, value: &str) -> Res<String> {
    let Some(field) = about(name) else {
        return Err(unknown(name));
    };
    let slot = Slot {
        name: name.into(),
        field,
        value: Some(value),
    };
    // The items of a list lose every blank of Unicode, so a list could hide one.
    let ascii = value.bytes().all(|b| b.is_ascii_graphic() || b == b' ');
    if value.trim() != value || !ascii {
        return Err(slot.refuse());
    }
    slot.check()?;
    Ok(match field.accepts.contains(", ..") {
        true if value != "none" => slot.items()?.join(", "),
        _ => value.into(),
    })
}

fn unknown(name: &str) -> Problem {
    let names = |kind| {
        let names: Vec<_> = fields(kind).iter().map(|f| f.name).collect();
        names.join(", ")
    };
    let (owner, own) = name.split_once('.').unwrap_or(("", name));
    let why = if types::nominal(owner) {
        "There is no such name. A type has at most 64 letters and digits, and a field or a constructor of it follows, as Charge.order or Status.Failed.".into()
    } else if owner.is_empty() {
        format!(
            "There is no such field. The fields are {}. One of a call has its name in front, as charge.path.",
            names(super::OUTBOUND)
        )
    } else if plain(owner) && !own.contains('.') {
        format!(
            "There is no such field. The fields of a call are {}.",
            names(super::CALL)
        )
    } else {
        "This is no name for a call. It has at most 48 lowercase letters, digits and _, and is no word of the language.".into()
    };
    problem("U002", 0, name, why)
}

/// A field of a definition and the value that somebody gave it.
pub struct Slot<'a> {
    /// As a reader names it: host, or charge.path.
    pub name: String,
    pub field: &'static Field,
    /// Nobody has given it yet.
    pub value: Option<&'a str>,
}

/// The fields of a destination or of one of its calls, in the order of the
/// definition, each with its value.
pub fn slots<'a>(kind: &str, owner: &str, sheet: &'a Sheet) -> Vec<Slot<'a>> {
    let slot = |field: &'static Field| {
        let name = match owner {
            "" => field.name.into(),
            call => format!("{call}.{}", field.name),
        };
        let value = sheet.get(&name);
        Slot { name, field, value }
    };
    fields(kind).iter().map(slot).collect()
}

impl<'a> Slot<'a> {
    fn text(&self) -> &'a str {
        self.value.unwrap_or("none")
    }

    pub fn wrong(&self, why: impl Into<Message>) -> Problem {
        problem("U003", 0, &self.name, why)
    }

    pub fn open(&self) -> Problem {
        let why = format!("Still open. It takes {}", self.field.takes());
        problem("U001", 0, &self.name, why)
    }

    /// One value by the rule of its field. A refusal points at the item and the
    /// character. It shows one character at most, and none of a credential.
    fn check(&self) -> Res<()> {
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
                good(crate::outbound::secret_name(value))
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
            "place" => good(types::placed(value).is_some()),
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

    fn items(&self) -> Res<Vec<&'a str>> {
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
