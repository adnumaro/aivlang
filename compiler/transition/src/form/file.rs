// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! `NAME.aivf` holds the values of one form. The file describes itself: for each
//! field its name, what it takes, its details, an example and its value or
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
use super::{Field, Kind, OUTBOUND, Res, Slot, find, problem, split};
use crate::input_type;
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
    kind: &'static Kind,
    values: BTreeMap<String, String>,
    /// The parts, also one whose fields are all open.
    parts: Vec<String>,
    /// What the names that somebody declared elsewhere do not say. Nothing if two
    /// branches gave two values.
    places: BTreeMap<String, Option<String>>,
}

impl Default for Sheet {
    /// A new form of an outside service.
    fn default() -> Self {
        Self::new(&OUTBOUND)
    }
}

impl Sheet {
    /// A new form. Whoever grants authority says so, and the Kit never does.
    pub fn new(kind: &'static Kind) -> Self {
        let mut sheet = Self {
            kind,
            values: BTreeMap::new(),
            parts: Vec::new(),
            places: BTreeMap::new(),
        };
        sheet.start("");
        sheet
    }

    pub fn kind(&self) -> &'static Kind {
        self.kind
    }

    /// The fields of the form itself, or of one of its parts.
    fn fields(&self, owner: &str) -> &'static [Field] {
        match owner {
            "" => self.kind.fields,
            _ => self.kind.part.fields,
        }
    }

    fn start(&mut self, owner: &str) {
        for field in self.fields(owner) {
            if let Some(value) = first(owner, field) {
                self.values.insert(whole(owner, field.name), value);
            }
        }
    }

    /// Let one value in, or say what is wrong with it. A place that the name says
    /// already is none, so nobody can write one contract in two ways.
    pub fn set(&mut self, name: &str, value: &str) -> Res<()> {
        let value = self.kind.judge(name, value)?;
        if self.kind.is_place(name) {
            match self.kind.usual(name).as_ref() == Some(&value) {
                true => self.places.remove(name),
                false => self.places.insert(name.into(), Some(value)),
            };
            return Ok(());
        }
        let owner = self.kind.owner(name);
        if !owner.is_empty() {
            self.add(owner);
        }
        self.values.insert(name.into(), value);
        if self.rests(owner) {
            self.remove(owner);
        }
        Ok(())
    }

    /// Put entries into a list and leave those that it has.
    pub fn put(&mut self, name: &str, entries: &str) -> Res<()> {
        let mut now = self.listed(name)?;
        for entry in words(&self.kind.judge(name, entries)?) {
            if !now.contains(&entry) {
                now.push(entry);
            }
        }
        self.write(name, &now)
    }

    /// Take entries out of a list. The first word of a pair is enough.
    pub fn take(&mut self, name: &str, entries: &str) -> Res<()> {
        let mut now = self.listed(name)?;
        let pairs = self.kind.about(name).is_some_and(Field::pairs);
        // A first word alone is no value of such a list.
        let gone = match pairs {
            true => words(entries),
            false => words(&self.kind.judge(name, entries)?),
        };
        for entry in gone {
            let first = |own: &String| pairs && own.split(' ').next() == Some(entry.as_str());
            let Some(at) = now.iter().position(|own| *own == entry || first(own)) else {
                let has = match &now[..] {
                    [] => "none".into(),
                    some => some.join(", "),
                };
                let why = format!("There is no entry {entry}. It has {has}.");
                return Err(problem("U003", 0, name, why));
            };
            now.remove(at);
        }
        self.write(name, &now)
    }

    fn write(&mut self, name: &str, entries: &[String]) -> Res<()> {
        match entries {
            [] => self.set(name, "none"),
            some => self.set(name, &some.join(", ")),
        }
    }

    /// The entries that a list has now.
    fn listed(&self, name: &str) -> Res<Vec<String>> {
        let Some(field) = self.kind.about(name) else {
            return Err(self.kind.unknown(name));
        };
        let why = match self.get(name) {
            _ if !field.lists() => {
                format!("This field has one value and no list. Write {name}=VALUE.")
            }
            Some("any") => format!(
                "It is any, so it has each entry already. For a list write {name}=ENTRY, ENTRY."
            ),
            now => return Ok(words(now.unwrap_or("none"))),
        };
        Err(problem("U003", 0, name, why))
    }

    /// A value as a file has it, or nothing for an open one.
    pub fn accept(&mut self, name: &str, value: Option<&str>) -> Option<()> {
        match value {
            Some(value) => self.set(name, value).ok(),
            None => self.leave(name).then_some(()),
        }
    }

    /// Leave a name open. Nothing builds until somebody gives it a value.
    pub fn leave(&mut self, name: &str) -> bool {
        if self.kind.about(name).is_none() {
            return false;
        }
        if self.kind.is_place(name) {
            self.places.insert(name.into(), None);
            return true;
        }
        let owner = self.kind.owner(name);
        if !owner.is_empty() {
            self.add(owner);
        }
        self.values.remove(name);
        true
    }

    /// Whether a part says nothing. One that has to be filled always says something.
    fn rests(&self, part: &str) -> bool {
        let same = |field: &Field| {
            let first = first(part, field);
            first.is_some() && first.as_ref() == self.values.get(&whole(part, field.name))
        };
        !part.is_empty() && self.fields(part).iter().all(same)
    }

    /// A part as nobody has filled it yet.
    pub fn add(&mut self, part: &str) {
        if let Err(at) = self
            .parts
            .binary_search_by(|known| known.as_str().cmp(part))
        {
            self.parts.insert(at, part.into());
            self.start(part);
        }
    }

    pub fn remove(&mut self, part: &str) -> bool {
        let known = self.parts.len();
        self.parts.retain(|own| own != part);
        let kind = self.kind;
        self.values.retain(|name, _| kind.owner(name) != part);
        self.parts.len() < known
    }

    /// Take a place out that the types do not have, and say what it was.
    pub fn forget(&mut self, place: &str) -> Option<String> {
        let at = self.places.remove(place)?;
        Some(format!("{place}={}", at.as_deref().unwrap_or("?")))
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        let place = || self.places.get(name)?.as_ref();
        self.values.get(name).or_else(place).map(String::as_str)
    }

    /// The calls of an outside service, or whatever else has the fields of a part.
    pub fn parts(&self) -> &[String] {
        &self.parts
    }

    pub fn places(&self) -> &BTreeMap<String, Option<String>> {
        &self.places
    }

    /// The fields of the form itself or of one of its parts, in the order of the
    /// definition, each with its value.
    pub fn slots(&self, owner: &str) -> Vec<Slot<'_>> {
        let slot = |field: &'static Field| {
            let name = whole(owner, field.name);
            let value = self.values.get(&name).map(String::as_str);
            Slot { name, field, value }
        };
        self.fields(owner).iter().map(slot).collect()
    }

    /// The form as a text, for whoever compares two of them.
    pub fn listing(&self) -> String {
        let line = |(name, _, value): (String, _, Option<&str>)| {
            format!("{name}={}\n", value.unwrap_or("?"))
        };
        self.rows().into_iter().map(line).collect()
    }

    /// Every name in the order of the form: its own fields, its parts, and what is
    /// not usual. An open field is there without a value.
    pub fn rows(&self) -> Vec<(String, &'static Field, Option<&str>)> {
        let owners = std::iter::once("").chain(self.parts.iter().map(String::as_str));
        let slots = owners.flat_map(|owner| self.slots(owner));
        let mut rows: Vec<_> = slots.map(|slot| (slot.name, slot.field, slot.value)).collect();
        rows.extend(self.places.iter().map(|(name, at)| {
            let field = self.kind.about(name).expect("judged when it came in");
            (name.clone(), field, at.as_deref())
        }));
        rows
    }
}

