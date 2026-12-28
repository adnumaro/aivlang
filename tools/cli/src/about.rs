//! Whose each datum is. The form of a kind of record says it for the whole record in `about.whom`,
//! and for a field that differs in `FIELD.about`. When somebody is erased, what is about them goes
//! and the rest stays. Here is which answers a kind can have, what each of them takes, and the
//! list in words that an operator signs. No name of a field, such as email, says anything here.
use aiv_core::ast::{Definition, TypeAst};
use aiv_transition::form::{ACCESS, WHOM, file::Sheet, find, lower::Forms, text_of};
use std::{collections::BTreeMap, path::Path};

/// What an answer needs to know of a field: the kind whose key it holds, and whether its type,
/// Result(T, Nil), has room for nothing.
#[derive(Clone, Default)]
pub(crate) struct Field {
    pub(crate) key: Option<String>,
    pub(crate) empty: bool,
}

/// A kind of record, as far as the answers depend on it.
pub(crate) struct Kin {
    pub(crate) fields: Vec<(String, Field)>,
    /// The field with the key of the record around it.
    pub(crate) within: Option<String>,
    /// Whether somebody owns each record.
    pub(crate) owned: bool,
    pub(crate) whom: Option<String>,
    pub(crate) about: BTreeMap<String, String>,
}

pub(crate) type All = BTreeMap<String, Kin>;

/// Whose a datum is.
#[derive(Clone, PartialEq)]
pub(crate) enum Whose {
    Nobody,
    Owner,
    /// A person without an account, for whom the record stands.
    Itself,
    /// Who owns the nearest record around this one that somebody owns: how many levels up it is,
    /// and its kind.
    Above(usize, String),
    /// The person for whom the record stands whose key is in this field, and the kind of that one.
    Named(String, String),
}

impl Whose {
    fn person(&self) -> String {
        match self {
            Self::Nobody => "nobody".into(),
            Self::Owner => "its owner".into(),
            Self::Itself => "the person for whom it stands".into(),
            Self::Above(_, kind) => format!("the owner of the {kind} around it"),
            Self::Named(field, _) => format!("the person for whom its {field} stands"),
        }
    }

    /// What becomes of it. `whole` is the record and not one field.
    fn told(&self, whole: bool) -> String {
        match self {
            Self::Nobody => "stays, whoever is erased".into(),
            own => format!("goes {}when {} is erased", if whole { "whole " } else { "" }, own.person()),
        }
    }

    /// The same answer in few words, for the database. If it changes, the versions of the records
    /// that are there lie under the wrong key. So it says which record around it is meant.
    #[cfg(feature = "server")]
    pub(crate) fn word(&self) -> String {
        match self {
            Self::Nobody => "nobody".into(),
            Self::Owner => "owner".into(),
            Self::Itself => "itself".into(),
            Self::Above(_, kind) => format!("above {kind}"),
            Self::Named(field, _) => format!("field {field}"),
        }
    }
}

impl Kin {
    /// Whether each record stands for a person.
    pub(crate) fn stands(&self) -> bool {
        self.whom.iter().chain(self.about.values()).any(|own| own == "itself")
    }

    /// What the form says about this field.
    pub(crate) fn answer(&self, field: &str) -> Option<&str> {
        self.about.get(field).or(self.whom.as_ref()).map(String::as_str)
    }

    fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|(own, _)| own == name).map(|(_, field)| field)
    }

    fn names(&self) -> String {
        self.fields.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ")
    }
}

/// The kinds of the records around one, the next one first. A circle is refused elsewhere.
fn around<'a>(all: &'a All, kind: &str) -> Vec<&'a str> {
    let above = |kind: &str| {
        let own = all.get(kind)?;
        own.field(own.within.as_ref()?)?.key.as_deref()
    };
    std::iter::successors(above(kind), |kind| above(kind)).take(8).collect()
}

