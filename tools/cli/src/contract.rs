//! Contract files. Each kind of contract has a definition that the Kit owns:
//! its fields, their order and what each accepts. A file in contracts/ is
//! content for one definition, so only values change. A file lowers to the
//! manifest table of its kind, which keeps one checker and one host plan.
use crate::{Diagnostic, MANIFEST, infra::identifier};
use aiv_core::strings::to_snake_case;
use aiv_transition::{Call, Destination, pascal};
use std::{collections::BTreeMap, fs, io::Write, path::Path};

pub const DIR: &str = "contracts";
pub const EXT: &str = "contract";
const HEADER: &str = "contract outbound";
const UNNAMED: &str = "this line";

/// One field of a definition. `accepts` is printed in every file and compared
/// verbatim, so the file itself says what to write. `start` is what the Kit
/// writes: a hole when a value is required, else the default or `none`.
/// A field without `start` is a section, and its entries follow indented.
struct Field {
    name: &'static str,
    accepts: &'static str,
    start: &'static str,
    rule: &'static str,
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
    }
}

const DESTINATION: &[Field] = &[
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
    field(
        "keep",
        "response-header, .. | none",
        "none",
        "Name up to 8 lowercase headers, each once. set-cookie is never kept.",
    ),
    field(
        "error",
        "RefusalType | none",
        "none",
        "Name a record declared under types. A call that lists refuse needs it.",
    ),
    field(
        "types",
        "type Name { Name(field: Type at body.path, ..) } | type Name { Value at \"text\" .. }",
        "",
        "A field takes String, Int, Bool, List(T), Result(T, Nil) or a type declared here. Write at only where the provider's place or text differs from the name. Keep constructors distinct and references acyclic.",
    ),
    field(
        "calls",
        "name(input: Type at body.path, ..) -> ReplyType",
        "",
        "Declare 1 to 32 calls with distinct lowercase names.",
    ),
];

const CALL: &[Field] = &[
    field("method", "GET | POST | PUT | PATCH | DELETE", "?", ""),
    field(
        "path",
        "/segment/{input}?name={input}",
        "?",
        "Write an absolute path. {input} fills a whole segment or query value with a String input.",
    ),
    field(
        "headers",
        "request-header input, .. | none",
        "none",
        "Name a String input for each header. The host owns framing, cookies and authorization.",
    ),
    field("accept", "200..299, ..", "200", "List each status once."),
    field(
        "refuse",
        "400..599, .. | none",
        "none",
        "List each status once. A refusal carries the record named by error.",
    ),
];

const REQUEST: &str = "The request is not accepted. An input takes String, Int, Bool or a closed set, and the reply is a record declared under types. Place each input once: a String in {input} of the path or in headers, the rest in the body of a POST, PUT or PATCH. A header is either fixed or an input.";

struct Problem {
    code: &'static str,
    line: usize,
    field: String,
    why: String,
}

type Res<T> = Result<T, Problem>;

fn problem(code: &'static str, line: usize, field: &str, why: impl Into<String>) -> Problem {
    Problem {
        code,
        line,
        field: field.into(),
        why: why.into(),
    }
}

/// One line and the lines indented under it.
struct Row<'a> {
    line: usize,
    text: &'a str,
    rows: Vec<Row<'a>>,
}

/// The first word of a line when it can be a name. Anything else may be a
/// pasted value, which a diagnostic never repeats.
fn label(text: &str) -> &str {
    let word = text.split([':', ' ', '=', '(']).next().unwrap_or("");
    if identifier(word) { word } else { UNNAMED }
}

impl Row<'_> {
    fn name(&self) -> &str {
        label(self.text)
    }

    fn last(&self) -> usize {
        self.rows.last().map_or(self.line, Row::last)
    }
}

