//! The only place where the Kit writes to a terminal or a pipe. A manifest, a
//! source file, a recorded reply or a compiler can hold text that moves the
//! cursor, reorders a line or starts a new one. The macros below write every
//! such character as \uXXXX, which JSON reads as the same character.
use std::fmt;

/// Characters that change how a terminal shows the text around them.
fn acts(c: char) -> bool {
    (c.is_control() && !matches!(c, '\n' | '\t'))
        || matches!(c,
            '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
}

fn escape(out: &mut String, c: char) {
    for unit in c.encode_utf16(&mut [0; 2]) {
        *out += &format!("\\u{unit:04x}");
    }
}

pub fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if acts(c) {
            escape(&mut out, c)
        } else {
            out.push(c)
        }
    }
    out
}

/// Text that the Kit did not write. It stays on the line where it is put.
#[derive(Clone, Copy)]
pub struct Foreign<'a>(pub &'a str);

impl fmt::Display for Foreign<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        for c in self.0.chars() {
            if acts(c) || c == '\n' {
                escape(&mut out, c)
            } else {
                out.push(c)
            }
        }
        f.write_str(&out)
    }
}

/// One part of a line that somebody approves. Words of the Kit are literals,
/// so text that was read from a file only gets in as `Foreign`.
pub enum Piece<'a> {
    Kit(&'static str),
    Number(usize),
    Foreign(Foreign<'a>),
}

impl From<&'static str> for Piece<'static> {
    fn from(words: &'static str) -> Self {
        Piece::Kit(words)
    }
}
impl From<usize> for Piece<'static> {
    fn from(number: usize) -> Self {
        Piece::Number(number)
    }
}
impl<'a> From<Foreign<'a>> for Piece<'a> {
    fn from(text: Foreign<'a>) -> Self {
        Piece::Foreign(text)
    }
}

/// Lines for a person who decides on them. It accepts no plain text.
#[derive(Default)]
pub struct Listing(String);

impl Listing {
    pub fn line<const N: usize>(&mut self, pieces: [Piece<'_>; N]) {
        for piece in pieces {
            self.0 += &match piece {
                Piece::Kit(words) => words.to_owned(),
                Piece::Number(number) => number.to_string(),
                Piece::Foreign(text) => text.to_string(),
            };
        }
        self.0.push('\n');
    }

    pub fn append(&mut self, other: &Listing) {
        self.0 += &other.0;
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Display for Listing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub fn out(text: fmt::Arguments<'_>) {
    print!("{}", visible(&text.to_string()));
}

pub fn err(text: fmt::Arguments<'_>) {
    eprint!("{}", visible(&text.to_string()));
}

/// A module that the caller asked for, byte for byte. It is a file and not a
/// report, and changing a character would change the program.
pub fn exact(source: &str) {
    print!("{source}");
}

macro_rules! say {
    ($($text:tt)*) => { $crate::show::out(format_args!("{}\n", format_args!($($text)*))) };
}
macro_rules! warn {
    ($($text:tt)*) => { $crate::show::err(format_args!("{}\n", format_args!($($text)*))) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    #[test]
    fn foreign_text_cannot_act_or_leave_its_line() {
        let text = "a\n\u{1b}[2A\u{9b}K\u{202e}\u{2028}\u{e0001}é\t";
        let shown = r"a\u000a\u001b[2A\u009bK\u202e\u2028\udb40\udc01é";
        assert_eq!(Foreign(text).to_string(), format!("{shown}\t"));
        // A report keeps its own lines, and stays the same JSON.
        let report = serde_json::json!({"key\u{9b}": text});
        let written = visible(&report.to_string());
        assert!(!written.chars().any(acts), "{written}");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&written).unwrap(),
            report
        );
    }

    /// Any other print would show foreign text as it is.
    #[test]
    fn the_kit_writes_only_here() {
        fn files(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    files(&path, found);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    found.push(path);
                }
            }
        }
        let mut found = Vec::new();
        files(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        assert!(found.len() > 50);
        for path in found.iter().filter(|path| !path.ends_with("show.rs")) {
            for (row, line) in fs::read_to_string(path).unwrap().lines().enumerate() {
                for print in ["println!(", "print!(", "stdout()", "stderr()"] {
                    assert!(
                        !line.contains(print) || line.contains("show::visible"),
                        "{}:{} writes with {print}. Use say! or warn!.",
                        path.display(),
                        row + 1
                    );
                }
            }
        }
    }
}