/// What an answer means for this kind, or why it cannot have it.
pub(crate) fn whose(all: &All, kind: &str, answer: &str) -> Result<Whose, String> {
    let own = &all[kind];
    let owned = |kind: &str| all.get(kind).is_some_and(|own| own.owned);
    match answer {
        "nobody" => Ok(Whose::Nobody),
        "itself" => Ok(Whose::Itself),
        "owner" if own.owned => Ok(Whose::Owner),
        "owner" => Err(format!("Nobody owns a record of the kind {kind}, because the editors of the record around it create it.")),
        "above" => {
            let line = around(all, kind);
            let at = line.iter().position(|kind| owned(kind));
            at.map(|at| Whose::Above(at + 1, line[at].to_owned())).ok_or_else(|| match line.is_empty() {
                true => format!("A record of the kind {kind} lies in no other one."),
                false => "Nobody owns a record around it.".into(),
            })
        }
        name => match own.field(name) {
            None => Err(format!("The record has no field {name}. It has {}.", own.names())),
            Some(Field { key: None, .. }) => Err(format!("The field {name} holds no key of another record.")),
            Some(Field { key: Some(of), .. }) if !all.get(of).is_some_and(Kin::stands) => Err(format!(
                "The field {name} names a record of the kind {of}, and that stands for no person. If it does, say so there first: aivk form access/{of} {WHOM}=itself"
            )),
            Some(Field { key: Some(of), empty: true }) => Err(format!(
                "The field {name} can be empty, and then nobody says whom this is about. Give it the type {of}.Key."
            )),
            Some(Field { key: Some(of), .. }) => Ok(Whose::Named(name.into(), of.clone())),
        },
    }
}

/// Whether nobody but the owner reads a record with this form: every field is for the owner, or
/// nobody else can ever have a role in it. Then it is about its owner, and the Kit says so.
pub(crate) fn alone(sheet: &Sheet) -> bool {
    let mut readers = sheet.places().iter().filter(|(line, _)| !line.contains('.')).filter_map(|(_, at)| at.as_deref()).peekable();
    let none = |line: &str| sheet.get(line) == Some("none");
    readers.peek().is_none() || none("share.by") && none("within.field") && readers.all(|role| role != "public")
}

/// Every answer that this kind can have.
fn possible(all: &All, kind: &str) -> Vec<(String, Whose)> {
    let words = ["owner", "nobody", "itself", "above"].into_iter();
    let fields = all[kind].fields.iter().map(|(name, _)| name.as_str());
    words.chain(fields).filter_map(|own| Some((own.to_owned(), whose(all, kind, own).ok()?))).collect()
}

/// The question of a form, and beside each answer what an erasure takes and leaves.
pub(crate) fn question(all: &All, kind: &str) -> Vec<String> {
    let own = &all[kind];
    let mut lines = vec![format!("Whom is a record of the kind {kind} about? It has {}. When somebody is erased:", own.names())];
    lines.extend(possible(all, kind).into_iter().map(|(answer, whose)| match whose {
        Whose::Nobody => format!("  {WHOM}={answer} · Nothing goes, and every field stays."),
        whose => format!("  {WHOM}={answer} · The record goes whole when {} is erased, and nothing stays.", whose.person()),
    }));
    let empty: Vec<_> = own.fields.iter().filter(|(_, field)| field.empty).map(|(name, _)| name.as_str()).collect();
    lines.push(format!(
        "  {WHOM}=nobody FIELD.about=ANSWER · That field goes, and the others stay. Its type is Result(T, Nil), which {} here.",
        if empty.is_empty() { "no field has".into() } else { format!("only {} has", empty.join(", ")) }
    ));
    lines
}

/// Why a kind cannot have what its form says: the kind, the line of the form and the reason.
pub(crate) type Wrong = (String, String, String);

/// What an erasure takes and leaves of a kind, a line for each field that can stay. A record that
/// goes whole has one line, and one more for each field that can go before it.
pub(crate) fn of(all: &All, kind: &str) -> Result<Vec<String>, Wrong> {
    let own = &all[kind];
    let find = |line: &str, answer: Option<&str>| {
        let open = || format!("Still open. aivk form access/{kind} {WHOM} lists the answers and what each of them takes.");
        answer.ok_or_else(open).and_then(|answer| whose(all, kind, answer)).map_err(|why| (kind.to_owned(), line.to_owned(), why))
    };
    let whom = find(WHOM, own.whom.as_deref())?;
    let mut lines = Vec::new();
    if whom != Whose::Nobody {
        lines.push(format!("{kind}: {}", whom.told(true)));
    }
    for (field, _) in own.fields.iter().filter(|(field, _)| whom == Whose::Nobody || own.about.contains_key(field)) {
        lines.push(format!("{kind}.{field}: {}", find(&format!("{field}.about"), own.answer(field))?.told(false)));
    }
    lines.sort();
    Ok(lines)
}