/// Nest the lines after the header by two spaces a level. No comment exists:
/// every line is either the definition's or a value.
fn rows(source: &str) -> Res<Vec<Row<'_>>> {
    let mut top: Vec<Row> = Vec::new();
    for (i, raw) in source.lines().enumerate().skip(1) {
        let text = raw.trim_start_matches(' ');
        if text.is_empty() {
            continue;
        }
        let bad = |why: &str| problem("U002", i + 1, label(text), why);
        let indent = raw.len() - text.len();
        if !raw.bytes().all(|b| b.is_ascii_graphic() || b == b' ') || raw.ends_with(' ') {
            return Err(bad("Use printable ASCII and no trailing space."));
        }
        if indent % 2 != 0 || indent > 4 {
            return Err(bad(
                "Indent an entry by two spaces and the fields of a call by four.",
            ));
        }
        let mut level = &mut top;
        for _ in 0..indent / 2 {
            level = &mut level
                .last_mut()
                .ok_or_else(|| bad("This line is indented under nothing."))?
                .rows;
        }
        level.push(Row {
            line: i + 1,
            text,
            rows: Vec::new(),
        });
    }
    Ok(top)
}

fn written(field: &Field) -> String {
    if field.start.is_empty() {
        format!("{}: {}", field.name, field.accepts)
    } else {
        format!("{}: {} = VALUE", field.name, field.accepts)
    }
}

/// Require exactly the fields of the definition, in its order.
fn align(rows: &[Row], fields: &[Field], owner: &str, end: usize) -> Res<()> {
    let names: Vec<_> = rows.iter().map(Row::name).collect();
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
                "{name} is not a field of {owner}. The field on this line is {}. Names belong to the definition. Only the value changes.",
                e.name
            ),
            _ => format!(
                "{name} is not a field of {owner}. Remove this line. The fields are {list}."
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

/// Split at separators outside quotes and parentheses. None when unbalanced
/// or when a piece is empty.
fn split(text: &str, separator: char) -> Option<Vec<&str>> {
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
    if text.trim().is_empty() {
        pieces.clear();
    }
    (!quoted && depth == 0 && pieces.iter().all(|p| !p.is_empty())).then_some(pieces)
}

/// A checked line of a definition and the value that the author gave it.
struct Slot<'a, 'r> {
    row: &'r Row<'a>,
    field: &'static Field,
    value: &'a str,
}

impl<'a, 'r> Slot<'a, 'r> {
    fn new(row: &'r Row<'a>, field: &'static Field) -> Res<Self> {
        let name = field.name;
        let altered = || {
            problem(
                "U002",
                row.line,
                name,
                format!(
                    "The text before the value belongs to the definition. Write this line as: {}",
                    written(field)
                ),
            )
        };
        let rest = row
            .text
            .strip_prefix(name)
            .and_then(|t| t.strip_prefix(": "))
            .and_then(|t| t.strip_prefix(field.accepts))
            .ok_or_else(altered)?;
        let slot = |value| Self { row, field, value };
        if field.start.is_empty() {
            return rest.is_empty().then(|| slot("")).ok_or_else(altered);
        }
        if let Some(extra) = row.rows.first() {
            return Err(problem(
                "U002",
                extra.line,
                extra.name(),
                format!("{name} takes one value on its own line. Remove this line."),
            ));
        }
        let value = rest.strip_prefix(" = ").ok_or_else(altered)?;
        match value {
            "?" => Err(problem(
                "U001",
                row.line,
                name,
                format!(
                    "{name} is still a hole. Replace ? with {}. {}",
                    field.accepts, field.rule
                ),
            )),
            "none" if field.start != "none" => Err(slot(value).refuse()),
            _ => Ok(slot(value)),
        }
    }

    /// Never repeat the value: a pasted credential must not reach a log.
    fn refuse(&self) -> Problem {
        let Field {
            name,
            accepts,
            rule,
            ..
        } = self.field;
        problem(
            "U003",
            self.row.line,
            name,
            format!("This value is not accepted. {name} takes {accepts}. {rule}"),
        )
    }

    fn empty(&self) -> bool {
        self.value == "none"
    }

    fn word(&self) -> Res<String> {
        (!self.value.is_empty() && !self.value.contains([' ', '"']))
            .then(|| self.value.to_owned())
            .ok_or_else(|| self.refuse())
    }

    fn optional(&self) -> Res<Option<String>> {
        (!self.empty()).then(|| self.word()).transpose()
    }

    /// One of the literal alternatives that the definition prints.
    fn choice(&self) -> Res<&'a str> {
        self.field
            .accepts
            .split(" | ")
            .any(|option| option == self.value)
            .then_some(self.value)
            .ok_or_else(|| self.refuse())
    }

    fn items(&self) -> Res<Vec<&'a str>> {
        if self.empty() {
            return Ok(Vec::new());
        }
        split(self.value, ',')
            .filter(|items| !items.is_empty())
            .ok_or_else(|| self.refuse())
    }

    /// Whole numbers inside the range that the definition prints.
    fn numbers<T: TryFrom<u32>>(&self) -> Res<Vec<T>> {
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

    fn number<T: TryFrom<u32>>(&self) -> Res<T> {
        let mut found = self.numbers()?;
        match found.pop() {
            Some(n) if found.is_empty() => Ok(n),
            _ => Err(self.refuse()),
        }
    }

    /// `name word` or `name "text"` pairs.
    fn pairs(&self, quoted: bool) -> Res<BTreeMap<String, String>> {
        let mut pairs = BTreeMap::new();
        for item in self.items()? {
            let pair = item.split_once(' ').and_then(|(name, value)| {
                let value = if quoted {
                    value.strip_prefix('"')?.strip_suffix('"')?
                } else {
                    value
                };
                (!value.contains('"') && (quoted || !value.contains(' '))).then_some((name, value))
            });
            let (name, value) = pair.ok_or_else(|| self.refuse())?;
            if pairs.insert(name.to_owned(), value.to_owned()).is_some() {
                return Err(self.refuse());
            }
        }
        Ok(pairs)
    }
}

