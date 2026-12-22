//! Text that the Kit did not write, on its way to somebody who reads. An author
//! controls every file of a project, and an approver signs what the screen
//! shows. A line break, a cursor code or a character that looks like another
//! would let a file write the Kit's words.
//!
//! The same two conversions come with `compiler/transition/src/show.rs` of the
//! samples work, as `Name` and `Foreign`. Replace this file with it.

/// Blanks in a row that could push what follows them out of sight.
fn gap(text: &str) -> Option<usize> {
    let blanks = text.len() - text.trim_start_matches(' ').len();
    (blanks > 4).then_some(blanks)
}

/// Always in quotes. Only printable ASCII appears as itself, so two texts that
/// differ never look alike.
pub fn foreign(text: &str) -> String {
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
            _ => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    out += &format!("\\u{unit:04x}");
                }
            }
        }
        rest = &rest[c.len_utf8()..];
    }
    out.push('"');
    out
}

/// The start of a longer one.
pub fn short(text: &str) -> String {
    foreign(&text.chars().take(64).collect::<String>())
}

/// Whether a text can stand among the Kit's words as it is.
pub fn plain(text: &str) -> bool {
    text.bytes()
        .all(|b| matches!(b, b' '..=b'~') && b != b'"' && b != b'\\')
        && !text.contains("  ")
        && text.trim() == text
        && !text.is_empty()
}

/// A name or a value that is usually plain. It appears as itself if it is, and
/// in quotes otherwise. No two texts have one form, so a comparison of forms is
/// a comparison of texts.
pub fn name(text: &str) -> String {
    match plain(text) {
        true => text.to_owned(),
        false => foreign(text),
    }
}

/// The last step for a message that the Kit put together. It holds the Kit's
/// own marks, and nothing in it can start a line or move the cursor.
pub fn line(text: &str) -> String {
    let known = |c: char| matches!(c, ' '..='~') || "·→…–±×".contains(c);
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match known(c) {
            true => out.push(c),
            false => out += foreign(c.encode_utf8(&mut [0; 4])).trim_matches('"'),
        }
    }
    out
}

/// One line that another part of the Kit made, without what moves the cursor or
/// hides. Letters of any language stay.
pub fn tame(text: &str) -> String {
    let hides = |c: char| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match hides(c) && c != '\t' {
            true => out += foreign(c.encode_utf8(&mut [0; 4])).trim_matches('"'),
            false => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_of_a_file_never_writes_the_words_of_the_kit() {
        for text in ["gateway.charge", "stage=Pending", "/v1/{id}?a=b", "a b"] {
            assert_eq!(name(text), text);
        }
        for (text, shown) in [
            ("", r#""""#),
            ("a\nb", r#""a\nb""#),
            ("a\r\u{1b}[2J", r#""a\r\u001b[2J""#),
            ("a · b", r#""a \u00b7 b""#),
            ("\u{9b}2J\u{202e}", r#""\u009b2J\u202e""#),
            ("say \"x\" \\", r#""say \"x\" \\""#),
            ("a       b", r#""a\{7 spaces}b""#),
            (" a", r#"" a""#),
        ] {
            assert_eq!(name(text), shown);
            assert_eq!(foreign(text), shown);
            assert!(plain(&line(&name(text))) || name(text).starts_with('"'));
        }
        // Different texts never have one form.
        for (a, b) in [("a\\n", "a\n"), ("a", "\"a\""), ("\\{7 spaces}", "       ")] {
            assert_ne!(name(a), name(b));
        }
        assert_eq!(
            line("U003 · a\u{1b}[2J\nApproved · x"),
            "U003 · a\\u001b[2J\\nApproved · x"
        );
    }
}