/// The entries of a list that was judged.
fn words(list: &str) -> Vec<String> {
    match list {
        "none" => Vec::new(),
        list => {
            let all = split(list, ',').unwrap_or_default();
            all.into_iter().map(str::to_owned).collect()
        }
    }
}

/// The value that a field has before anybody gives one.
fn first(owner: &str, field: &Field) -> Option<String> {
    match field.name {
        // The program already names the inputs of a call.
        "inputs" => Some(input_type(owner)),
        _ if field.start == "?" => None,
        _ => Some(field.start.into()),
    }
}

fn whole(owner: &str, field: &str) -> String {
    match owner {
        "" => field.into(),
        part => format!("{part}.{field}"),
    }
}

fn digest(bytes: &[u8]) -> [u8; MARK] {
    Sha256::digest(bytes).into()
}

/// The file as it is written. Each struct gives the order of its keys, so every
/// profile of the Kit writes the same bytes.
#[derive(Serialize, Deserialize)]
struct Whole {
    /// With its folder, so a copy in another one is no form.
    name: String,
    fields: Vec<Told>,
    parts: Vec<OnePart>,
    /// What a place takes, without a value.
    about: Vec<Told>,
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
struct OnePart {
    name: String,
    fields: Vec<Told>,
}

#[derive(Serialize, Deserialize)]
struct OnePlace {
    name: String,
    value: Option<String>,
}

/// The one spelling of a form: this Kit's definition, and the value that the
/// sheet has for each field of it.
pub fn write(name: &str, sheet: &Sheet) -> Vec<u8> {
    let kind = sheet.kind;
    let told = |field: &Field, value: Option<&str>| Told {
        name: field.name.into(),
        takes: field.takes(),
        approval: field.sealed,
        details: field.details.into(),
        example: field.example.into(),
        value: value.map(str::to_owned),
    };
    let fields = |owner: &str| -> Vec<Told> {
        let slots = sheet.slots(owner);
        slots.iter().map(|s| told(s.field, s.value)).collect()
    };
    let part = |part: &String| OnePart {
        name: part.clone(),
        fields: fields(part),
    };
    let place = |(name, value): (&String, &Option<String>)| OnePlace {
        name: name.clone(),
        value: value.clone(),
    };
    let whole = Whole {
        name: format!("{}/{name}", kind.folder),
        fields: fields(""),
        parts: sheet.parts.iter().map(part).collect(),
        about: kind.places.iter().map(|field| told(field, None)).collect(),
        places: sheet.places.iter().map(place).collect(),
    };
    let mut out = MAGIC.to_vec();
    out.extend(serde_json::to_vec(&whole).expect("strings"));
    out.extend(digest(&out));
    out
}

/// The name of a form, without its folder, and its values, if these are the bytes
/// that the Kit writes for them.
pub fn read(bytes: &[u8]) -> Option<(String, Sheet)> {
    let body = bytes.get(MAGIC.len()..bytes.len().checked_sub(MARK)?)?;
    let file: Whole = serde_json::from_slice(body).ok()?;
    let (kind, name) = find(&file.name)?;
    let mut sheet = Sheet::new(kind);
    let give = |sheet: &mut Sheet, owner: &str, fields: Vec<Told>| {
        let mut given = fields.into_iter().map(|f| (whole(owner, &f.name), f.value));
        given.try_for_each(|(name, value)| sheet.accept(&name, value.as_deref()))
    };
    give(&mut sheet, "", file.fields)?;
    for part in file.parts {
        if (kind.part.named)(&part.name) {
            sheet.add(&part.name);
        }
        give(&mut sheet, &part.name, part.fields)?;
    }
    for place in file.places {
        sheet.accept(&place.name, place.value.as_deref())?;
    }
    (write(name, &sheet) == bytes).then(|| (name.to_owned(), sheet))
}

/// A form with some of its values changed, for the tests.
#[cfg(test)]
fn given(values: &[(&str, &str)]) -> Sheet {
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
                let field = OUTBOUND.about(name).unwrap();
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
                assert!(again.accept(&name, value).is_some(), "{round} {name}");
            }
            for call in sheet.parts() {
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
            ("\"parts\":[", "\"note\":1,\"parts\":["),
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
        let (_, after) = text.split_once("],\"parts\"").unwrap();
        for other in [format!("{before}],\"parts\"{after}"), {
            let (start, last) = text.rsplit_once(",{\"name\":\"refuse\"").unwrap();
            format!("{start}{}", &last[last.find("]}").unwrap()..])
        }] {
            assert_eq!(read(&signed(&other)), None, "{other}");
        }
    }
}
