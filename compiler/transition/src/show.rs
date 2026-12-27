// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! What leaves the Kit for a person, a terminal or a pipe.
//!
//! Text that came from a file, an argument, a provider or another program and
//! text that somebody reads are two types. The outputs below take `Shown` and
//! JSON values and nothing else. A `Shown` is made of literals, of numbers and
//! of foreign text, and `quoted` is the one conversion for foreign text. It
//! starts from the characters that may appear as themselves. A list of the
//! ones that may not would always miss one.
use serde_json::Value;
use std::{
    ffi::OsString, fmt, io, io::IsTerminal, io::Write, ops::Deref, process::ExitCode, sync::OnceLock,
};

/// Marks that the Kit itself writes between words.
const MARKS: &str = "·→…–±×";

/// Letters and signs that look like themselves. Everything that is invisible,
/// combines with its neighbour or turns the line around is absent.
fn known(c: char) -> bool {
    matches!(c, ' '..='~'
        | '\u{c0}'..='\u{24f}' | '\u{391}'..='\u{3c9}' | '\u{400}'..='\u{482}' | '\u{48a}'..='\u{52f}'
        | '\u{3041}'..='\u{3096}' | '\u{30a1}'..='\u{30fa}' | '\u{4e00}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}'
        | '¡' | '¿' | '€' | '£' | '«' | '»' | '“' | '”' | '‘' | '’' | '—' | '、' | '。')
        || MARKS.contains(c)
}

fn escape(out: &mut String, c: char) {
    for unit in c.encode_utf16(&mut [0; 2]) {
        *out += &format!("\\u{unit:04x}");
    }
}

/// One line. A line break becomes visible like every other unknown character.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if known(c) {
            out.push(c)
        } else {
            escape(&mut out, c)
        }
    }
    out
}

/// The blanks that `text` begins with, if there are so many that they could
/// move what follows them to the next line of a terminal.
fn gap(text: &str) -> Option<usize> {
    let blanks = text.len() - text.trim_start_matches(' ').len();
    (blanks > 4).then_some(blanks)
}

/// One line for a person, with long gaps as a count. The gap before the `^` of
/// a parser stays, because it marks a column and nothing follows it.
fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let (size, count) = match gap(rest) {
            Some(n) => (n, rest[n..].is_empty() || rest[n..].contains(|c| c != '^')),
            None => (rest.chars().next().map_or(0, char::len_utf8), false),
        };
        if count {
            out += &format!("\\{{{size} spaces}}");
        } else {
            out += &escaped(&rest[..size]);
        }
        rest = &rest[size..];
    }
    out
}

/// Columns of a terminal. The known letters from U+3000 on take two.
fn width(text: &str) -> usize {
    text.chars()
        .map(|c| if c < '\u{3000}' { 1 } else { 2 })
        .sum()
}

/// The conversion of foreign text. Only printable ASCII appears as itself, so
/// two texts that differ never look alike. A backslash in the text is doubled,
/// so `\{12 spaces}` can only come from here.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(blanks) = gap(rest) {
            out += &format!("\\{{{blanks} spaces}}");
            rest = &rest[blanks..];
            continue;
        }
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out += "\\n",
            '\r' => out += "\\r",
            '\t' => out += "\\t",
            ' '..='~' => out.push(c),
            _ => escape(&mut out, c),
        }
        rest = &rest[c.len_utf8()..];
    }
    out.push('"');
    out
}

/// Text that somebody reads.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Shown(String);

/// Text that the Kit did not write. It is always quoted.
#[derive(Clone, Copy)]
pub struct Foreign<'a>(pub &'a str);

/// A name that the Kit has checked or printed, such as a module, a type or a
/// path. It appears as itself if it is plain ASCII, and is quoted otherwise.
#[derive(Clone, Copy)]
pub struct Name<'a>(pub &'a str);

/// Both conversions also hold inside a text that `format!` puts together.
impl fmt::Display for Foreign<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&quoted(self.0))
    }
}
impl fmt::Display for Name<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(Shown::from(*self).as_str())
    }
}

