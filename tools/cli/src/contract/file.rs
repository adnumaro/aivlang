//! `NAME.aivf` holds a destination and its calls. The file describes itself: for
//! each field its name, what it takes, its details, an example and its value or
//! nothing. The Kit is the reader and the only writer.
//!
//! What the file says about a field is for whoever reads it. The Kit judges a
//! value by its own definition and never by the text of a file, which somebody
//! could have written to allow more.
//!
//! The mark at the end has no key. It tells an accident and a tool that edits
//! text from the Kit. Whoever computes it on purpose still needs an approver.
use super::{CALL, OUTBOUND, form, types};
use crate::infra::identifier;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const AIVF: &str = "aivf";

/// No text starts like this. A copy that converted line ends or dropped the high
/// bit does not either.
/// shortcut: the JSON stands behind a marker of its own. Use gzip, which the
/// compiler core and OTP both read, when flate2 may be a dependency of the Kit.
const MAGIC: [u8; 9] = *b"\x89AIVF\r\n\x1a\0";
const MARK: usize = 32;

pub type Values = Vec<Option<String>>;

/// The values of a destination and of each call, in the order of the definition,
/// and what the types leave out.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Sheet {
    pub fields: Values,
    pub calls: BTreeMap<String, Values>,
    /// By the name of a field or a constructor, as `Charge.order`. One that is
    /// not here has what its name says.
    pub places: BTreeMap<String, Given>,
}

/// Where the provider has a field, its text for a constructor, or the place of
/// the text that chooses one.
#[derive(Clone, PartialEq, Debug)]
pub struct Given {
    pub at: String,
    /// The mark of the recording from which the Kit took it. A name could go to
    /// another reply. Without a mark the author gave it.
    pub from: Option<String>,
}

fn digest(bytes: &[u8]) -> [u8; MARK] {
    Sha256::digest(bytes).into()
}

pub fn encode(name: &str, sheet: &Sheet) -> Vec<u8> {
    let fields = |kind: &str, values: &Values| -> Value {
        let field = |(field, value): (&form::Field, &Option<String>)| {
            json!({"name":field.name,"takes":field.takes(),"approval":field.sealed,
                "details":field.details,"example":field.example,"value":value})
        };
        form::fields(kind).iter().zip(values).map(field).collect()
    };
    let calls = sheet.calls.iter();
    let calls: Vec<_> = calls
        .map(|(call, values)| json!({"name":call,"fields":fields(CALL, values)}))
        .collect();
    let told = |field: &form::Field| json!({"name":field.name,"takes":field.takes(),"details":field.details,"example":field.example});
    let places = sheet.places.iter();
    let places: Vec<_> = places
        .map(|(name, given)| json!({"name":name,"value":given.at,"from":given.from}))
        .collect();
    let types: Vec<_> = form::TYPES.iter().map(told).collect();
    let whole = json!({"name":name,"fields":fields(OUTBOUND, &sheet.fields),"calls":calls,"types":types,"places":places});
    let mut out = MAGIC.to_vec();
    out.extend(whole.to_string().as_bytes());
    out.extend(digest(&out));
    out
}

/// What a file says, if the Kit wrote it byte for byte.
pub fn open(bytes: &[u8]) -> Option<Value> {
    let (body, mark) = bytes.split_at_checked(bytes.len().checked_sub(MARK)?)?;
    let text = body.strip_prefix(&MAGIC)?;
    (digest(body) == *mark).then(|| serde_json::from_slice(text).ok())?
}

/// The destination and the values of a file. A field that the definition got
/// since then is open. One that it does not have makes it no form.
pub fn decode(bytes: &[u8]) -> Option<(String, Sheet)> {
    let whole = open(bytes)?;
    let values = |kind: &str, found: &Value| -> Option<Values> {
        let fields = form::fields(kind);
        let mut values = vec![None; fields.len()];
        for field in found["fields"].as_array()? {
            let name = field["name"].as_str()?;
            let i = fields.iter().position(|known| known.name == name)?;
            values[i] = match &field["value"] {
                Value::Null => None,
                value => Some(value.as_str().filter(|text| plain(text))?.to_owned()),
            };
        }
        Some(values)
    };
    let mut sheet = Sheet {
        fields: values(OUTBOUND, &whole)?,
        ..Sheet::default()
    };
    for call in whole["calls"].as_array()? {
        let name = call["name"].as_str().filter(|name| identifier(name))?;
        sheet.calls.insert(name.into(), values(CALL, call)?);
    }
    // A file from before the places has none.
    for given in whole["places"].as_array().into_iter().flatten() {
        let name = given["name"].as_str().filter(|name| titled(name))?;
        let at = given["value"].as_str()?;
        form::judge(form::about(name), at).ok()?;
        let from = match &given["from"] {
            Value::Null => None,
            from => Some(from.as_str().filter(|from| marked(from))?.to_owned()),
        };
        let at = at.to_owned();
        sheet.places.insert(name.into(), Given { at, from });
    }
    let name = whole["name"].as_str().filter(|name| identifier(name))?;
    Some((name.into(), sheet))
}

