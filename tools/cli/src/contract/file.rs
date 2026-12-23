//! `NAME.aivf` holds a destination and its calls. The file describes itself: for
//! each field its name, what it takes, its details, an example and its value or
//! nothing. The Kit is the reader and the only writer.
//!
//! A file holds what somebody chose and what the definition says about it. What
//! can be computed, such as the recording that shows a place, is not in it. So
//! one set of values has one file.
//!
//! The Kit does not believe the file. It takes the values out, gives each one to
//! `Sheet::set` like a value from the command line, writes the form again and
//! compares. The writer never sees the list of the file. A difference of one byte
//! makes it no form, so nothing in a file speaks for the Kit.
//!
//! The mark at the end has no key and proves nothing. It tells an accident from
//! a form, and keeps an editor of text away.
use super::{CALL, OUTBOUND, Res, form, types};
use aiv_transition::input_type;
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

/// The values of a form by their whole names, as host, charge.path and
/// Charge.order. `set` is the only way in, so each one was judged.
#[derive(Clone, PartialEq, Debug)]
pub struct Sheet {
    values: BTreeMap<String, String>,
    /// The calls, also one whose fields are all open.
    calls: Vec<String>,
    /// What the names of the types do not say.
    places: BTreeMap<String, String>,
}

impl Default for Sheet {
    /// A new form. Whoever grants authority says so, and the Kit never does.
    fn default() -> Self {
        let mut sheet = Self {
            values: BTreeMap::new(),
            calls: Vec::new(),
            places: BTreeMap::new(),
        };
        sheet.start(OUTBOUND, "");
        sheet
    }
}

impl Sheet {
    fn start(&mut self, kind: &str, owner: &str) {
        for field in form::fields(kind) {
            let value = match field.name {
                // The program already names the inputs of a call.
                "inputs" => input_type(owner),
                _ if field.start == "?" => continue,
                _ => field.start.into(),
            };
            self.values.insert(whole(owner, field.name), value);
        }
    }

    /// Let one value in, or say what is wrong with it. A place that the name says
    /// already is none, so nobody can write one contract in two ways.
    pub fn set(&mut self, name: &str, value: &str) -> Res<()> {
        let value = form::judge(name, value)?;
        let owner = name.split_once('.').map_or("", |(owner, _)| owner);
        if types::nominal(owner) {
            match form::usual(name).as_ref() == Some(&value) {
                true => self.places.remove(name),
                false => self.places.insert(name.into(), value),
            };
            return Ok(());
        }
        if !owner.is_empty() {
            self.add(owner);
        }
        self.values.insert(name.into(), value);
        Ok(())
    }

    /// A call as nobody has filled it yet.
    pub fn add(&mut self, call: &str) {
        if let Err(at) = self
            .calls
            .binary_search_by(|known| known.as_str().cmp(call))
        {
            self.calls.insert(at, call.into());
            self.start(CALL, call);
        }
    }

    /// Put one value back as it was in `before`. A call that nobody had given
    /// goes with its last value.
    pub fn restore(&mut self, name: &str, before: &Self) {
        let back = |own: &mut BTreeMap<_, _>, old: &BTreeMap<String, String>| {
            match old.get(name) {
                Some(old) => own.insert(name.to_owned(), old.clone()),
                None => own.remove(name),
            };
        };
        back(&mut self.places, &before.places);
        let owner = name.split_once('.').map_or("", |(owner, _)| owner);
        if types::nominal(owner) {
            return;
        }
        let new = !owner.is_empty() && !before.calls.iter().any(|call| call == owner);
        if !new {
            return back(&mut self.values, &before.values);
        }
        let mut blank = before.clone();
        blank.add(owner);
        back(&mut self.values, &blank.values);
        let same = |field: &form::Field| {
            let name = whole(owner, field.name);
            self.values.get(&name) == blank.values.get(&name)
        };
        if form::fields(CALL).iter().all(same) {
            self.remove(owner);
        }
    }

    pub fn remove(&mut self, call: &str) -> bool {
        let known = self.calls.len();
        self.calls.retain(|own| own != call);
        self.values
            .retain(|name, _| name.split_once('.').is_none_or(|(owner, _)| owner != call));
        self.calls.len() < known
    }

    /// Take a place out that the types do not have.
    pub fn forget(&mut self, place: &str) {
        self.places.remove(place);
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        let value = self.values.get(name).or_else(|| self.places.get(name));
        value.map(String::as_str)
    }

    pub fn calls(&self) -> &[String] {
        &self.calls
    }

    pub fn places(&self) -> &BTreeMap<String, String> {
        &self.places
    }