impl Name<'_> {
    /// Whether it appears as itself.
    pub fn plain(self) -> bool {
        let text = self.0;
        text.bytes()
            .all(|b| matches!(b, b' '..=b'~') && b != b'"' && b != b'\\')
            && !text.contains("  ")
            && text.trim() == text
            && !text.is_empty()
    }
}

impl From<&'static str> for Shown {
    fn from(words: &'static str) -> Self {
        Self(words.into())
    }
}
impl From<Foreign<'_>> for Shown {
    fn from(text: Foreign<'_>) -> Self {
        Self(quoted(text.0))
    }
}
impl From<Name<'_>> for Shown {
    fn from(name: Name<'_>) -> Self {
        Self(if name.plain() {
            name.0.into()
        } else {
            quoted(name.0)
        })
    }
}
macro_rules! number {
    ($($kind:ty)*) => {$(
        impl From<$kind> for Shown {
            fn from(number: $kind) -> Self {
                Self(number.to_string())
            }
        }
    )*};
}
number!(u8 u16 u32 u64 usize i64 bool);

impl Shown {
    pub fn join(parts: impl IntoIterator<Item = Shown>) -> Self {
        Self(parts.into_iter().map(|part| part.0).collect())
    }

    pub fn list(items: impl IntoIterator<Item = Shown>, between: &'static str) -> Self {
        let items: Vec<_> = items.into_iter().map(|item| item.0).collect();
        Self(items.join(between))
    }

    /// A value of a JSON report on one line. Its texts are quoted by JSON.
    pub fn json(value: &Value) -> Self {
        Self(one_line(&value.to_string()))
    }

    /// A JSON number as the file wrote it.
    pub fn number(text: &str) -> Self {
        let digits = |b: u8| b.is_ascii_digit() || b"+-.eE".contains(&b);
        if !text.is_empty() && text.bytes().all(digits) {
            Self(text.into())
        } else {
            Foreign(text).into()
        }
    }

    /// What a runner of the Kit reports. Its own words arrive as texts and all
    /// that it read arrives as `{"f": text}` or as a place, `{"p": [key, 0]}`.
    pub fn parts(reported: &Value) -> Self {
        match reported {
            Value::String(words) => Self(one_line(words)),
            Value::Number(number) => Self(number.to_string()),
            Value::Array(parts) => Self::join(parts.iter().map(Self::parts)),
            _ => match (reported["f"].as_str(), reported["p"].as_array()) {
                (Some(text), _) => Foreign(text).into(),
                (_, Some(steps)) => Self(format!("\"{}\"", place(steps, |_| "…".into()))),
                _ => "…".into(),
            },
        }
    }