/// Charge.order, Status.Failed, Datum.by or Datum.Quantity.amount.
pub fn titled(name: &str) -> bool {
    let parts: Vec<_> = name.split('.').collect();
    matches!(parts.len(), 2 | 3)
        && types::nominal(parts[0])
        && parts[1..]
            .iter()
            .all(|p| identifier(p) || types::nominal(p))
}

/// The mark of a recording, a whole SHA-256.
fn marked(mark: &str) -> bool {
    mark.len() == 64 && mark.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn plain(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| matches!(b, b' '..=b'~'))
}

/// A form as text, for the tests that change one value of it.
#[cfg(test)]
pub fn lines(kind: &str, values: &Values) -> String {
    let line = |(field, value): (&form::Field, &Option<String>)| {
        format!("{}: {}\n", field.name, value.as_deref().unwrap_or("?"))
    };
    form::fields(kind).iter().zip(values).map(line).collect()
}

#[cfg(test)]
pub fn values(text: &str) -> Values {
    let value = |line: &str| line.split_once(": ").expect("a field").1.to_owned();
    let values = text.lines().map(value);
    values.map(|text| (text != "?").then_some(text)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given(at: &str, from: Option<&str>) -> Given {
        Given {
            at: at.into(),
            from: from.map(str::to_owned),
        }
    }

    fn sample() -> Sheet {
        let filled = |count: usize, value: &str| {
            let mut values = vec![None; count];
            values[0] = Some(value.to_owned());
            values
        };
        Sheet {
            fields: filled(form::OUTBOUND.len(), "localhost"),
            calls: BTreeMap::from([("charge".into(), filled(form::CALL.len(), "POST"))]),
            places: BTreeMap::from([
                ("Charge.order".into(), given("metadata.order", None)),
                (
                    "Status.Failed".into(),
                    given("failed", Some(&"0a".repeat(32))),
                ),
            ]),
        }
    }

    fn signed(text: &str) -> Vec<u8> {
        let body = [&MAGIC[..], text.as_bytes()].concat();
        [&body[..], &digest(&body)].concat()
    }

    /// Whatever changes, it is no form: a byte, a missing end, one more line.
    #[test]
    fn a_changed_byte_makes_it_no_form() {
        let bytes = encode("gateway", &sample());
        assert_eq!(decode(&bytes), Some(("gateway".into(), sample())));
        for at in 0..bytes.len() {
            let mut other = bytes.clone();
            other[at] ^= 0x20;
            assert_eq!(decode(&other), None, "byte {at}");
        }
        for end in [0, 8, 40, bytes.len() - 1] {
            assert_eq!(decode(&bytes[..end]), None, "{end} bytes");
        }
        assert_eq!(decode(&[bytes.clone(), vec![b'\n']].concat()), None);
        assert!(std::str::from_utf8(&bytes).is_err() && bytes.contains(&0));
    }

    /// A definition that grew leaves an older file readable, with a new hole. A
    /// field that nobody defined is no form, also with the right mark.
    #[test]
    fn a_file_is_read_by_its_names() {
        let bytes = encode("gateway", &sample());
        let mut whole = open(&bytes).unwrap();
        let fields = whole["fields"].as_array_mut().unwrap();
        fields.remove(1);
        fields.swap(3, 4);
        assert_eq!(decode(&signed(&whole.to_string())).unwrap().1, sample());
        let good = whole.clone();
        whole["fields"][0]["name"] = json!("title");
        assert_eq!(decode(&signed(&whole.to_string())), None);
        // The same for a place, by its name, its value and its recording.
        for (key, value) in [
            ("name", "charge.order"),
            ("name", "Charge.order\n"),
            ("value", "a..b"),
            ("value", "header Content-Type"),
            ("from", "x\ny"),
            ("from", "charge.paid"),
        ] {
            let mut whole = good.clone();
            whole["places"][0][key] = json!(value);
            assert_eq!(decode(&signed(&whole.to_string())), None, "{value}");
        }
        let mut old = good;
        old.as_object_mut().unwrap().remove("places");
        let places = BTreeMap::new();
        let sheet = Sheet { places, ..sample() };
        assert_eq!(decode(&signed(&old.to_string())).unwrap().1, sheet);
    }
}
