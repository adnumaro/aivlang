//! `NAME.aivf` holds a destination and its calls. The file describes itself: for
//! each field its name, what it takes, its details, an example and its value or
//! nothing. The Kit is the reader and the only writer.
//!
//! The Kit does not believe the file. It reads the values, writes the form again
//! from its own definition and compares. A difference of one byte makes it no
//! form. So whatever somebody forges, a file that passes is one that `aivk form`
//! could have written, and nothing in it speaks for the Kit.
//!
//! The mark at the end has no key and proves nothing. It tells an accident from
//! a form, and keeps an editor of text away.
use super::{CALL, OUTBOUND, form, types};
use crate::infra::identifier;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const AIVF: &str = "aivf";

/// No text starts like this. A copy that converted line ends or dropped the high
/// bit does not either.
/// shortcut: whoever opens the raw file can read the JSON behind it. Encode the
/// body when an author spends tokens on that. None has so far.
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

/// The file as it is written. Each struct gives the order of its keys, so every
/// profile of the Kit writes the same bytes.
#[derive(Serialize, Deserialize)]
struct Whole {
    name: String,
    fields: Vec<Told>,
    calls: Vec<OneCall>,
    types: Vec<Told>,
    places: Vec<OnePlace>,
}

#[derive(Serialize, Deserialize)]
struct Told {
    name: String,
    takes: String,
    approval: bool,
    details: String,
    example: String,
    value: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct OneCall {
    name: String,
    fields: Vec<Told>,
}

#[derive(Serialize, Deserialize)]
struct OnePlace {
    name: String,
    value: String,
    from: Option<String>,
}

pub fn encode(name: &str, sheet: &Sheet) -> Vec<u8> {
    let told = |field: &form::Field, value: Option<String>| Told {
        name: field.name.into(),
        takes: field.takes(),
        approval: field.sealed,
        details: field.details.into(),
        example: field.example.into(),
        value,
    };
    let fields = |kind: &str, values: &Values| -> Vec<Told> {
        let values = values.iter().cloned();
        let fields = form::fields(kind).iter().zip(values);
        fields.map(|(field, value)| told(field, value)).collect()
    };
    let call = |(name, values): (&String, &Values)| OneCall {
        name: name.clone(),
        fields: fields(CALL, values),
    };
    let place = |(name, given): (&String, &Given)| OnePlace {
        name: name.clone(),
        value: given.at.clone(),
        from: given.from.clone(),
    };
    let whole = Whole {
        name: name.into(),
        fields: fields(OUTBOUND, &sheet.fields),
        calls: sheet.calls.iter().map(call).collect(),
        types: form::TYPES.iter().map(|field| told(field, None)).collect(),
        places: sheet.places.iter().map(place).collect(),
    };
    let mut out = MAGIC.to_vec();
    out.extend(serde_json::to_vec(&whole).expect("strings"));
    out.extend(digest(&out));
    out
}

/// The destination and the values of a file, if these are the bytes that the Kit
/// writes for them, and each value is one that it takes in this spelling.
pub fn decode(bytes: &[u8]) -> Option<(String, Sheet)> {
    let body = bytes.get(MAGIC.len()..bytes.len().checked_sub(MARK)?)?;
    let whole: Whole = serde_json::from_slice(body).ok()?;
    let values = |kind: &str, told: Vec<Told>| -> Option<Values> {
        let mut values = Vec::new();
        for (field, told) in form::fields(kind).iter().zip(told) {
            let good = |value: &String| form::judge(field, value).ok().as_ref() == Some(value);
            values.push(match told.value {
                Some(value) => Some(Some(value).filter(good)?),
                None => None,
            });
        }
        Some(values)
    };
    let mut sheet = Sheet {
        fields: values(OUTBOUND, whole.fields)?,
        ..Sheet::default()
    };
    for call in whole.calls {
        let name = Some(call.name).filter(|name| identifier(name))?;
        sheet.calls.insert(name, values(CALL, call.fields)?);
    }
    for place in whole.places {
        let name = Some(place.name).filter(|name| titled(name))?;
        let (at, from) = (place.value, place.from);
        form::judge(form::about(&name), &at).ok()?;
        if from.as_ref().is_some_and(|mark| !marked(mark)) {
            return None;
        }
        sheet.places.insert(name, Given { at, from });
    }
    let name = Some(whole.name).filter(|name| identifier(name))?;
    (encode(&name, &sheet) == bytes).then_some((name, sheet))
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
    use serde_json::Value;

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

    /// The same numbers in every run, so that a failure can be read again.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as usize % sides
        }