/// The manifest's text for an Aiv type and the innermost name it refers to.
/// Aiv writes an optional value as Result(T, Nil). The manifest writes T?.
fn kind(text: &str) -> Option<(String, &str)> {
    let optional = text
        .strip_prefix("Result(")
        .and_then(|t| t.strip_suffix(", Nil)"));
    let inner = optional.unwrap_or(text);
    let mut base = inner;
    while let Some(item) = base.strip_prefix("List(").and_then(|t| t.strip_suffix(')')) {
        base = item;
    }
    (base.starts_with(|c: char| c.is_ascii_uppercase())
        && base.bytes().all(|b| b.is_ascii_alphanumeric()))
    .then(|| (format!("{inner}{}", optional.map_or("", |_| "?")), base))
}

/// `name: Type` or `name: Type at outer.inner`, as the manifest's row.
fn member(text: &str) -> Option<(String, &str)> {
    let (name, rest) = text.split_once(": ")?;
    let (written, place) = match rest.split_once(" at ") {
        Some((written, place)) => (written, Some(place)),
        None => (rest, None),
    };
    let (kind, base) = kind(written)?;
    let valid = |word: &str| !word.is_empty() && !word.contains([' ', '"', '@', ':']);
    (valid(name) && place.is_none_or(valid)).then(|| {
        (
            match place {
                Some(place) => format!("{name}:{kind}@{place}"),
                None => format!("{name}:{kind}"),
            },
            base,
        )
    })
}

/// A record or a closed set, with the type names that a record refers to.
fn declared<'a>(row: &Row<'a>, types: &Field) -> Res<(&'a str, Vec<String>, Vec<&'a str>)> {
    if row.text == "?" {
        return Err(problem(
            "U001",
            row.line,
            types.name,
            format!(
                "types still has a hole. Replace ? with the records and closed sets of the provider, one a line: {}. {}",
                types.accepts, types.rule
            ),
        ));
    }
    let bad = |name: &str| {
        problem(
            "U003",
            row.line,
            name,
            format!(
                "This type is not accepted. Write {}. A record has one constructor, named as its type. {}",
                types.accepts, types.rule
            ),
        )
    };
    let (name, body) = row
        .text
        .strip_prefix("type ")
        .and_then(|t| t.split_once(" { "))
        .and_then(|(name, body)| Some((name, body.strip_suffix(" }")?)))
        .ok_or_else(|| bad(types.name))?;
    if let Some(fields) = body
        .strip_prefix(name)
        .and_then(|b| b.strip_prefix('('))
        .and_then(|b| b.strip_suffix(')'))
    {
        let fields = split(fields, ',').ok_or_else(|| bad(name))?;
        let fields: Vec<_> = fields
            .into_iter()
            .map(|field| member(field).ok_or_else(|| bad(name)))
            .collect::<Res<_>>()?;
        let (rows, bases) = fields.into_iter().unzip();
        return Ok((name, rows, bases));
    }
    if body.contains(['(', ':']) {
        return Err(bad(name));
    }
    let mut values = Vec::new();
    let mut words = body.split(' ').peekable();
    while let Some(constructor) = words.next() {
        let text = if words.next_if_eq(&"at").is_some() {
            words
                .next()
                .and_then(|text| text.strip_prefix('"')?.strip_suffix('"'))
                .ok_or_else(|| bad(name))?
                .to_owned()
        } else {
            to_snake_case(constructor).to_string()
        };
        // shortcut: the host still derives a constructor from the provider's
        // text. Lift this when the plan carries both names.
        if pascal(&text) != constructor {
            return Err(problem(
                "U003",
                row.line,
                name,
                format!(
                    "{constructor} does not follow from its text. The host names a value after the provider's text in PascalCase, here {}. Write that constructor, or correct the text after at.",
                    pascal(&text)
                ),
            ));
        }
        values.push(text);
    }
    Ok((name, values, Vec::new()))
}

