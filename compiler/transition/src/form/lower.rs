// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! From the forms of a project to the tables that `manifest` reads. So there is one
//! checker for a contract, and no person writes the tables. A service outside the
//! program needs its types and its recordings too, and `aivk` lowers it.
use super::{
    KINDS, OUTBOUND, Problem, QUEUE,
    file::{AIVF, Sheet},
    problem, store,
};
use crate::Diagnostic;
use std::{collections::BTreeMap, path::Path};
use toml::{Table, Value};

/// The forms of a project by their whole names, as queue/payment. Those of the
/// services outside are not among them.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Forms(BTreeMap<String, Sheet>);

/// What keeps a form from being one contract, and the file to correct.
pub struct Wrong {
    pub file: String,
    pub problem: Problem,
    /// Nobody has given it yet. Everything else is a mistake.
    pub open: bool,
}

impl<const N: usize> From<[(String, Sheet); N]> for Forms {
    fn from(all: [(String, Sheet); N]) -> Self {
        Self(all.into())
    }
}

impl Forms {
    pub fn read(root: &Path) -> Result<Self, Diagnostic> {
        let mut found = BTreeMap::new();
        for kind in KINDS.iter().filter(|kind| **kind != &OUTBOUND) {
            for (name, end) in store::names(root, kind)? {
                if end == AIVF
                    && let Some(sheet) = store::sheet(root, kind, &name)?
                {
                    found.insert(format!("{}/{name}", kind.folder), sheet);
                }
            }
        }
        Ok(Self(found))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Sheet)> {
        self.0.iter().map(|(name, sheet)| (name.as_str(), sheet))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The forms of one folder by their own names.
    fn of(&self, folder: &str) -> impl Iterator<Item = (&str, &Sheet)> {
        self.iter().filter_map(move |(name, sheet)| Some((own(folder, name)?, sheet)))
    }

    /// The tables of every contract, or everything that is open or wrong. `roles` says
    /// whether people reach the records of this program with a role.
    pub fn tables(&self, roles: bool) -> Result<Table, Vec<Wrong>> {
        let mut wrong = Vec::new();
        for (name, sheet) in self.iter() {
            let (_, own) = name.split_once('/').expect("a whole name");
            let file = sheet.kind().place(own, AIVF);
            let mut add = |problem, open| {
                let file = file.clone();
                wrong.push(Wrong { file, problem, open });
            };
            for (own, field, value) in sheet.rows() {
                if value.is_none() {
                    add(super::still_open(&own, field), true);
                }
            }
            for problem in (sheet.kind().fits)(sheet) {
                add(problem, false);
            }
        }
        let mut tables = Table::new();
        if let Some((name, sheet)) = self.only(QUEUE.folder, &mut wrong) {
            match queue(name, sheet, roles) {
                Ok(table) => drop(tables.insert("dispatch".into(), table.into())),
                Err(problem) => wrong.push(Wrong {
                    file: QUEUE.place(name, AIVF),
                    problem,
                    open: false,
                }),
            }
        }
        match wrong.is_empty() {
            true => Ok(tables),
            false => Err(wrong),
        }
    }

    /// The form of a kind of which a program has one.
    fn only(&self, folder: &str, wrong: &mut Vec<Wrong>) -> Option<(&str, &Sheet)> {
        let mut all = self.of(folder);
        let first = all.next()?;
        for (name, sheet) in all {
            let why = format!(
                "A program has one form in contracts/{folder}/, and {folder}/{} is there already.",
                first.0
            );
            wrong.push(Wrong {
                file: sheet.kind().place(name, AIVF),
                problem: problem("U002", 0, "", why),
                open: false,
            });
        }
        Some(first)
    }
}

fn own<'a>(folder: &str, whole: &'a str) -> Option<&'a str> {
    whole.strip_prefix(folder)?.strip_prefix('/')
}

/// A value that was given. An open one keeps the tables from being used at all.
fn text(sheet: &Sheet, name: &str) -> String {
    sheet.get(name).unwrap_or("").into()
}

fn list(sheet: &Sheet, name: &str) -> Vec<String> {
    match sheet.get(name) {
        None | Some("none") => Vec::new(),
        Some(all) => all.split(", ").map(str::to_owned).collect(),
    }
}

fn number(sheet: &Sheet, name: &str) -> Value {
    let number: i64 = text(sheet, name).parse().unwrap_or_default();
    number.into()
}

fn table(rows: impl IntoIterator<Item = (&'static str, Value)>) -> Table {
    let rows = rows.into_iter();
    rows.map(|(name, value)| (name.to_owned(), value)).collect()
}

/// The queue of the records of a program. The first state is the one that a person
/// may always write, so in a service with roles it has to be among `people`.
fn queue(name: &str, sheet: &Sheet, roles: bool) -> Result<Table, Problem> {
    let mut people = list(sheet, "people");
    if !roles && !people.is_empty() {
        let why = "This program has no roles, so it cannot tell a person from the queue. Write people=none, or give the record its roles in [access].";
        return Err(problem("U003", 0, "people", why));
    }
    let states = sheet.parts();
    let asks = |state: &&String| people.contains(state);
    let first = match states.iter().find(asks) {
        None if roles => {
            let why = format!(
                "It names no state that asks for a call, so nobody could ask for one. Add it, as aivk form queue/{name} people+={}.",
                states.first().map_or("STATE", String::as_str)
            );
            return Err(problem("U003", 0, "people", why));
        }
        None => states.first(),
        first => first,
    };
    let Some(first) = first.cloned() else {
        let why = format!(
            "No state yet. Give one its call, as aivk form queue/{name} Pending.send=shop.place."
        );
        return Err(problem("U001", 0, "", why));
    };
    people.retain(|state| *state != first);
    let exchange = |state: &str, step: &str| -> Option<Value> {
        let own = |field: &str| text(sheet, &format!("{state}.{field}"));
        let call = own(step);
        let key = |field: &str| match step {
            "send" => own(field),
            step => own(&format!("{step}_{field}")),
        };
        (call != "none").then(|| {
            Value::from(table([
                ("call", call.into()),
                ("key", key("key").into()),
                ("request", key("request").into()),
                ("settle", key("settle").into()),
            ]))
        })
    };
    let route = |state: &str| {
        let steps = ["send", "lookup"].map(|step| Some((step, exchange(state, step)?)));
        table(steps.into_iter().flatten())
    };
    let also = states.iter().filter(|state| **state != first);
    let also: Table = also.map(|s| (s.clone(), route(s).into())).collect();
    let mut all = route(&first);
    all.extend(table([
        ("form", format!("queue/{name}").into()),
        ("on", format!("{}={first}", text(sheet, "on")).into()),
        ("people", people.into()),
        ("deadline_seconds", number(sheet, "deadline_seconds")),
        ("also", also.into()),
    ]));
    Ok(all)
}