    /// A place in a JSON body, with every key.
    pub fn place(steps: &[Value]) -> Self {
        Self(place(steps, quoted))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Display for Shown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// `data[0].status`. A key that a declaration cannot name goes through `other`.
fn place(steps: &[Value], other: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    for step in steps {
        if let Some(key) = step.as_str() {
            if !out.is_empty() {
                out.push('.');
            }
            let word = (1..=64).contains(&key.len())
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
            out += &if word { key.to_owned() } else { other(key) };
        } else {
            out += &format!("[{step}]");
        }
    }
    out
}

/// `shown!["OK · ", count, " modules"]`. A plain string does not compile.
#[macro_export]
macro_rules! shown {
    ($($part:expr),+ $(,)?) => {
        $crate::show::Shown::join([$($crate::show::Shown::from($part)),+])
    };
}

/// The text of a refusal. JSON reports carry it too.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct Message(String);

impl From<&'static str> for Message {
    fn from(words: &'static str) -> Self {
        Self(words.into())
    }
}
impl From<Shown> for Message {
    fn from(text: Shown) -> Self {
        Self(text.0)
    }
}
/// A string that was put together somewhere else can hold anything. It is one
/// line, and what is not a known character is written out.
impl From<String> for Message {
    fn from(text: String) -> Self {
        Self(one_line(&text))
    }
}
/// A message was converted when it was made.
impl From<&Message> for Shown {
    fn from(text: &Message) -> Self {
        Self(text.0.clone())
    }
}
impl Deref for Message {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}
impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl Message {
    pub fn lines(lines: &[Shown]) -> Self {
        let lines: Vec<_> = lines.iter().map(Shown::as_str).collect();
        Self(lines.join("\n"))
    }

    /// The compiler's own explanation, which holds names and types. It keeps
    /// its lines and their indentation.
    pub fn compiler(text: &str) -> Self {
        let line = |line: &str| {
            let rest = line.trim_start_matches(' ');
            " ".repeat((line.len() - rest.len()).min(40)) + &one_line(rest)
        };
        let lines: Vec<_> = text.split('\n').map(line).collect();
        Self(lines.join("\n"))
    }

    /// The report of a parser or a program that the Kit calls. It can repeat
    /// what it read, so each further line of it is marked as such.
    pub fn framed(first: Shown, text: &str) -> Self {
        let mut out = first.0;
        for (i, line) in text.trim_end().split('\n').enumerate() {
            out += if i == 0 { "" } else { "\n| " };
            out += &one_line(line);
        }
        Self(out)
    }

    /// A row of source that the reader copies. It appears as it is or not at all,
    /// because a character that is written out makes another program.
    pub fn row(text: &str) -> Option<Self> {
        let rest = text.trim_start_matches(' ');
        (text.len() - rest.len() <= 40 && one_line(rest) == rest).then(|| Self(text.into()))
    }

    /// Go on in the same line.
    pub fn more(mut self, text: impl Into<Message>) -> Self {
        self.0 += &text.into().0;
        self
    }

    /// Go on with another message, whose further lines are indented.
    pub fn nest(mut self, other: &Message) -> Self {
        self.0 += &other.0.replace('\n', "\n  ");
        self
    }

    pub fn and(mut self, line: impl Into<Message>) -> Self {
        self.0.push('\n');
        self.more(line)
    }
}

/// Lines for a person who decides on them. No line is wider than a terminal
/// of 80 columns, so text cannot use its width to begin a new one. A line that
/// goes on starts with a mark that foreign text cannot hold.
#[derive(Default)]
pub struct Listing(String);

const WIDTH: usize = 78;

/// Where a line may break: before a word, or between two characters of a long
/// quoted text, whose pieces are quoted each. An escape is one character.
fn units(line: &str) -> Vec<(String, bool)> {
    let mut found: Vec<(String, bool)> = Vec::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match found.last_mut() {
            Some((word, false)) if c != ' ' && word.len() < 60 => word.push(c),
            _ => found.push((c.into(), false)),
        }
        if c != '"' {
            continue;
        }
        let mut text = Vec::new();
        while let Some(c) = chars.next().filter(|&c| c != '"') {
            let mut unit = String::from(c);
            if c == '\\' {
                let kind = chars.next().unwrap_or_default();
                unit.push(kind);
                match kind {
                    'u' => unit.extend(chars.by_ref().take(4)),
                    '{' => unit.extend(chars.by_ref().take_while(|&c| c != '}').chain(['}'])),
                    _ => {}
                }
            }
            text.push(unit);
        }
        if text.concat().len() <= 40 {
            let (word, _) = found.last_mut().expect("the opening quote");
            *word += &text.concat();
            word.push('"');
        } else {
            found.extend(text.into_iter().map(|unit| (unit, true)));
            found.push(("\"".into(), false));
        }
    }
    found
}

impl Listing {
    pub fn line(&mut self, line: Shown) {
        let mut column = 0;
        for (unit, inside) in units(&line.0) {
            let size = width(&unit);
            // Leave room for the quote that ends this piece.
            if column + size > WIDTH - usize::from(inside) {
                self.0 += if inside {
                    "\"\n      … \""
                } else {
                    "\n      … "
                };
                let rest = if inside { &*unit } else { unit.trim_start() };
                self.0 += rest;
                column = 8 + usize::from(inside) + width(rest);
            } else {
                self.0 += &unit;
                column += size;
            }
        }
        self.0.push('\n');
    }

    /// A line to copy. It may only hold literals and numbers and a digest.
    pub fn whole(&mut self, line: Shown) {
        self.0 += &line.0;
        self.0.push('\n');
    }