/// Lower one outbound contract to the destination that the manifest declares.
fn outbound(source: &str) -> Res<Destination> {
    let top = rows(source)?;
    let end = source.lines().count() + 1;
    align(&top, DESTINATION, "an outbound contract", end)?;
    let slots = top
        .iter()
        .zip(DESTINATION)
        .map(|(row, field)| Slot::new(row, field))
        .collect::<Res<Vec<_>>>()?;
    let [
        host,
        port,
        timeout,
        max,
        secret,
        loopback,
        body,
        fixed,
        keep,
        error,
        types,
        calls,
    ] = &slots[..]
    else {
        unreachable!("aligned with the definition")
    };
    let mut d = Destination {
        host: host.word()?,
        port: port.number()?,
        timeout_ms: timeout.number()?,
        max_bytes: max.number()?,
        secret_env: secret
            .optional()?
            .map(|env| {
                crate::outbound::secret_name(&env)
                    .then_some(env)
                    .ok_or_else(|| secret.refuse())
            })
            .transpose()?,
        test_loopback: loopback.choice()? == "true",
        body: body.choice()?.into(),
        fixed: fixed.pairs(true)?,
        keep: keep.items()?.into_iter().map(Into::into).collect(),
        error: error.optional()?,
        types: BTreeMap::new(),
        calls: BTreeMap::new(),
    };
    let mut references = Vec::new();
    for row in &types.row.rows {
        let (name, rows, bases) = declared(row, types.field)?;
        if d.types.insert(name.into(), rows).is_some() {
            return Err(problem(
                "U003",
                row.line,
                name,
                format!("{name} is declared twice. Keep one declaration."),
            ));
        }
        references.extend(bases.into_iter().map(|base| (row.line, name, base)));
    }
    for (line, name, base) in references {
        if !matches!(base, "String" | "Int" | "Bool") && !d.types.contains_key(base) {
            return Err(problem(
                "U003",
                line,
                name,
                format!(
                    "{name} refers to {base}, which this contract does not declare. {}",
                    types.field.rule
                ),
            ));
        }
    }
    // Where the manifest's checker finds a fault, by its key.
    let mut places = BTreeMap::new();
    for row in &calls.row.rows {
        let name = row.name();
        if row.text.contains('?') {
            return Err(problem(
                "U001",
                row.line,
                if name == UNNAMED {
                    calls.field.name
                } else {
                    name
                },
                format!(
                    "This call still has a hole. Replace each ? and write the call as {}.",
                    calls.field.accepts
                ),
            ));
        }
        let bad = || {
            problem(
                "U003",
                row.line,
                name,
                format!("This call is not accepted. Write {}.", calls.field.accepts),
            )
        };
        let (head, reply) = row.text.rsplit_once(") -> ").ok_or_else(bad)?;
        let inputs = head
            .strip_prefix(name)
            .and_then(|t| t.strip_prefix('('))
            .and_then(|inputs| split(inputs, ','))
            .ok_or_else(bad)?;
        let inputs = inputs
            .into_iter()
            .map(|input| member(input).map(|(row, _)| row).ok_or_else(bad))
            .collect::<Res<_>>()?;
        align(&row.rows, CALL, "a call", row.last() + 1)?;
        let slots = row
            .rows
            .iter()
            .zip(CALL)
            .map(|(row, field)| Slot::new(row, field))
            .collect::<Res<Vec<_>>>()?;
        let [method, path, headers, accept, refuse] = &slots[..] else {
            unreachable!("aligned with the definition")
        };
        let call = Call {
            method: method.choice()?.into(),
            path: path.word()?,
            headers: headers.pairs(false)?,
            inputs,
            reply: reply.into(),
            accept: accept.numbers()?,
            refuse: refuse.numbers()?,
        };
        if d.calls.insert(name.into(), call).is_some() {
            return Err(problem(
                "U003",
                row.line,
                name,
                format!("{name} is declared twice. Keep one call of each name."),
            ));
        }
        places.insert(
            format!("calls.{name}"),
            (row.line, name, REQUEST.to_owned()),
        );
        places.insert(
            format!("calls.{name}.accept"),
            (
                accept.row.line,
                name,
                format!(
                    "The statuses are not accepted. accept takes {} and refuse takes {}, each status once. A call that lists refuse needs error.",
                    accept.field.accepts, refuse.field.accepts
                ),
            ),
        );
    }
    // The manifest's advice is written for TOML. Say it in the contract's terms.
    match d.fault() {
        None => Ok(d),
        Some((key, _)) => Err(match places.get(&key) {
            Some((line, name, why)) => problem("U003", *line, name, why.clone()),
            None => slots
                .iter()
                .find(|slot| slot.field.name == key)
                .expect("a key of the definition")
                .refuse(),
        }),
    }
}

