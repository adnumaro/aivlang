//! A form is a file of the Kit and no text. It holds values and no names: the
//! definition has the names, and only the Kit joins the two. An author who opens
//! the file finds nothing to edit. A changed byte makes it no form.
//!
//! The mark at the end has no key. It tells an accident and a tool that edits
//! text from the Kit. Whoever computes it on purpose still needs an approver.
use super::form::{self, Field, KINDS};
use sha2::{Digest, Sha256};

/// No text starts like this. A copy that converted line ends or dropped the high
/// bit does not either.
const MAGIC: [u8; 8] = *b"\x89AIV\r\n\x1a\n";
const VERSION: u8 = 1;
const MARK: usize = 32;

/// The definition that the values were written for.
fn mark(kind: &str) -> [u8; MARK] {
    Sha256::digest(form::mark(kind).as_bytes()).into()
}

pub fn is_form(bytes: &[u8]) -> bool {
    bytes.starts_with(&MAGIC[..4])
}

/// The filled slots, each with its number in the definition. An open slot is not
/// there.
pub fn encode(kind: &str, values: &[Option<String>]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.push(VERSION);
    out.extend(mark(kind));
    for (value, slot) in values.iter().zip(1u8..) {
        if let Some(value) = value {
            let size = u16::try_from(value.len()).expect("a checked value");
            out.push(slot);
            out.extend(size.to_le_bytes());
            out.extend(value.as_bytes());
        }
    }
    let digest: [u8; MARK] = Sha256::digest(&out).into();
    out.extend(digest);
    out
}

/// The kind of a form and its values in the order of the definition. None for
/// anything that the Kit did not write, byte for byte.
pub fn decode(bytes: &[u8]) -> Option<(&'static str, Vec<Option<String>>)> {
    let (body, digest) = bytes.split_at_checked(bytes.len().checked_sub(MARK)?)?;
    let whole: [u8; MARK] = Sha256::digest(body).into();
    let rest = body.strip_prefix(&MAGIC)?.strip_prefix(&[VERSION])?;
    let (written_for, mut rest) = rest.split_at_checked(MARK)?;
    let (kind, fields) = KINDS.iter().find(|(kind, _)| mark(kind) == *written_for)?;
    if whole != *digest {
        return None;
    }
    let mut values = vec![None; fields.len()];
    let mut last = 0;
    while let [slot, low, high, more @ ..] = rest {
        let (value, more) = more.split_at_checked(u16::from_le_bytes([*low, *high]).into())?;
        let place = values.get_mut(usize::from(*slot).checked_sub(1)?)?;
        if *slot <= last || !plain(value) {
            return None;
        }
        *place = Some(String::from_utf8(value.to_vec()).ok()?);
        (last, rest) = (*slot, more);
    }
    rest.is_empty().then_some((kind, values))
}

fn plain(value: &[u8]) -> bool {
    !value.is_empty() && value.iter().all(|b| matches!(b, b' '..=b'~'))
}

/// The values as the rest of the Kit reads them, one line for each field.
pub fn lines(fields: &'static [Field], values: &[Option<String>]) -> String {
    let line = |(field, value): (&'static Field, &Option<String>)| match value {
        Some(value) => format!("{}: {value}\n", field.name),
        None => format!("{}\n", form::written(field)),
    };
    fields.iter().zip(values).map(line).collect()
}

/// The way back, for what the Kit changed in those lines.
pub fn values(lines: &str) -> Vec<Option<String>> {
    let value = |line: &str| {
        let (_, value) = line.split_once(": ")?;
        (value.split(' ').next() != Some("?")).then(|| value.to_owned())
    };
    lines.lines().map(value).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Option<String>> {
        let filled = ["GET", "/v1/a?b={b}", "none"].map(|v| Some(v.to_owned()));
        [filled.to_vec(), vec![None, Some("200".into()), None]].concat()
    }

    /// Whatever changes, it is no form: a byte, a missing end, another version.
    #[test]
    fn a_changed_byte_makes_it_no_form() {
        let kind = "outbound/call";
        let bytes = encode(kind, &sample());
        assert_eq!(decode(&bytes), Some((kind, sample())));
        assert_eq!(values(&lines(form::CALL, &sample())), sample());
        for at in 0..bytes.len() {
            for change in [1, 0x20, 0x80] {
                let mut other = bytes.clone();
                other[at] ^= change;
                assert_eq!(decode(&other), None, "byte {at}");
            }
            assert_eq!(decode(&bytes[..at]), None, "{at} bytes");
        }
        assert_eq!(decode(&[bytes.clone(), vec![b'\n']].concat()), None);
        // No name of a field is in the file, and no tool takes it for text.
        for field in form::CALL {
            let name = field.name.as_bytes();
            assert!(!bytes.windows(name.len()).any(|part| part == name));
        }
        assert!(std::str::from_utf8(&bytes).is_err() && bytes.contains(&0));
    }

    /// Values that a tool put there with the right mark at the end still have to
    /// be slots of the definition, in order and in plain text.
    #[test]
    fn a_right_mark_does_not_make_wrong_slots_a_form() {
        let head = [&MAGIC[..], &[VERSION], &mark("outbound/call")].concat();
        let sealed = |slots: &[u8]| {
            let body = [&head[..], slots].concat();
            let digest: [u8; MARK] = Sha256::digest(&body).into();
            decode(&[body, digest.to_vec()].concat())
        };
        assert!(sealed(&[]).is_some() && sealed(&[1, 1, 0, b'a']).is_some());
        for slots in [
            &[0, 1, 0, b'a'][..],
            &[7, 1, 0, b'a'],
            &[1, 0, 0],
            &[1, 2, 0, b'a'],
            &[1, 1, 0, b'\n'],
            &[1, 1, 0, 0xe9],
            &[1, 1, 0, b'a', 1, 1, 0, b'b'],
            &[2, 1, 0, b'a', 1, 1, 0, b'b'],
            &[1, 1, 0, b'a', 9],
        ] {
            assert!(sealed(slots).is_none(), "{slots:?}");
        }
    }
}
