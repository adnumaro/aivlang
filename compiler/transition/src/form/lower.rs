// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! From the forms of a project to the tables that `manifest` reads. So there is one
//! checker for a contract, and no person writes the tables. A service outside the
//! program needs its types and its recordings too, and `aivk` lowers it.
use super::{
    ACCESS, COLLECTIONS, KINDS, Kind, OUTBOUND, PAGES, Problem, QUERIES, QUEUE, RECORDS, VISIBLE,
    WEB,
    file::{AIVF, Sheet},
    problem, split, store,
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

impl FromIterator<(String, Sheet)> for Forms {
    fn from_iter<T: IntoIterator<Item = (String, Sheet)>>(all: T) -> Self {
        Self(all.into_iter().collect())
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

    /// Whether people reach the records of the program with a role.
    pub fn roles(&self) -> bool {
        self.of(ACCESS.folder).next().is_some()
    }

    /// The tables of every contract, or everything that is open or wrong.
    pub fn tables(&self) -> Result<Table, Vec<Wrong>> {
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
        let mut refuse = |kind: &Kind, name: &str, problem| {
            wrong.push(Wrong {
                file: kind.place(name, AIVF),
                problem,
                open: false,
            });
        };
        if let Some((name, sheet)) = self.only(&ACCESS, &mut refuse) {
            tables.insert("access".into(), access(name, sheet).into());
        }
        if let Some((name, sheet)) = self.only(&WEB, &mut refuse) {
            if !self.roles() {
                let why = "A web service needs the roles of its record. Fill them with aivk form access/RECORD, as access/page for a record Page.";
                refuse(&WEB, name, problem("U001", 0, "", why));
            }
            for (own, _) in self.of(PAGES.folder).filter(|(own, _)| *own != name) {
                let why = format!("A page has the name of its web service, and that is {name}.");
                refuse(&PAGES, own, problem("U002", 0, "", why));
            }
            if self.of(RECORDS.folder).nth(1).is_some() {
                self.only(&RECORDS, &mut refuse);
            }
            tables.insert("web".into(), self.web(name, sheet).into());
        } else {
            for kind in [&QUERIES, &COLLECTIONS, &RECORDS, &PAGES] {
                for (own, _) in self.of(kind.folder) {
                    let why = "It belongs to a web service, and the project has none. Fill one with aivk form web/NAME list=false.";
                    refuse(kind, own, problem("U001", 0, "", why));
                }
            }
        }
        if let Some((name, sheet)) = self.only(&QUEUE, &mut refuse) {
            match queue(name, sheet, self.roles()) {
                Ok(table) => drop(tables.insert("dispatch".into(), table.into())),
                Err(problem) => refuse(&QUEUE, name, problem),
            }
        }
        let visible: Table = self
            .of(VISIBLE.folder)
            .map(|(name, sheet)| (name.to_owned(), list(sheet, "columns").join(" ").into()))
            .collect();
        if !visible.is_empty() {
            let visible = table([("visible", visible.into())]);
            tables.insert("encryption".into(), visible.into());
        }
        match wrong.is_empty() {
            true => Ok(tables),
            false => Err(wrong),
        }
    }

    /// The form of a kind of which a program has one.
    fn only(
        &self,
        kind: &Kind,
        refuse: &mut impl FnMut(&Kind, &str, Problem),
    ) -> Option<(&str, &Sheet)> {
        let folder = kind.folder;
        let mut all = self.of(folder);
        let first = all.next()?;
        for (name, _) in all {
            let why = format!(
                "A program has one form in contracts/{folder}/, and {folder}/{} is there already.",
                first.0
            );
            refuse(kind, name, problem("U002", 0, "", why));
        }
        Some(first)
    }

    /// A web service with everything that it offers.
    fn web(&self, name: &str, sheet: &Sheet) -> Table {
        let mut all = table([
            ("form", format!("web/{name}").into()),
            ("base", format!("/{name}").into()),
            ("collection", is(sheet, "list").into()),
        ]);
        let mut add = |key: &str, value: Table| {
            if !value.is_empty() {
                all.insert(key.into(), value.into());
            }
        };
        let queries = || self.of(QUERIES.folder);
        add(
            "post",
            queries()
                .map(|(name, sheet)| (name.to_owned(), text(sheet, "operation").into()))
                .collect(),
        );
        add(
            "reads",
            queries()
                .map(|(name, sheet)| (name.to_owned(), list(sheet, "reads").into()))
                .collect(),
        );
        let lists = || self.of(COLLECTIONS.folder);
        add(
            "collections",
            lists()
                .map(|(name, sheet)| {
                    let mut own = table([
                        ("limit", number(sheet, "limit")),
                        ("write", text(sheet, "write").into()),
                        ("refs", pairs(sheet, "refs", |name| name.into()).into()),
                    ]);
                    given(&mut own, sheet, &["within"]);
                    (name.to_owned(), own.into())
                })
                .collect(),
        );
        add(
            "records",
            self.of(RECORDS.folder)
                .map(|(name, sheet)| {
                    let mut own = table([
                        ("create", text(sheet, "create").into()),
                        ("write", text(sheet, "write").into()),
                        ("test_clock", is(sheet, "test_clock").into()),
                        ("nullable", list(sheet, "nullable").into()),
                        ("update", pairs(sheet, "update", |name| name.into()).into()),
                        ("defaults", pairs(sheet, "defaults", literal).into()),
                    ]);
                    given(&mut own, sheet, &["capacity", "units"]);
                    (name.to_owned(), own.into())
                })
                .collect(),
        );
        if let Some((_, page)) = self.of(PAGES.folder).next() {
            let mut own = table([
                ("shared", is(page, "shared").into()),
                ("multiline", list(page, "multiline").into()),
            ]);
            given(&mut own, page, &["view", "update", "row"]);
            add("ui", own);
        }
        for (key, field) in [("documents", "document"), ("collaborate", "rooms")] {
            let own = lists().filter(|(_, sheet)| is(sheet, field));
            let own: Vec<_> = own.map(|(name, _)| Value::from(name)).collect();
            if !own.is_empty() {
                all.insert(key.into(), own.into());
            }
        }
        if sheet.get("owned") != Some("none") {
            all.insert("owned".into(), number(sheet, "owned"));
        }
        all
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
        Some(all) => {
            let all = split(all, ',').unwrap_or_default();
            all.into_iter().map(str::to_owned).collect()
        }
    }
}

fn is(sheet: &Sheet, name: &str) -> bool {
    sheet.get(name) == Some("true")
}

/// The names of a list with what belongs to each.
fn pairs(sheet: &Sheet, name: &str, own: fn(&str) -> Value) -> Table {
    let all = list(sheet, name);
    let pair = |item: &String| {
        let (name, value) = item.split_once(' ')?;
        Some((name.to_owned(), own(value)))
    };
    all.iter().filter_map(pair).collect()
}

/// A text in quotes, a number or a truth value, as it was judged.
fn literal(text: &str) -> Value {
    match text {
        "true" => true.into(),
        "false" => false.into(),
        text => match text.parse::<i64>() {
            Ok(number) => number.into(),
            Err(_) => text.trim_matches('"').into(),
        },
    }
}

/// The names that somebody gave, and none that says none.
fn given(own: &mut Table, sheet: &Sheet, names: &[&str]) {
    for name in names {
        if let Some(value) = sheet.get(name).filter(|value| *value != "none") {
            own.insert((*name).to_owned(), value.into());
        }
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

/// Who may read each field of the record. One in plain text has a mark.
fn access(name: &str, sheet: &Sheet) -> Table {
    let plain = list(sheet, "sql.plaintext");
    let role = |field: &str| sheet.get(field).unwrap_or("owner").to_owned();
    let mut read: BTreeMap<String, String> = sheet
        .places()
        .keys()
        .map(|field| (field.clone(), role(field)))
        .collect();
    for field in plain {
        let own = role(&field);
        read.insert(field, own + " Exp");
    }
    let read: Table = read.into_iter().map(|(k, v)| (k, v.into())).collect();
    let mut all = table([
        ("form", format!("access/{name}").into()),
        ("read", read.into()),
    ]);
    if let Some(field) = sheet.get("publish.field").filter(|field| *field != "none") {
        all.insert("publish".into(), field.into());
        all.insert("minimum".into(), number(sheet, "publish.minimum"));
    }
    all
}

/// The queue of the records of a program. The first state is the one that a person
/// may always write, so in a service with roles it has to be among `people`.
fn queue(name: &str, sheet: &Sheet, roles: bool) -> Result<Table, Problem> {
    let mut people = list(sheet, "people");
    if !roles && !people.is_empty() {
        let why = "This program has no roles, so it cannot tell a person from the queue. Write people=none, or give the record its roles with aivk form access/RECORD.";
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