/// The manifest of a project: aiv.toml, then one table for each contract file.
/// A project without contracts/ keeps its manifest byte for byte.
pub fn compose(root: &Path, mut config: String) -> Result<String, Diagnostic> {
    let dir = root.join(DIR);
    if dir.is_symlink() || (dir.exists() && !dir.is_dir()) {
        return Err(Diagnostic::project(
            "U000",
            "Expected a regular contracts/ directory.",
        ));
    }
    if !dir.try_exists()? {
        return Ok(config);
    }
    let mut files = BTreeMap::new();
    for child in fs::read_dir(dir)? {
        let entry = child?;
        let file = entry.file_name().to_string_lossy().to_string();
        let regular = entry.file_type()?.is_file();
        if file == ".DS_Store" && regular {
            continue;
        }
        let name = file
            .strip_suffix(EXT)
            .and_then(|name| name.strip_suffix('.'))
            .filter(|name| regular && identifier(name))
            .ok_or_else(|| {
                Diagnostic::project(
                    "U000",
                    format!(
                        "Only regular files named with one lowercase identifier and .{EXT} are allowed in {DIR}/ · {DIR}/{file}"
                    ),
                )
            })?;
        let text = fs::read_to_string(entry.path())
            .map_err(|e| Diagnostic::project("U000", format!("{DIR}/{file} · {e}")))?;
        files.insert(name.to_owned(), text);
    }
    let declared = config.parse::<toml::Table>().ok();
    let mut destinations = BTreeMap::new();
    for (name, text) in &files {
        let place = format!("{DIR}/{name}.{EXT}");
        if text.lines().next() != Some(HEADER) {
            return Err(Diagnostic::project(
                "U000",
                format!(
                    "{place} · line 1 · Start the file with its kind: {HEADER}. This Kit defines one kind of contract. Create a file with aivk contract outbound NAME."
                ),
            ));
        }
        if declared
            .as_ref()
            .and_then(|table| table.get("outbound")?.get(name))
            .is_some()
        {
            return Err(Diagnostic::project(
                "U000",
                format!("{place} · {MANIFEST} also declares [outbound.{name}]. Keep one of them."),
            ));
        }
        let destination = outbound(text).map_err(|p| {
            let mut found = Diagnostic::project(
                p.code,
                format!("{place} · line {} · {} · {}", p.line, p.field, p.why.trim()),
            );
            found.details = Some(Box::new(
                serde_json::json!({"file":place,"line":p.line,"field":p.field}),
            ));
            found
        })?;
        destinations.insert(name, destination);
    }
    if !destinations.is_empty() {
        let tables = toml::to_string(&BTreeMap::from([("outbound", destinations)]))
            .map_err(|e| Diagnostic::project("U000", format!("{DIR}/ · {e}")))?;
        config.push('\n');
        config.push_str(&tables);
    }
    Ok(config)
}