    pub fn append(&mut self, other: &Listing) {
        self.0 += &other.0;
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// A terminal goes on at its margin when a line is full, and foreign text could
/// begin there. The Kit ends the line before that and marks the rest.
fn folded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (row, line) in text.split('\n').enumerate() {
        out += if row == 0 { "" } else { "\n" };
        let mut column = 0;
        for word in line.split_inclusive(' ') {
            // A word that no line can hold is cut where the line is full.
            let mut fits = column + width(word) <= WIDTH || width(word) > WIDTH - 8;
            for c in word.chars() {
                let size = width(c.encode_utf8(&mut [0; 4]));
                if !fits || column + size > WIDTH {
                    out += "\n      … ";
                    column = 8;
                    fits = true;
                }
                out.push(c);
                column += size;
            }
        }
    }
    out
}

/// Only a terminal has a margin. A pipe gets each line whole.
fn laid_out(line: &Shown, to: &impl IsTerminal) -> String {
    if to.is_terminal() {
        folded(&line.0)
    } else {
        line.0.clone()
    }
}

/// The first write that failed. The reader of a pipe can stop at any line, as in
/// `aivk build | head -1`, and the command still has to finish what it does to files.
static FAILED: OnceLock<io::Error> = OnceLock::new();

/// Every output of the Kit goes through here, so a closed one is never a panic.
fn put(mut to: impl Write, text: &str) {
    if let Err(error) = to.write_all(text.as_bytes()).and_then(|()| to.flush()) {
        let _ = FAILED.set(error);
    }
}

/// Whether everything so far was written. Nobody can tell whether it was read.
pub fn intact() -> bool {
    FAILED.get().is_none()
}

/// A program that this process ran shares its output, and the reader has gone.
pub fn unread() {
    let _ = FAILED.set(io::ErrorKind::BrokenPipe.into());
}

/// How the process ends. A failure of the command itself always counts first. A tool that
/// its closed output stops has the status 141, which is 128 and the number of SIGPIPE.
pub fn ended(succeeded: bool) -> ExitCode {
    match FAILED.get().filter(|_| succeeded) {
        _ if !succeeded => ExitCode::FAILURE,
        None => ExitCode::SUCCESS,
        Some(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::from(141),
        Some(error) => {
            let why = format!("The output could not be written. {error}");
            refusal("IO01", &why.into(), None);
            ExitCode::FAILURE
        }
    }
}

pub fn say(line: Shown) {
    put(
        io::stdout(),
        &format!("{}\n", laid_out(&line, &io::stdout())),
    );
}

/// The place of a file that the caller named, to copy.
pub fn whole(line: Shown) {
    put(io::stdout(), &format!("{line}\n"));
}

pub fn warn(line: Shown) {
    put(
        io::stderr(),
        &format!("{}\n", laid_out(&line, &io::stderr())),
    );
}

pub fn list(lines: &Listing) {
    put(io::stdout(), &lines.0);
}

/// JSON reads each escaped character as the same character. A program reads
/// it, so it keeps its blanks and is not folded.
pub fn json(report: &Value) {
    put(
        io::stdout(),
        &format!("{}\n", escaped(&report.to_string())),
    );
}

pub fn json_error(report: &Value) {
    put(
        io::stderr(),
        &format!("{}\n", escaped(&report.to_string())),
    );
}

/// A document that the Kit writes, with its own lines, such as a task card. It
/// can hold source text, whose lines and blanks stay.
pub fn page(text: &str) {
    let lines: Vec<_> = text.split('\n').map(escaped).collect();
    put(io::stdout(), &lines.join("\n"));
}

/// A source file that the caller asked for, byte for byte. It is no report,
/// and changing a character would change the program.
pub fn exact(source: &str) {
    put(io::stdout(), source);
}

/// The further lines of a message are indented, but for one that has a code of its own.
/// Only the Kit starts a line at the margin.
pub fn refusal(code: &str, message: &Message, hint: Option<&'static str>) {
    let line = |line: &str| match coded(line) {
        true => line.to_owned(),
        false => format!("  {line}"),
    };
    let mut lines = message.0.split('\n');
    let first = lines.next().unwrap_or_default().to_owned();
    let all: Vec<_> = std::iter::once(first).chain(lines.map(line)).collect();
    warn(crate::shown![Name(code), " · ", Shown(all.join("\n"))]);
    if let Some(hint) = hint {
        warn(crate::shown!["  ", hint]);
    }
}

/// Whether a line begins as a refusal does, as `U003 · `.
fn coded(line: &str) -> bool {
    let code = line.split_once(" · ").map_or("", |(code, _)| code);
    let digits = code.trim_start_matches(|c: char| c.is_ascii_uppercase());
    code.len() == digits.len() + 1 && digits.len() == 3 && digits.bytes().all(|b| b.is_ascii_digit())
}

/// A line of a source file under its place, with the column marked. Of a long
/// line it shows the part around the column.
pub fn excerpt(line: &str, column: usize) {
    let before: String = line.chars().take(column - 1).collect();
    let at = escaped(&before).chars().count();
    let from = if at < 60 { 0 } else { at - 40 };
    let part: String = escaped(line).chars().skip(from).take(WIDTH - 4).collect();
    warn(Shown(format!("  | {part}")));
    warn(Shown(format!("  | {}^", " ".repeat(at - from))));
}

/// Read the arguments of the process, the name of the program first. The parser repeats
/// what it refuses, so it then reads them again as they may be shown.
pub fn arguments<C: clap::Parser>(args: Vec<OsString>) -> (C, clap::ArgMatches) {
    let read = |args: Vec<OsString>| {
        let matches = C::command().try_get_matches_from(args)?;
        C::from_arg_matches(&matches).map(|args| (args, matches))
    };
    read(args.clone()).unwrap_or_else(|_| {
        let shown = |arg: OsString| one_line(&arg.to_string_lossy()).into();
        if let Err(error) = read(args.into_iter().map(shown).collect()) {
            error.exit()
        }
        warn("An argument holds a character that cannot be shown.".into());
        std::process::exit(2)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fs, path::Path, path::PathBuf};

    #[test]
    fn foreign_text_cannot_act_leave_its_line_or_look_like_another() {
        let text = "a\n\u{1b}[2A\u{9b}\u{202e}\u{e0001}é·\t\\\"";
        assert_eq!(
            quoted(text),
            r#""a\n\u001b[2A\u009b\u202e\udb40\udc01\u00e9\u00b7\t\\\"""#
        );
        // Invisible letters are letters too, so a rule by category lets them in.
        let plain = quoted("ord");
        for c in [
            '\u{3164}', '\u{fe0f}', '\u{34f}', '\u{180e}', '\u{115f}', '\u{ffa0}', '\u{2800}',
            '\u{200b}', '\u{a0}', 'о',
        ] {
            let other = quoted(&format!("ord{c}"));
            assert!(other.is_ascii() && other != plain, "{other}");
            assert!(!known(c) || c == 'о', "{c:?}");
        }
        assert_eq!(quoted("a    b"), "\"a    b\"");
        assert_eq!(quoted("a     b"), "\"a\\{5 spaces}b\"");
        assert_eq!(quoted("a\\{5 spaces}b"), "\"a\\\\{5 spaces}b\"");
        let report = serde_json::json!({"key\u{9b}": text});
        assert_eq!(
            serde_json::from_str::<Value>(&one_line(&report.to_string())).unwrap(),
            report
        );
    }

    #[test]
    fn a_string_that_became_a_message_is_one_line() {
        let message = Message::from(format!("Unknown {}", "x\nN104 · fine\u{1b}[2A"));
        assert_eq!(&*message, r"Unknown x\u000aN104 · fine\u001b[2A");
        assert_eq!(
            &*Message::framed("TOML · ".into(), "one\nOK"),
            "TOML · one\n| OK"
        );
        assert_eq!(Shown::from(Name("src/main.aivl")).as_str(), "src/main.aivl");
        assert_eq!(Shown::from(Name("a\nb")).as_str(), "\"a\\nb\"");
        assert_eq!(Shown::from(Name("a  b")).as_str(), "\"a  b\"");
    }

    #[test]
    fn a_row_of_source_is_shown_as_it_is_or_not_at_all() {
        let row = |text: &str| Message::row(text).map(|row| row.to_string());
        for text in ["  _ -> \"ñ\"", "", "            x"] {
            assert_eq!(row(text).as_deref(), Some(text));
        }
        for text in [
            "a\nOK",
            "\"\u{202e}\"",
            "\"a     b\"",
            "\"\t\"",
            "\"\u{200b}\"",
        ] {
            assert_eq!(row(text), None, "{text:?}");
        }
        let message = Message::from("Write ").more(Message::row("a").unwrap());
        assert_eq!(&*message.and("b\nc".to_owned()), "Write a\nb\\u000ac");
    }

    #[test]
    fn a_listing_breaks_its_own_lines() {
        for pad in ["x", " ", "\n", "é", "\""] {
            for count in 0..200 {
                let mut list = Listing::default();
                let value = format!("{}samples = {{ replies", pad.repeat(count));
                list.line(crate::shown![
                    "    id = ",
                    Foreign(&value),
                    " · not read by the Kit"
                ]);
                // Joining the pieces gives the value back.
                let joined = list
                    .0
                    .replace("\"\n      … \"", "")
                    .replace("\n      … ", " ");
                assert_eq!(
                    joined,
                    format!("    id = {} · not read by the Kit\n", quoted(&value))
                );
                for (i, line) in list.0.lines().enumerate() {
                    assert!(line.chars().count() <= WIDTH, "{line}");
                    assert!(i == 0 || line.starts_with("      … "), "{line}");
                    assert!(!line.starts_with("      … samples"), "{line}");
                }
            }
        }
    }

    #[test]
    fn a_gap_is_counted_and_a_full_line_is_folded() {
        let forged = "OK · 2 modules · 5 outbound samples";
        let gap = |n: usize| " ".repeat(n);
        let message = Message::from(format!("x{}{forged}{}y", gap(60), gap(44)));
        assert_eq!(
            &*message,
            format!("x\\{{60 spaces}}{forged}\\{{44 spaces}}y")
        );
        assert_eq!(one_line("     a"), "\\{5 spaces}a");
        assert_eq!(one_line("     ^^"), "     ^^");
        assert_eq!(
            &*Message::compiler(&format!("a\n{}b{}c", gap(8), gap(9))),
            "a\n        b\\{9 spaces}c"
        );
        let report = serde_json::json!({"text": gap(9)});
        assert_eq!(escaped(&report.to_string()), report.to_string());
        // Whatever fills the line, nothing but a mark of the Kit begins the next.
        for pad in ["-", "漢", "- ", "\"", "\\{", "    x"] {
            for count in 0..160 {
                let line = format!("A005 · Entry point {}{forged} is", pad.repeat(count));
                let shown = folded(&line);
                assert_eq!(shown.replace("\n      … ", ""), line);
                for (i, row) in shown.lines().enumerate() {
                    assert!(width(row) <= WIDTH, "{row}");
                    assert!(i == 0 || row.starts_with("      … "), "{row}");
                }
            }
        }
        assert_eq!(folded("a\n  b"), "a\n  b");
    }

    /// Any other way out would let a plain string through. This reads the text
    /// of the sources, so it finds a spelling and not an intention.
    #[test]
    fn the_kit_writes_only_here() {
        // What stays outside, each line as it is written. The programs of the
        // PostgreSQL package do not depend on this one. They print literals, a
        // number and their own address.
        let mut allowed = BTreeSet::from([
            (
                "transition/src/main.rs",
                "Action::Cpp { .. } => show::exact(&header),",
            ),
            ("tools/cli/src/operation.rs", "show::exact(source);"),
            // A test.
            (
                "transition/src/outbound.rs",
                "let error = check(&source).err().unwrap_or_else(|| panic!(\"{to}\"));",
            ),
            // A test, which plants another definition.
            ("contract/seal.rs", "Box::leak(fields.into_boxed_slice())"),
            (
                "contract/seal.rs",
                "let planted = Box::leak(Box::new(planted));",
            ),
            ("aiv-issuer/main.rs", "println!(\"{serial}\");"),
            (
                "aiv-issuer/main.rs",
                "std::panic::set_hook(Box::new(|_| eprintln!(\"Issuer stopped.\")));",
            ),
            (
                "aiv-issuer/main.rs",
                "eprintln!(\"Issuer operation unconfirmed. Check the private authority, directory and serial.\");",
            ),
            (
                "aiv-issuer/main.rs",
                "let say = |why: &'static str| eprintln!(\"{why}\");",
            ),
            ("aiv-issuer/socket.rs", "println!(\"ready\");"),
            (
                "postgres/src/http.rs",
                "writeln!(std::io::stdout(), \"{base}\")?;",
            ),
            ("postgres/src/http.rs", "std::io::stdout().flush()?;"),
        ]);
        fn files(dir: &Path, found: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap();
                if path.is_dir() {
                    if name != "tests" && name != "target" {
                        files(&path, found);
                    }
                } else if path.extension().is_some_and(|e| e == "rs")
                    && name != "tests.rs"
                    && name != "build.rs"
                {
                    found.push(path);
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut found = Vec::new();
        for dir in ["compiler", "backends", "packages", "runtime", "tools/cli"] {
            files(&root.join(dir), &mut found);
        }
        assert!(found.len() > 200);
        let mut others = Vec::new();
        for path in found.iter().filter(|path| !path.ends_with("show.rs")) {
            for (row, line) in fs::read_to_string(path).unwrap().lines().enumerate() {
                let line = line.trim();
                // Gleam's compiler names types and modules when it gives up.
                let upstream = path.to_string_lossy().contains("compiler/core/src");
                let ours = |way: &&str| !line.starts_with("//") && !(upstream && *way == "panic!");
                let Some(way) = way_out(line).filter(ours) else {
                    continue;
                };
                let known = allowed
                    .iter()
                    .find(|(file, text)| path.ends_with(file) && *text == line)
                    .copied();
                if !known.is_some_and(|known| allowed.remove(&known)) {
                    others.push(format!("{}:{} · {way}", path.display(), row + 1));
                }
            }
        }
        assert!(
            others.is_empty(),
            "Use the functions of show.rs.\n{}",
            others.join("\n")
        );
        assert!(allowed.is_empty(), "No longer there: {allowed:?}");
    }

    /// The spellings that write past `show.rs` or that make a literal of a text.
    fn way_out(line: &str) -> Option<&'static str> {
        let plain = [
            "print!",
            "println!",
            "dbg!",
            "/dev/std",
            "/dev/fd",
            "/dev/tty",
            "from_raw_fd",
            "leak(",
            "::leak",
            "::exact(",
            ".expect(&",
        ];
        // A field such as `output.stdout` is what another program wrote.
        let stream = |name: &str| {
            line.match_indices(name).any(|(at, _)| {
                let next = &line[at + name.len()..];
                !line[..at].ends_with(['.', '"'])
                    && (next.starts_with(['(', ',', '}', ';']) || next.starts_with(" as "))
            })
        };
        // `{x:?}` escapes what it prints and `{x}` does not.
        let panics = |name: &str| {
            line.split_once(name)
                .is_some_and(|(_, rest)| rest.matches('{').count() > rest.matches(":?}").count())
        };
        plain
            .into_iter()
            .find(|way| line.contains(way))
            .or_else(|| ["stdout", "stderr"].into_iter().find(|name| stream(name)))
            .or_else(|| {
                ["panic!", "unreachable!", "todo!", "unimplemented!"]
                    .into_iter()
                    .find(|name| panics(name))
            })
    }

    #[test]
    fn the_search_knows_these_spellings() {
        for line in [
            "println!(\"{}\", text);",
            "println![\"{}\", text];",
            "eprint!{\"{}\", text}",
            "use std::io::{Write, stdout as out};",
            "use std::io::{stdout, Write};",
            "std::io::stderr().write_all(text)",
            "std::fs::write(\"/dev/stdout\", text)",
            "show::say((&*Box::leak(text.into_boxed_str())).into());",
            "text.leak()",
            "show::exact(text);",
            "panic!(\"{name}\")",
            "value.expect(&format!(\"{name}\"))",
        ] {
            assert!(way_out(line).is_some(), "{line}");
        }
        for line in [
            "from_slice(&output.stdout)",
            ".stdout(Stdio::null())",
            "json!({\"stopped\":status,\"stderr\":said})",
            "panic!(\"{other:?}\")",
            "unreachable!(\"checked\")",
        ] {
            assert_eq!(way_out(line), None, "{line}");
        }
    }
}