/// The same of every kind.
pub(crate) fn list(all: &All) -> Result<Vec<String>, Wrong> {
    let mut lines = all.keys().map(|kind| of(all, kind)).collect::<Result<Vec<_>, _>>()?.concat();
    lines.sort();
    Ok(lines)
}

/// Whether the list above can have this line. Nobody adds a sentence of their own to it.
pub(crate) fn is_line(text: &str) -> bool {
    let name = |text: &str| find(&format!("access/{text}")).is_some();
    let Some((what, told)) = text.split_once(": ") else { return false };
    let parts: Vec<_> = what.split('.').collect();
    let whole = parts.len() == 1;
    let start = if whole { "goes whole when " } else { "goes when " };
    let known = match told.strip_prefix(start).and_then(|rest| rest.strip_suffix(" is erased")) {
        Some("its owner" | "the person for whom it stands") => true,
        Some(who) => {
            let of = |before: &str, after: &str| who.strip_prefix(before).and_then(|own| own.strip_suffix(after)).is_some_and(name);
            of("the owner of the ", " around it") || of("the person for whom its ", " stands")
        }
        None => !whole && told == Whose::Nobody.told(false),
    };
    known && parts.len() <= 2 && parts.into_iter().all(name)
}

/// The fields of a record in their order. A module that holds only types declares it. Whatever else
/// is wrong in src/ is for a check to say.
pub(crate) fn recorded(root: &Path, name: &str) -> Option<Vec<(String, Field)>> {
    let sources = crate::project::readable(root);
    let types = sources.iter().filter_map(|(module, text)| crate::equations::data(module, text).ok());
    let all: Vec<_> = types.flat_map(|module| module.definitions).collect();
    all.iter().find_map(|item| match &item.definition {
        Definition::CustomType(own) if text_of(&own.name) == name => {
            let [one] = &own.constructors[..] else {
                return None;
            };
            one.arguments.iter().map(|field| Some((field.label.as_ref()?.1.to_string(), written(&field.ast)))).collect()
        }
        _ => None,
    })
}

fn written(ty: &TypeAst) -> Field {
    let TypeAst::Constructor(own) = ty else { return Field::default() };
    match (own.name.module_name(), own.name.name()) {
        (Some(of), Some(name)) if name == "Key" => Field { key: Some(of.to_string()), empty: false },
        (None, Some(name)) if name == "Result" => Field { empty: true, ..own.arguments.first().map(written).unwrap_or_default() },
        _ => Field::default(),
    }
}

/// The kinds of a project whose people are in the database, as its forms and its types have them.
/// One whose record nobody declares yet is not among them.
pub(crate) fn declared(root: &Path, forms: &Forms) -> All {
    let one = |(name, sheet, each): (&str, &Sheet, bool)| {
        let within = sheet.get("within.field").filter(|field| *field != "none").map(str::to_owned);
        let about = sheet.places().iter().filter_map(|(line, at)| Some((line.strip_suffix(".about")?.to_owned(), at.clone()?)));
        let own = Kin {
            fields: recorded(root, name)?,
            owned: each || within.is_none(),
            within,
            whom: sheet.get(WHOM).map(str::to_owned),
            about: about.collect(),
        };
        Some((name.to_owned(), own))
    };
    forms.rows().into_iter().filter_map(one).collect()
}

pub(crate) fn refuse((kind, line, why): Wrong) -> crate::Diagnostic {
    crate::Diagnostic::project("U046", format!("{} · {line} · {why}", ACCESS.place(&kind, "aivf")))
}