    /// Every name in the order of the form: the destination, its calls, and what
    /// the types leave out. An open field is there without a value.
    pub fn rows(&self) -> Vec<(String, &'static form::Field, Option<&str>)> {
        let fields = |kind: &str, owner: &str| -> Vec<_> {
            let row = |field: &'static form::Field| {
                let name = whole(owner, field.name);
                let value = self.values.get(&name).map(String::as_str);
                (name, field, value)
            };
            form::fields(kind).iter().map(row).collect()
        };
        let mut rows = fields(OUTBOUND, "");
        rows.extend(self.calls.iter().flat_map(|call| fields(CALL, call)));
        rows.extend(self.places.iter().map(|(name, at)| {
            let field = form::about(name).expect("judged when it came in");
            (name.clone(), field, Some(at.as_str()))
        }));
        rows
    }
}

fn whole(owner: &str, field: &str) -> String {
    match owner {
        "" => field.into(),
        call => format!("{call}.{field}"),
    }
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
}

/// The one spelling of a form: this Kit's definition, and the value that the
/// sheet has for each field of it.
pub fn write(name: &str, sheet: &Sheet) -> Vec<u8> {
    let fields = |kind: &str, owner: Option<&str>| -> Vec<Told> {
        let told = |field: &form::Field| Told {
            name: field.name.into(),
            takes: field.takes(),
            approval: field.sealed,
            details: field.details.into(),
            example: field.example.into(),
            value: owner.and_then(|owner| Some(sheet.get(&whole(owner, field.name))?.to_owned())),
        };
        form::fields(kind).iter().map(told).collect()
    };
    let call = |call: &String| OneCall {
        name: call.clone(),
        fields: fields(CALL, Some(call)),
    };
    let place = |(name, value): (&String, &String)| OnePlace {
        name: name.clone(),
        value: value.clone(),
    };
    let whole = Whole {
        name: name.into(),
        fields: fields(OUTBOUND, Some("")),
        calls: sheet.calls.iter().map(call).collect(),
        types: fields("types", None),
        places: sheet.places.iter().map(place).collect(),
    };
    let mut out = MAGIC.to_vec();
    out.extend(serde_json::to_vec(&whole).expect("strings"));
    out.extend(digest(&out));
    out
}

/// The destination and the values of a file, if these are the bytes that the Kit
/// writes for them.
pub fn read(bytes: &[u8]) -> Option<(String, Sheet)> {
    let body = bytes.get(MAGIC.len()..bytes.len().checked_sub(MARK)?)?;
    let file: Whole = serde_json::from_slice(body).ok()?;
    let mut sheet = Sheet::default();
    let give = |sheet: &mut Sheet, owner: &str, fields: Vec<Told>| {
        let mut given = fields.into_iter().filter_map(|f| Some((f.name, f.value?)));
        given.try_for_each(|(name, value)| sheet.set(&whole(owner, &name), &value).ok())
    };
    give(&mut sheet, "", file.fields)?;
    for call in file.calls {
        give(&mut sheet, &call.name, call.fields)?;
        if form::plain(&call.name) {
            sheet.add(&call.name);
        }
    }
    for place in file.places {
        sheet.set(&place.name, &place.value).ok()?;
    }
    let name = Some(file.name).filter(|name| form::plain(name))?;
    (write(&name, &sheet) == bytes).then_some((name, sheet))
}