fn blank(calls: &[String]) -> String {
    let line = |out: &mut String, indent: &str, field: &Field| {
        let value = if field.start.is_empty() {
            String::new()
        } else {
            format!(" = {}", field.start)
        };
        *out += &format!("{indent}{}: {}{value}\n", field.name, field.accepts);
    };
    let mut out = format!("{HEADER}\n\n");
    for field in DESTINATION {
        line(&mut out, "", field);
        match field.name {
            "types" => out += "  ?\n",
            "calls" => {
                let unnamed = ["?".to_owned()];
                for call in if calls.is_empty() { &unnamed } else { calls } {
                    out += &format!("  {call}(?) -> ?\n");
                    for field in CALL {
                        line(&mut out, "    ", field);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Write the form of a new contract. Every field of the definition appears.
pub fn create(root: &Path, kind: &str, name: &str, calls: &[String]) -> Result<(), Diagnostic> {
    if kind != "outbound" {
        return Err(Diagnostic::project(
            "U000",
            "Unknown kind of contract. This Kit defines outbound.",
        ));
    }
    if !identifier(name) || !calls.iter().all(|call| identifier(call)) {
        return Err(Diagnostic::project(
            "U000",
            "Name the destination and each call with one lowercase identifier.",
        ));
    }
    // Another contract of the project may still have holes.
    if !root.join(MANIFEST).is_file() {
        return Err(Diagnostic::project(
            "A000",
            "Expected a regular aiv.toml file.",
        ));
    }
    let dir = root.join(DIR);
    fs::create_dir_all(&dir)?;
    let place = format!("{DIR}/{name}.{EXT}");
    fs::File::create_new(root.join(&place))
        .and_then(|mut file| file.write_all(blank(calls).as_bytes()))
        .map_err(|e| Diagnostic::project("IO02", format!("Could not create {place} · {e}")))?;
    println!("Created {place} · Replace each ? and run aivk check.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAYMENTS: &str = include_str!("../../../examples/payments/aiv.toml");
    const GATEWAY: &str = include_str!("../../../examples/gateway/contracts/gateway.contract");

    #[track_caller]
    fn refused(source: &str, code: &str, line: usize, field: &str) -> String {
        let found = outbound(source).err().expect("a refusal");
        assert_eq!(
            (found.code, found.line, found.field.as_str()),
            (code, line, field),
            "{}",
            found.why
        );
        found.why
    }

    #[track_caller]
    fn swap(from: &str, to: &str) -> String {
        let changed = GATEWAY.replacen(from, to, 1);
        assert_ne!(changed, GATEWAY, "{from}");
        changed
    }

    /// The same destination, so the same client, host plan and outcomes.
    #[test]
    fn a_contract_lowers_to_the_destination_of_the_manifest() {
        let manifest = aiv_transition::manifest(PAYMENTS).unwrap();
        let old = &manifest.outbound["gateway"];
        let new = outbound(GATEWAY).ok().expect("accepted");
        assert_eq!(
            serde_json::to_value(old).unwrap(),
            serde_json::to_value(&new).unwrap()
        );
        assert_eq!(
            crate::outbound::source("gateway", old),
            crate::outbound::source("gateway", &new)
        );
        let host = |d: &Destination| {
            crate::outbound::host(&BTreeMap::from([("gateway".to_owned(), d.clone())]))
        };
        assert_eq!(host(old), host(&new));
    }

    #[test]
    fn a_new_contract_is_a_form_with_a_hole_for_each_required_value() {
        let form = blank(&["charge".into()]);
        assert_eq!(form.lines().filter(|l| l.ends_with('?')).count(), 7);
        let why = refused(&form, "U001", 3, "host");
        assert!(why.contains("lowercase.dns.name"), "{why}");
        // Each hole is refused in turn, down to the shape that only the author knows.
        let form = form.replacen("?", "pay.example.test", 1);
        refused(&form, "U001", 5, "timeout_ms");
        let form = form
            .replacen("= ?", "= 1000", 1)
            .replacen("= ?", "= 4096", 1);
        refused(&form, "U001", 14, "types");
        let form = form.replacen("  ?", "  type Charge { Charge(id: String) }", 1);
        refused(&form, "U001", 16, "charge");
        let form = form.replacen("charge(?) -> ?", "charge(id: String) -> Charge", 1);
        refused(&form, "U001", 17, "method");
        let form = form.replacen("= ?", "= GET", 1);
        refused(&form, "U001", 18, "path");
        let form = form.replacen("= ?", "= /v1/charges/{id}", 1);
        assert!(!form.contains("= ?") && outbound(&form).is_ok());
        refused(&blank(&[]), "U001", 3, "host");
    }

    #[test]
    fn the_names_and_order_belong_to_the_definition() {
        let why = refused(&swap("host:", "hostname:"), "U002", 3, "hostname");
        assert!(why.contains("The field on this line is host"), "{why}");
        let extra = swap("port:", "retries: 0..5 = 3\nport:");
        let why = refused(&extra, "U002", 4, "retries");
        assert!(why.contains("Remove this line"), "{why}");
        let missing = swap("max_bytes: 1..1048576 = 16384\n", "");
        let why = refused(&missing, "U002", 6, "max_bytes");
        assert!(
            why.contains("Insert this line: max_bytes: 1..1048576 = VALUE"),
            "{why}"
        );
        let last = GATEWAY.rsplit_once("    refuse").unwrap().0;
        refused(last, "U002", 30, "refuse");
        let moved = swap(
            "port: 1..65535 = 8443\ntimeout_ms: 1..60000 = 3000\n",
            "timeout_ms: 1..60000 = 3000\nport: 1..65535 = 8443\n",
        );
        refused(&moved, "U002", 4, "timeout_ms");
        refused(
            &swap("body:", "port: 1..65535 = 1\nbody:"),
            "U002",
            9,
            "port",
        );
        // What a field accepts is the definition's text too.
        let why = refused(&swap("1..60000", "1..90000"), "U002", 5, "timeout_ms");
        assert!(why.contains("timeout_ms: 1..60000 = VALUE"), "{why}");
        // The fields of a call follow the same rule.
        refused(&swap("    method:", "    verb:"), "U002", 20, "verb");
        refused(
            &swap("    accept: 200..299, .. = 200\n", ""),
            "U002",
            23,
            "accept",
        );
    }

    #[test]
    fn a_refused_value_names_its_field_and_line_and_never_the_value() {
        for (from, to, line, field) in [
            ("= localhost", "= https://pay.example.test", 3, "host"),
            ("= 8443", "= 0", 4, "port"),
            ("= 3000", "= 60001", 5, "timeout_ms"),
            ("= 3000", "= none", 5, "timeout_ms"),
            ("= 16384", "= 16 384", 6, "max_bytes"),
            ("= GATEWAY_KEY", "= synthetic credential", 7, "secret_env"),
            ("= GATEWAY_KEY", "= AIV_DATABASE_URL", 7, "secret_env"),
            ("= GATEWAY_KEY", "= PATH", 7, "secret_env"),
            ("= true", "= yes", 8, "test_loopback"),
            ("= form", "= multipart", 9, "body"),
            ("\"2026-11-01\"", "2026-11-01", 10, "fixed"),
            ("gateway-version \"", "authorization \"", 10, "fixed"),
            ("= request-id", "= set-cookie", 11, "keep"),
            ("= ApiError", "= Status", 12, "error"),
            ("status: Status", "status: Missing", 15, "Charge"),
            (
                "amount: Int, currency",
                "amount: Float, currency",
                15,
                "Charge",
            ),
            (
                "Charge(id: String, status",
                "Payment(id: String, status",
                15,
                "Charge",
            ),
            (
                "Succeeded Failed",
                "Paid at \"succeeded\" Failed",
                14,
                "Status",
            ),
            ("{ Page(", "{ Status(", 16, "Page"),
            ("-> Charge", "-> Status", 19, "charge"),
            ("= POST", "= CONNECT", 20, "method"),
            ("= /v1/charges\n", "= v1/charges\n", 19, "charge"),
            (
                "idempotency-key key",
                "idempotency-key amount",
                19,
                "charge",
            ),
            ("= 400, 402", "= 400, 400", 23, "charge"),
            ("= 400, 402", "= 302", 24, "refuse"),
            (
                "search(delivery: String)",
                "search(delivery: List(String))",
                25,
                "search",
            ),
        ] {
            let why = refused(&swap(from, to), "U003", line, field);
            let pasted = ["synthetic", "https", "AIV_DATABASE_URL"];
            assert!(!pasted.iter().any(|value| why.contains(value)), "{why}");
        }
    }
}