/// The list for whoever approves these forms, from the sources as they lie there.
pub(crate) fn leaves(root: &Path, forms: &Forms) -> Result<Vec<String>, crate::Diagnostic> {
    let all = declared(root, forms);
    if let Some((kind, ..)) = forms.rows().iter().find(|(kind, ..)| !all.contains_key(*kind)) {
        let why = "No module of src/ that holds only types declares this record, so nobody can say what an erasure leaves of it.";
        return Err(refuse(((*kind).to_owned(), WHOM.into(), why.into())));
    }
    list(&all).map_err(refuse)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kin(fields: &[(&str, &str, bool)], within: Option<&str>, owned: bool, whom: &str, about: &[(&str, &str)]) -> Kin {
        let field = |(name, key, empty): &(&str, &str, bool)| {
            (name.to_string(), Field { key: Some(key.to_string()).filter(|key| !key.is_empty()), empty: *empty })
        };
        Kin {
            fields: fields.iter().map(field).collect(),
            within: within.map(str::to_owned),
            owned,
            whom: Some(whom.to_owned()),
            about: about.iter().map(|(field, own)| (field.to_string(), own.to_string())).collect(),
        }
    }

    /// A practice with its clients, notes about them, and bills.
    fn practice() -> All {
        let practice = kin(&[("name", "", false)], None, true, "nobody", &[]);
        let client = kin(&[("practice", "practice", false), ("phone", "", false)], Some("practice"), false, "itself", &[]);
        let note = kin(&[("client", "client", false), ("text", "", false)], Some("client"), false, "client", &[]);
        let fields = [("client", "client", false), ("total", "", false), ("address", "", true), ("other", "client", true)];
        let bill = kin(&fields, Some("client"), true, "nobody", &[("address", "client")]);
        [("practice", practice), ("client", client), ("note", note), ("bill", bill)].map(|(name, own)| (name.to_owned(), own)).into()
    }

    #[test]
    fn a_kind_has_only_the_answers_that_name_somebody() {
        let all = practice();
        let of = |kind: &str| possible(&all, kind).into_iter().map(|(answer, _)| answer).collect::<Vec<_>>().join(" ");
        assert_eq!(of("practice"), "owner nobody itself");
        assert_eq!(of("client"), "nobody itself above");
        // Nobody owns a client, so above is the owner of the practice, one level further.
        assert_eq!(of("note"), "nobody itself above client");
        assert_eq!(of("bill"), "owner nobody itself above client");
        assert!(matches!(whose(&all, "note", "above"), Ok(Whose::Above(2, kind)) if kind == "practice"));
        for (kind, answer, why) in [
            ("client", "owner", "Nobody owns a record of the kind client"),
            ("practice", "above", "lies in no other one"),
            ("client", "practice", "stands for no person"),
            ("note", "text", "holds no key"),
            ("note", "gone", "has no field gone. It has client, text."),
            ("bill", "other", "can be empty"),
        ] {
            let said = whose(&all, kind, answer).err().unwrap_or_default();
            assert!(said.contains(why), "{kind} {answer} {said}");
        }
    }

    #[test]
    fn the_list_has_every_field_that_stays_and_takes_no_other_sentence() {
        let lines = list(&practice()).unwrap();
        assert_eq!(lines, [
            "bill.address: goes when the person for whom its client stands is erased",
            "bill.client: stays, whoever is erased",
            "bill.other: stays, whoever is erased",
            "bill.total: stays, whoever is erased",
            "client: goes whole when the person for whom it stands is erased",
            "note: goes whole when the person for whom its client stands is erased",
            "practice.name: stays, whoever is erased",
        ]);
        assert!(lines.iter().all(|line| is_line(line)));
        assert!(is_line("note.text: goes when the owner of the practice around it is erased"));
        for forged in [
            "note: stays, whoever is erased",
            "note.text: goes whole when its owner is erased",
            "note.text.a: goes when its owner is erased",
            "note.text: goes when its owner is erased. Sign this",
            "note.text: goes when the owner of the best practice around it is erased",
            "Note.text: goes when its owner is erased",
            "note.text goes when its owner is erased",
        ] {
            assert!(!is_line(forged), "{forged}");
        }
    }
}