/// A form with some of its values changed, for the tests.
#[cfg(test)]
pub fn given(values: &[(&str, &str)]) -> Sheet {
    let mut sheet = Sheet::default();
    for (name, value) in values {
        let set = sheet.set(name, value);
        assert!(set.is_ok(), "{name}={value}");
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn sample() -> Sheet {
        given(&[
            ("host", "localhost"),
            ("charge.method", "POST"),
            ("Charge.order", "metadata.order"),
            ("Status.Failed", "not-paid"),
        ])
    }

    fn signed(text: &str) -> Vec<u8> {
        let body = [&MAGIC[..], text.as_bytes()].concat();
        [&body[..], &digest(&body)].concat()
    }

    /// Whatever changes, it is no form: a byte, a missing end, one more line.
    #[test]
    fn a_changed_byte_makes_it_no_form() {
        let bytes = write("gateway", &sample());
        assert_eq!(read(&bytes), Some(("gateway".into(), sample())));
        for at in 0..bytes.len() {
            let mut other = bytes.clone();
            other[at] ^= 0x20;
            assert_eq!(read(&other), None, "byte {at}");
        }
        for end in [0, 8, 40, bytes.len() - 1] {
            assert_eq!(read(&bytes[..end]), None, "{end} bytes");
        }
        assert_eq!(read(&[bytes.clone(), vec![b'\n']].concat()), None);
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

    const WORDS: [&str; 18] = [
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
        "order",
        "by",
        "header x-key",
        "type",
    ];

    const NAMES: [&str; 14] = [
        "host",
        "port",
        "fixed",
        "keep",
        "charge.method",
        "charge.accept",
        "charge.inputs",
        "charge.refuse",
        "find_all.reply",
        "find_all.path",
        "Charge.order",
        "Datum.by",
        "Status.Failed",
        "Datum.Note.text",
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
                1 => drop(all.remove(dice.of(&["name", "takes", "fields", "value"]))),
                _ => drop(all.insert(dice.of(&["name", "value", "details"]).into(), word.into())),
            },
            Value::Array(all) if !all.is_empty() => {
                let (i, j) = (dice.roll(all.len()), dice.roll(all.len()));
                match dice.roll(6) {
                    0 => all.swap(i, j),
                    1 => drop(all.remove(i)),
                    2 => all.push(all[i].clone()),
                    3 => all.clear(),
                    4 => all.truncate(i),
                    _ => all[i] = all[j].clone(),
                }
            }
            Value::Array(all) => {
                let (name, value) = (dice.of(&NAMES), word);
                all.push(serde_json::json!({"name":name,"value":value}));
            }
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

    /// A form that is read is the one that the Kit writes when somebody gives it
    /// the same values one by one. Nothing else of a file is believed.
    #[test]
    fn a_forged_file_is_no_form_or_one_that_the_kit_could_have_written() {
        let mut dice = Dice(20261223);
        let (mut refused, mut passed) = (0, 0);
        for round in 0..4_000 {
            let mut sheet = Sheet::default();
            for _ in 0..dice.roll(12) {
                let (name, example) = (dice.of(&NAMES), dice.of(&WORDS));
                let _ = sheet.set(name, example);
                let field = form::about(name).unwrap();
                if dice.roll(2) == 0 {
                    let _ = sheet.set(name, field.example);
                }
            }
            let bytes = write("gateway", &sheet);
            assert_eq!(read(&bytes), Some(("gateway".into(), sheet)), "{round}");
            let body = &bytes[MAGIC.len()..bytes.len() - MARK];
            let mut whole: Value = serde_json::from_slice(body).unwrap();
            for _ in 0..=dice.roll(2) {
                forge(&mut dice, &mut whole);
            }
            // The struct gives the keys an order of their own, so a file that went
            // through a map comes back by the values alone.
            let Ok(ordered) = serde_json::from_value::<Whole>(whole.clone()) else {
                refused += 1;
                assert_eq!(read(&signed(&whole.to_string())), None, "{round}");
                continue;
            };
            let forged = signed(&serde_json::to_string(&ordered).unwrap());
            let Some((name, sheet)) = read(&forged) else {
                refused += 1;
                continue;
            };
            passed += 1;
            let mut again = Sheet::default();
            for (name, _, value) in sheet.rows() {
                if let Some(value) = value {
                    assert!(again.set(&name, value).is_ok(), "{round} {name}");
                }
            }
            for call in sheet.calls() {
                again.add(call);
            }
            assert_eq!(write(&name, &again), forged, "{round}");
        }
        assert!(refused > 2_000 && passed > 75, "{refused} {passed}");
    }

    /// One spelling of the same values: no space, no escape, no other order, no
    /// place that the name says already, and no list of its own.
    #[test]
    fn the_same_values_in_other_bytes_are_no_form() {
        let bytes = write("gateway", &sample());
        let body = &bytes[MAGIC.len()..bytes.len() - MARK];
        let text = std::str::from_utf8(body).unwrap();
        assert_eq!(read(&signed(text)), Some(("gateway".into(), sample())));
        let places = "\"places\":[";
        for (from, to) in [
            ("{\"name\"", "{ \"name\""),
            ("localhost", "\\u006cocalhost"),
            ("\"value\":null}", "\"value\":null,\"value\":null}"),
            ("\"calls\":[", "\"note\":1,\"calls\":["),
            (
                places,
                "\"places\":[{\"name\":\"Charge.id\",\"value\":\"id\"},",
            ),
            (
                places,
                "\"places\":[{\"name\":\"Charge.by\",\"value\":\"header x-a\"},",
            ),
            (
                places,
                "\"places\":[{\"name\":\"type.id\",\"value\":\"a\"},",
            ),
        ] {
            let other = text.replacen(from, to, 1);
            assert_ne!(other, text, "{from}");
            assert_eq!(read(&signed(&other)), None, "{to}");
        }
        // A list without its last field, or without any.
        let (before, _) = text.split_once("{\"name\":\"host\"").unwrap();
        let (_, after) = text.split_once("],\"calls\"").unwrap();
        for other in [format!("{before}],\"calls\"{after}"), {
            let (start, last) = text.rsplit_once(",{\"name\":\"refuse\"").unwrap();
            format!("{start}{}", &last[last.find("]}").unwrap()..])
        }] {
            assert_eq!(read(&signed(&other)), None, "{other}");
        }
    }

    /// Somebody takes a value back, and the form is as it was.
    #[test]
    fn a_value_that_is_taken_back_leaves_nothing() {
        let before = sample();
        for (name, value) in [
            ("host", "pay.example.test"),
            ("port", "1"),
            ("keep", "request-id"),
            ("charge.path", "/v1"),
            ("find.path", "/v1"),
            ("Charge.order", "order"),
            ("Charge.id", "a.b"),
        ] {
            let mut sheet = before.clone();
            assert!(sheet.set(name, value).is_ok());
            assert_ne!(sheet, before, "{name}");
            sheet.restore(name, &before);
            assert_eq!(sheet, before, "{name}");
        }
    }
}