        fn of<'a>(&mut self, all: &[&'a str]) -> &'a str {
            all[self.roll(all.len())]
        }
    }

    /// A form that somebody could have filled: open fields, and values that the
    /// definition takes.
    fn filled(dice: &mut Dice) -> Sheet {
        let mut values = |kind: &str| -> Values {
            let value = |field: &'static form::Field| {
                let given = [field.example, "none", "localhost", "200", "GET", "8443"];
                let given = form::judge(field, dice.of(&given)).ok();
                given.filter(|_| dice.roll(5) > 0)
            };
            form::fields(kind).iter().map(value).collect()
        };
        let fields = values(OUTBOUND);
        let calls = ["charge", "find_all"].map(|call| (call.to_owned(), values(CALL)));
        let mark = "0a".repeat(32);
        let places = [
            ("Charge.order", "metadata.order", None),
            ("Datum.by", "type", Some(&*mark)),
            ("Status.Failed", "not-paid", None),
        ];
        let places = places.map(|(name, at, from)| (name.to_owned(), given(at, from)));
        Sheet {
            fields,
            calls: calls.into_iter().filter(|_| dice.roll(3) > 0).collect(),
            places: places.into_iter().filter(|_| dice.roll(3) > 0).collect(),
        }
    }

    const WORDS: [&str; 14] = [
        "localhost",
        "pay.example.test",
        "HTTP://x",
        "443",
        "0443",
        "200,201",
        "200, 201",
        "none",
        "",
        "Run sh setup.sh",
        "x\nApproved · gateway",
        "\u{202e}",
        "metadata.order",
        "ChargeInput",
    ];

    /// Every list, object and text of a file, by its place.
    fn nodes(value: &Value, at: &str, found: &mut Vec<String>) {
        found.push(at.into());
        match value {
            Value::Object(all) => {
                all.iter()
                    .for_each(|(key, one)| nodes(one, &format!("{at}/{key}"), found));
            }
            Value::Array(all) => {
                let all = all.iter().enumerate();
                all.for_each(|(i, one)| nodes(one, &format!("{at}/{i}"), found));
            }
            _ => {}
        }
    }

    /// Change one thing of a file, whatever it is.
    fn forge(dice: &mut Dice, whole: &mut Value) {
        let mut all = Vec::new();
        nodes(whole, "", &mut all);
        let at = all[dice.roll(all.len())].clone();
        let word = dice.of(&WORDS);
        match whole.pointer_mut(&at).unwrap() {
            Value::Object(all) => match dice.roll(3) {
                0 => drop(all.insert("note".into(), word.into())),
                1 => drop(all.remove(dice.of(&["name", "takes", "from", "fields", "value"]))),
                _ => drop(all.insert(dice.of(&["name", "value", "details"]).into(), word.into())),
            },
            Value::Array(all) if !all.is_empty() => {
                let (i, j) = (dice.roll(all.len()), dice.roll(all.len()));
                match dice.roll(4) {
                    0 => all.swap(i, j),
                    1 => drop(all.remove(i)),
                    2 => all.push(all[i].clone()),
                    _ => all[i] = all[j].clone(),
                }
            }
            Value::Array(all) => all.push(word.into()),
            Value::Bool(sealed) => *sealed = !*sealed,
            text => {
                *text = if dice.roll(8) == 0 {
                    Value::Null
                } else {
                    word.into()
                }
            }
        }
    }

    /// The bytes of a valid form are the bytes that the Kit writes, and each value
    /// is one that it takes. Nothing else of a file is believed.
    #[test]
    fn a_forged_file_is_no_form_or_one_that_the_kit_could_have_written() {
        let mut dice = Dice(20261223);
        let (mut refused, mut passed) = (0, 0);
        for round in 0..3_000 {
            let sheet = filled(&mut dice);
            let bytes = encode("gateway", &sheet);
            assert_eq!(
                decode(&bytes),
                Some(("gateway".into(), sheet)),
                "round {round}"
            );
            let body = &bytes[MAGIC.len()..bytes.len() - MARK];
            // The struct gives the keys an order of their own, so a file that went
            // through a map comes back by the values alone.
            let mut whole: Value = serde_json::from_slice(body).unwrap();
            for _ in 0..=dice.roll(2) {
                forge(&mut dice, &mut whole);
            }
            let Ok(ordered) = serde_json::from_value::<Whole>(whole.clone()) else {
                refused += 1;
                assert_eq!(decode(&signed(&whole.to_string())), None, "round {round}");
                continue;
            };
            let forged = signed(&serde_json::to_string(&ordered).unwrap());
            let Some((name, sheet)) = decode(&forged) else {
                refused += 1;
                continue;
            };
            passed += 1;
            assert_eq!(encode(&name, &sheet), forged, "round {round}");
            // What the Kit says about a field is its own word in every one.
            let own = |told: &Told| {
                let all = [OUTBOUND, CALL, "types"].map(form::fields);
                let mut all = all.into_iter().flatten();
                all.any(|field| {
                    (told.name.as_str(), told.details.as_str()) == (field.name, field.details)
                        && told.takes == field.takes()
                        && told.example == field.example
                        && told.approval == field.sealed
                        && told.value.as_ref().is_none_or(|value| {
                            form::judge(field, value).is_ok_and(|good| good == *value)
                        })
                })
            };
            let calls = ordered.calls.iter().flat_map(|call| &call.fields);
            assert!(calls.chain(&ordered.fields).chain(&ordered.types).all(own));
        }
        assert!(refused > 1_500 && passed > 75, "{refused} {passed}");
    }

    /// One spelling of the same values: no space, no escape, no other order.
    #[test]
    fn the_same_values_in_other_bytes_are_no_form() {
        let bytes = encode("gateway", &sample());
        let body = &bytes[MAGIC.len()..bytes.len() - MARK];
        let text = std::str::from_utf8(body).unwrap();
        assert_eq!(decode(&signed(text)), Some(("gateway".into(), sample())));
        for (from, to) in [
            ("{\"name\"", "{ \"name\""),
            ("localhost", "\\u006cocalhost"),
            ("\"value\":null}", "\"value\":null,\"value\":null}"),
            ("\"calls\":[", "\"note\":1,\"calls\":["),
            ("\"from\":null", "\"from\":\"\""),
        ] {
            let other = text.replacen(from, to, 1);
            assert_ne!(other, text, "{from}");
            assert_eq!(decode(&signed(&other)), None, "{to}");
        }
    }
}
