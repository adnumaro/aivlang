// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! From the forms of a project to the tables that `manifest` reads. So there is one
//! checker for a contract, and no person writes the tables. A service outside the
//! program needs its types and its recordings too, and `aivk` lowers it.
use super::{
    ACCESS, ACTS, COLLECTIONS, KINDS, Kind, LEARNS, LOOKS, MODULES, NONE, OUTBOUND, PAGES, PEOPLE, Problem, QUERIES, QUEUE,
    RECORDS, TRANSITIONS, VISIBLE, WEB, WHOM, DEADLINE,
    file::{AIVF, Sheet},
    problem, split, store,
};
use crate::Diagnostic;
use std::{collections::BTreeMap, path::Path};
use toml::{Table, Value};

/// The end of the types beside a form.
const TYPES: &str = "aivl";

/// The forms of a project by their whole names, as queue/payment, each with the
/// types beside it. Those of the services outside are not among them.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Forms(BTreeMap<String, Sheet>, BTreeMap<String, String>);

/// What keeps a form from being one contract, and the file to correct.
pub struct Wrong {
    pub file: String,
    pub problem: Problem,
    /// Nobody has given it yet. Everything else is a mistake.
    pub open: bool,
}

impl From<Wrong> for Diagnostic {
    fn from(Wrong { file, problem, .. }: Wrong) -> Self {
        let line = match problem.line {
            0 => String::new(),
            line => format!(" · line {line}"),
        };
        let field = match problem.field.is_empty() {
            true => String::new(),
            false => format!(" · {}", problem.field),
        };
        Self::project(&problem.code, format!("{file}{line}{field} · {}", problem.why))
    }
}

impl<const N: usize> From<[(String, Sheet); N]> for Forms {
    fn from(all: [(String, Sheet); N]) -> Self {
        Self(all.into(), BTreeMap::new())
    }
}

impl FromIterator<(String, Sheet)> for Forms {
    fn from_iter<T: IntoIterator<Item = (String, Sheet)>>(all: T) -> Self {
        Self(all.into_iter().collect(), BTreeMap::new())
    }
}

impl Forms {
    pub fn read(root: &Path) -> Result<Self, Diagnostic> {
        let (mut found, mut types) = (BTreeMap::new(), BTreeMap::new());
        for kind in KINDS.iter().filter(|kind| **kind != &OUTBOUND) {
            for (name, end) in store::names(root, kind)? {
                let whole = format!("{}/{name}", kind.folder);
                if end == TYPES {
                    let text = store::text(root, &kind.place(&name, TYPES))?;
                    types.extend(text.map(|text| (whole, text)));
                } else if let Some(sheet) = store::sheet(root, kind, &name)? {
                    found.insert(whole, sheet);
                }
            }
        }
        Ok(Self(found, types))
    }

    /// The same forms, with this file of types beside one of them.
    pub fn beside(mut self, whole: &str, types: &str) -> Self {
        self.1.insert(whole.into(), types.into());
        self
    }

    /// The same forms, with this one in the place of the one of its name, or without it.
    pub fn with(mut self, whole: &str, sheet: Option<Sheet>) -> Self {
        match sheet {
            Some(sheet) => drop(self.0.insert(whole.into(), sheet)),
            None => drop(self.0.remove(whole)),
        }
        self
    }

    /// The types beside each form, by the whole name of the form.
    pub fn types(&self) -> impl Iterator<Item = (&str, &str)> {
        self.1.iter().map(|(name, text)| (name.as_str(), text.as_str()))
    }

    /// Each declaration of those types on one line, with the form that it belongs to. The
    /// fields keep their order, because a call takes them by position. The order of the
    /// declarations, the blanks and the comments say nothing, so they are not here.
    pub fn declared(&self) -> Result<Vec<(&str, String)>, Diagnostic> {
        let mut all = Vec::new();
        for (whole, text) in self.types() {
            let shown = "Write each declaration as Name(field Type, field Type).";
            let found = records(text, shown, super::own_name, typed).map_err(|problem| {
                let file = format!("{}/{whole}.{TYPES}", super::DIR);
                Diagnostic::from(Wrong { file, problem, open: false })
            })?;
            all.extend(found.into_iter().map(|(name, _, fields)| {
                let fields: Vec<_> = fields.iter().map(|(own, of)| format!("{own} {of}")).collect();
                (whole, format!("{name}({})", fields.join(", ")))
            }));
        }
        all.sort();
        Ok(all)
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
        // No value is right for every kind of record, so somebody has to say it.
        for name in self.unanswered() {
            let why = format!("Still open. When somebody is erased, what goes and what stays? aivk form access/{name} {WHOM} lists the answers and what each of them takes.");
            wrong.push(Wrong { file: ACCESS.place(name, AIVF), problem: problem("U001", 0, WHOM, why), open: true });
        }
        let mut tables = Table::new();
        let mut refuse = |kind: &Kind, name: &str, problem| {
            wrong.push(Wrong {
                file: kind.place(name, AIVF),
                problem,
                open: false,
            });
        };
        // The rule of a record is main of the module with its name.
        for (name, _) in self.of(ACCESS.folder).filter(|(name, _)| crate::lexer::reserved(name)) {
            let why = format!("{name} is a word of the language, so no module can have this name, and the rule of a record is main of the module with its name. Call the record something else, as with a second word.");
            refuse(&ACCESS, name, problem("U015", 0, "", why));
        }
        if self.in_rows() {
            tables.insert("kinds".into(), self.kinds(&mut refuse).into());
        } else if let Some((name, sheet)) = self.of(ACCESS.folder).next() {
            tables.insert("access".into(), self.access(name, sheet).into());
            if let Some(line) = sheet.places().keys().find(|line| line.contains('.')) {
                let why = format!("The people of this service stand in a file, and it erases nobody. So its form says nothing about that. Take the line out: aivk form access/{name} {WHOM}=none");
                refuse(&ACCESS, name, problem("U017", 0, line, why));
            }
        }
        let services = self.of(WEB.folder).count();
        if self.in_rows() {
            // Each address stands with its kind.
        } else if let Some((name, sheet)) = self.of(WEB.folder).next() {
            let kind = self.of(ACCESS.folder).next();
            match kind {
                None => {
                    let why = "A web service needs the roles of its record. Fill them with aivk form access/RECORD, as access/page for a record Page.";
                    refuse(&WEB, name, problem("U015", 0, "", why));
                }
                Some((own, _)) => self.about(own, name, sheet, &mut refuse),
            }
            if self.of(RECORDS.folder).nth(1).is_some() {
                self.only(&RECORDS, &mut refuse);
            }
            tables.insert("web".into(), self.web(name, sheet).into());
        }
        if services == 0 {
            for kind in [&QUERIES, &COLLECTIONS, &RECORDS] {
                for (own, _) in self.of(kind.folder) {
                    let why = "It belongs to a web service, and the project has none. Fill one with aivk form web/NAME list=false.";
                    refuse(kind, own, problem("U015", 0, "", why));
                }
            }
        }
        if let Some((name, sheet)) = self.only(&QUEUE, &mut refuse) {
            match queue(name, sheet, self.roles()) {
                Ok(table) => drop(tables.insert("dispatch".into(), table.into())),
                Err(problem) => refuse(&QUEUE, name, problem),
            }
        }
        let looks = self.only(&LOOKS, &mut refuse);
        if let Some((name, sheet)) = self.only(&PAGES, &mut refuse) {
            let mut site = pages(name, sheet);
            if let Some((module, form)) = looks {
                let dress = table([("module", module.into()), ("dress", text(form, "dress").into())]);
                site.insert("looks".into(), dress.into());
            }
            tables.insert("pages".into(), site.into());
        } else if let Some((name, _)) = looks {
            let why = "The looks belong to a site. Give its pages a form in contracts/pages/ first.";
            refuse(&LOOKS, name, problem("U015", 0, "", why));
        }
        if let Some((name, sheet)) = self.only(&ACTS, &mut refuse) {
            let does = |act: &String| (act.clone(), text(sheet, &format!("{act}.does")).into());
            let mut own = table([
                ("module", name.into()),
                ("done", text(sheet, "done").into()),
                ("say", text(sheet, "say").into()),
                ("does", Value::Table(sheet.parts().iter().map(does).collect())),
            ]);
            given(&mut own, sheet, &["refused"]);
            tables.insert("acts".into(), own.into());
        }
        if let Some((name, sheet)) = self.only(&PEOPLE, &mut refuse) {
            if !self.in_rows() {
                let why = "The people of this program are not in its database, so it erases nobody. Take this form away.";
                refuse(&PEOPLE, name, problem("U017", 0, "", why));
            }
            tables.insert("people".into(), table([("erase_days", number(sheet, "erase_days"))]).into());
        }
        let visible: Table = self
            .of(VISIBLE.folder)
            .map(|(name, sheet)| (name.to_owned(), list(sheet, "columns").join(" ").into()))
            .collect();
        if !visible.is_empty() {
            let visible = table([("visible", visible.into())]);
            tables.insert("encryption".into(), visible.into());
        }
        let (mut modules, mut intents, mut given) = (Table::new(), Table::new(), Table::new());
        let mut advisories = None;
        for (name, sheet) in self.of(MODULES.folder) {
            let (own, intent) = module(sheet);
            modules.insert(name.to_owned(), own.into());
            intents.extend(intent.into_iter().map(|(f, own)| (format!("{name}.{f}"), own)));
            if list(sheet, "grants").iter().any(|grant| grant == "External") {
                // One program has one answer, and the most careful one counts.
                let order = ["strict", "warn", "skip"];
                let own = order.iter().position(|word| sheet.get("advisories") == Some(word));
                advisories = advisories.min(own).or(own);
            }
            let types = self.1.get(&format!("{}/{name}", MODULES.folder));
            match types.map_or(Ok(Table::new()), |text| inputs(text)) {
                Ok(own) => given.extend(own.into_iter().map(|(f, own)| (format!("{name}.{f}"), own))),
                Err(problem) => wrong.push(Wrong {
                    file: MODULES.place(name, TYPES),
                    problem,
                    open: false,
                }),
            }
        }
        for (name, own) in [("modules", modules), ("intent", intents), ("inputs", given)] {
            if !own.is_empty() {
                tables.insert(name.into(), own.into());
            }
        }
        if let Some(policy) = advisories {
            let policy = ["strict", "warn", "skip"][policy];
            tables.insert("external".into(), table([("policy", policy.into())]).into());
        }
        let mut transitions = Table::new();
        for (name, sheet) in self.of(TRANSITIONS.folder) {
            let types = self.1.get(&format!("{}/{name}", TRANSITIONS.folder));
            match transition(name, sheet, types.map(String::as_str)) {
                Ok((function, own)) => {
                    transitions.insert(format!("{name}.{function}"), own.into());
                }
                Err((end, problem)) => wrong.push(Wrong {
                    file: TRANSITIONS.place(name, end),
                    problem,
                    open: false,
                }),
            }
        }
        if !transitions.is_empty() {
            tables.insert("transitions".into(), transitions.into());
        }
        // Types that no form uses would say something that nobody reads.
        for whole in self.1.keys().filter(|whole| !self.0.contains_key(*whole)) {
            let why = format!("These types belong to a form, and there is none. Fill it with aivk form {whole}, or remove this file.");
            wrong.push(Wrong {
                file: format!("{}/{whole}.{TYPES}", super::DIR),
                problem: problem("U015", 0, "", why),
                open: false,
            });
        }
        match wrong.is_empty() {
            true => Ok(tables),
            false => Err(wrong),
        }
    }

    /// Who may read each field of the record, and who learns one all the same.
    fn access(&self, name: &str, sheet: &Sheet) -> Table {
        let mut all = access(name, sheet);
        let learns = self.0.get(&format!("{}/{name}", LEARNS.folder));
        let row = |(way, who): (&String, &Option<String>)| Some((way.clone(), who.clone()?.into()));
        let learns: Table = learns.iter().flat_map(|sheet| sheet.places()).filter_map(row).collect();
        if !learns.is_empty() {
            all.insert("learns".into(), learns.into());
        }
        all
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
            refuse(kind, name, problem("U017", 0, "", why));
        }
        Some(first)
    }

    /// Whether the service keeps its people, their roles and its kinds of record as rows of the
    /// database. One kind whose people stand in a file of the operator has less, and the two
    /// never mix in one service.
    fn in_rows(&self) -> bool {
        // Whether one of these fields has another value than the one it starts with.
        let given = |sheet: &Sheet, names: &[&str]| {
            let kind = sheet.kind();
            let start = |name: &str| kind.fields.iter().find(|field| field.name == name).map(|field| field.start);
            names.iter().any(|name| sheet.get(name).is_some() && sheet.get(name) != start(name))
        };
        let own = ["within.field", "name.field", "write.by", "public.when", "share.by", DEADLINE];
        // People own what a list or an operation of the service adds to a record also in a file.
        let file = [&COLLECTIONS, &RECORDS].iter().any(|kind| self.of(kind.folder).next().is_some());
        let most = |sheet: &Sheet| sheet.get("owned").and_then(|most| most.parse::<u32>().ok());
        let many = |sheet: &Sheet| most(sheet).is_some_and(|most| !file || most > 64);
        let asked = |(_, sheet): (_, &Sheet)| {
            many(sheet) || given(sheet, &["create", "update", "first"])
        };
        self.of(ACCESS.folder).nth(1).is_some()
            || self.of(ACCESS.folder).any(|(_, sheet)| given(sheet, &own))
            || self.roles() && self.of(WEB.folder).any(asked)
    }

    /// Each kind of record of a service whose people are in the database: its name, its form, and
    /// whether each person has some of their own.
    pub fn rows(&self) -> Vec<(&str, &Sheet, bool)> {
        let all: Vec<_> = self.of(ACCESS.folder).filter(|_| self.in_rows()).collect();
        let own = |name: &str| {
            let about = |sheet: &Sheet| match sheet.get("record") {
                Some(NONE) | None => all.len() == 1,
                Some(record) => record == name,
            };
            self.of(WEB.folder).any(|(_, sheet)| about(sheet) && sheet.get("owned") != Some(NONE))
        };
        all.iter().map(|(name, sheet)| (*name, *sheet, own(name))).collect()
    }

    /// The kinds of which no form says whom they are about.
    pub fn unanswered(&self) -> Vec<&str> {
        let rows = self.rows().into_iter();
        rows.filter(|(_, sheet, _)| !sheet.places().contains_key(WHOM)).map(|(name, ..)| name).collect()
    }

    /// Say it if a form names another kind than the one that a service has.
    fn about(
        &self,
        own: &str,
        name: &str,
        sheet: &Sheet,
        refuse: &mut impl FnMut(&Kind, &str, Problem),
    ) {
        let mut one = |kind: &Kind, name: &str, sheet: &Sheet| {
            if let Some(record) = sheet.get("record").filter(|record| ![own, "none"].contains(record)) {
                let why = format!("There is no form access/{record}. The service has access/{own}.");
                refuse(kind, name, problem("U015", 0, "record", why));
            }
        };
        one(&WEB, name, sheet);
        self.of(QUERIES.folder).for_each(|(name, sheet)| one(&QUERIES, name, sheet));
    }

    /// Every kind of record with who may do what, and its address if it has one.
    fn kinds(&self, refuse: &mut impl FnMut(&Kind, &str, Problem)) -> Table {
        let names: Vec<_> = self.of(ACCESS.folder).map(|(name, _)| name).collect();
        let only = names.first().filter(|_| names.len() == 1).copied();
        // What a service has only while its people stand in a file.
        let apart = [
            (&COLLECTIONS, "lists that people edit item by item"),
            (&RECORDS, "records whose operations stand in contracts/records/"),
            (&QUEUE, "queue"),
        ];
        for (kind, what) in apart {
            for (name, _) in self.of(kind.folder) {
                let why = format!("A service whose people are in the database has no {what} yet. Its forms ask for that with several records in contracts/access/, share.by, within.field, name.field, write.by, public.when, owned, create, update or first. Take this form away, or those.");
                refuse(kind, name, problem("U017", 0, "", why));
            }
        }
        let mut all = Table::new();
        for (name, sheet) in self.of(ACCESS.folder) {
            for (field, why) in [
                ("publish.field", "A service whose people are in the database has no approvals yet. Write none, and public.when for a draft that visitors do not see."),
                ("sql.plaintext", "A service whose people are in the database has no columns for reports yet. Write none."),
            ] {
                if sheet.get(field).is_some_and(|value| value != "none") {
                    refuse(&ACCESS, name, problem("U017", 0, field, why));
                }
            }
            let mut own = table([
                ("access", self.access(name, sheet).into()),
                ("write", text(sheet, "write.by").into()),
                ("when", list(sheet, "public.when").iter().filter_map(|one| one.split_once('.')).map(|(field, state)| (field.to_owned(), state.into())).collect::<Table>().into()),
                ("whom", text(sheet, WHOM).into()),
                ("about", sheet.places().iter().filter_map(|(name, at)| Some((name.strip_suffix(".about")?.to_owned(), at.clone()?.into()))).collect::<Table>().into()),
            ]);
            for (key, name) in [("within", "within.field"), ("named", "name.field"), ("deadline", DEADLINE)] {
                if let Some(field) = sheet.get(name).filter(|field| *field != "none") {
                    own.insert(key.into(), field.into());
                }
            }
            all.insert(name.to_owned(), own.into());
        }
        // The kind that a form is about. It says it, or there is only one.
        let mut about = |kind: &Kind, name: &str, sheet: &Sheet| {
            let said = sheet.get("record").filter(|record| *record != "none").or(only);
            let why = match said {
                Some(record) if names.contains(&record) => return Some(record.to_owned()),
                Some(record) => format!("There is no form access/{record}. There is {}.", names.join(", ")),
                None if names.is_empty() => "It needs the roles of its record. Fill them with aivk form access/RECORD, as access/page for a record Page.".into(),
                None => format!(
                    "Name the record that it is about, as aivk form {}/{name} record={}. There is {}.",
                    kind.folder, names[0], names.join(", ")
                ),
            };
            refuse(kind, name, problem("U015", 0, "record", why));
            None
        };
        let mut twice: Vec<(&Kind, &str, String)> = Vec::new();
        for (name, sheet) in self.of(WEB.folder) {
            let Some(record) = about(&WEB, name, sheet) else { continue };
            let mut own = table([
                ("form", format!("web/{name}").into()),
                ("base", format!("/{name}").into()),
                ("list", is(sheet, "list").into()),
                ("newest", (sheet.get("first") == Some("newest")).into()),
                ("update", pairs(sheet, "update", |name| name.into()).into()),
            ]);
            given(&mut own, sheet, &["create"]);
            if sheet.get("owned") != Some("none") {
                own.insert("owned".into(), number(sheet, "owned"));
            }
            let kind = all[&record].as_table_mut().expect("a table of a kind");
            match kind.get("web").and_then(|web| web.get("form")) {
                Some(first) => twice.push((&WEB, name, format!(
                    "{record} has the address of {} already. One kind has one.",
                    first.as_str().unwrap_or_default()
                ))),
                None => drop(kind.insert("web".into(), own.into())),
            }
        }
        for (name, sheet) in self.of(QUERIES.folder) {
            let Some(record) = about(&QUERIES, name, sheet) else { continue };
            let web = all[&record].as_table_mut().and_then(|kind| kind.get_mut("web"));
            let Some(web) = web.and_then(Value::as_table_mut) else {
                twice.push((&QUERIES, name, format!("{record} has no address, so nobody could ask this. Give it one with aivk form web/{record}s record={record}.")));
                continue;
            };
            for (table, value) in [
                ("post", Value::from(text(sheet, "operation"))),
                ("reads", list(sheet, "reads").into()),
            ] {
                let own = web.entry(table).or_insert_with(|| Table::new().into());
                own.as_table_mut().expect("a table of queries").insert(name.to_owned(), value);
            }
        }
        if self.of(WEB.folder).next().is_none() {
            let own = names[0];
            let why = format!("No record of this service has an address. Give one to a record that people list, create or change, as aivk form web/{own}s record={own} list=true.");
            twice.push((&ACCESS, own, why));
        }
        for (kind, name, why) in twice {
            refuse(kind, name, problem("U017", 0, "", why));
        }
        all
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
        .filter(|field| !field.contains('.'))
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
    if let Some(role) = sheet.get("share.by").filter(|role| *role != "none") {
        all.insert("share".into(), role.into());
    }
    all
}

/// A record of the types beside a form: its name, its line, and the name and the type
/// of each field.
type Record = (String, usize, Vec<(String, String)>);

/// `shown` is what such a file looks like, for whoever wrote another one. `named` and
/// `type_` say what the name of a field and its type can be.
fn records(
    text: &str,
    shown: &'static str,
    named: fn(&str) -> bool,
    type_: fn(&str) -> bool,
) -> Result<Vec<Record>, Problem> {
    let mut found = Vec::new();
    let mut rest = text;
    loop {
        let start = text.len() - rest.len();
        let own = rest.trim_start();
        if own.is_empty() {
            return Ok(found);
        }
        if let Some(comment) = own.strip_prefix("//") {
            rest = comment.split_once('\n').map_or("", |(_, rest)| rest);
            continue;
        }
        let line = text[..start + rest.len() - own.len()].matches('\n').count() + 1;
        let wrong = || problem("U019", line, "", shown);
        let (name, after) = own.split_once('(').ok_or_else(wrong)?;
        let (fields, after) = after.split_once(')').ok_or_else(wrong)?;
        let field = |text: &str| {
            let (own, of) = text.trim().split_once(' ')?;
            let of = of.trim();
            (named(own) && type_(of)).then(|| (own.to_owned(), of.to_owned()))
        };
        let fields = fields.split(',').map(field).collect::<Option<Vec<_>>>();
        if !super::nominal(name) || found.iter().any(|(known, ..): &Record| known == name) {
            return Err(wrong());
        }
        let fields = fields.ok_or_else(wrong)?;
        let same = |at: &usize| fields[..*at].iter().any(|(own, _)| *own == fields[*at].0);
        if let Some(twice) = (1..fields.len()).find(same) {
            let why = format!("{name} has two fields with the name {}.", fields[twice].0);
            return Err(problem("U019", line, "", why));
        }
        found.push((name.to_owned(), line, fields));
        rest = after;
    }
}

/// What one module may do: its own table, and what the form says about each function.
fn module(sheet: &Sheet) -> (Table, Table) {
    let mut own = table(["exports", "imports", "grants"].map(|name| (name, list(sheet, name).into())));
    // Without the key each exported function of an import may be called.
    if sheet.get("calls") != Some("any") {
        own.insert("calls".into(), list(sheet, "calls").into());
    }
    let (mut intent, mut effects) = (Table::new(), Table::new());
    for function in sheet.parts() {
        let field = |name: &str| format!("{function}.{name}");
        let mut said = Table::new();
        for name in ["via", "goal"] {
            if let Some(text) = sheet.get(&field(name)).filter(|text| *text != "none") {
                said.insert(name.into(), text.into());
            }
        }
        let params = pairs(sheet, &field("params"), |text| text.trim_matches('"').into());
        if !params.is_empty() {
            said.insert("params".into(), params.into());
        }
        if !said.is_empty() {
            intent.insert(function.clone(), said.into());
        }
        let performed = list(sheet, &field("effects"));
        if !performed.is_empty() {
            effects.insert(function.clone(), performed.into());
        }
    }
    if !effects.is_empty() {
        own.insert("effects".into(), effects.into());
    }
    (own, intent)
}

/// The name of a type, alone or with its module.
fn typed(own: &str) -> bool {
    let own = own.split_once('.').map_or(own, |(module, own)| match super::module(module) {
        true => own,
        false => "",
    });
    super::nominal(own)
}

/// The parameters of functions whose types the contract fixes, from the types beside
/// the form of the module: FitsInput(party Party, room Room) is about `fits`.
fn inputs(text: &str) -> Result<Table, Problem> {
    let shown = "Write the parameters of a function fits as FitsInput(party Party, room Room), each with the name of a type of the project.";
    let mut found = Table::new();
    for (name, line, fields) in records(text, shown, super::own_name, typed)? {
        let function = name.strip_suffix("Input").map(super::text_of);
        let function = function.filter(|own| super::own_name(own) && crate::input_type(own) == name);
        let Some(function) = function else {
            return Err(problem("U019", line, "", shown));
        };
        let fields = fields.into_iter().map(|(name, of)| format!("{name}:{of}"));
        found.insert(function, fields.collect::<Vec<_>>().into());
    }
    Ok(found)
}

/// The function of a transition and its table. The types beside the form are the
/// numbers of the state and of the request. What is no balance the function sets.
fn transition(
    module: &str,
    sheet: &Sheet,
    types: Option<&str>,
) -> Result<(String, Table), (&'static str, Problem)> {
    let own = format!("transitions/{module}");
    let beside = |line, why: String| (TYPES, problem("U019", line, "", why));
    let Some(types) = types else {
        let why = "This file is missing. Write the state and the inputs of the function step as State(free Int, held Int) and StepInput(action Int, qty Int).";
        return Err((TYPES, problem("U014", 0, "", why)));
    };
    let mut state = None;
    let mut input = None;
    let shown = "Write each record as State(free Int, held Int), with its name in front and Int fields alone.";
    let records = records(types, shown, super::service_name, |own| own == "Int");
    for (name, line, fields) in records.map_err(|problem| (TYPES, problem))? {
        let fields: Vec<_> = fields.into_iter().map(|(name, _)| name).collect();
        let function = name.strip_suffix("Input").map(super::text_of);
        match function.filter(|function| super::service_name(function)) {
            _ if name == "State" => state = Some(fields),
            Some(function) if input.is_none() => input = Some((function, fields)),
            _ => {
                let why = format!("{name} is neither State nor the inputs of the one function of {module}, as StepInput for step.");
                return Err(beside(line, why));
            }
        }
    }
    let (Some(state), Some((function, inputs))) = (state, input) else {
        let why = "It needs both State(..) and the inputs of the function, as StepInput(..) for step.";
        return Err(beside(0, why.into()));
    };
    let wrong = |field: &str, why: String| (AIVF, problem("U018", 0, field, why));
    let balances = list(sheet, "balances");
    if let Some(name) = balances.iter().find(|name| !state.contains(name)) {
        let why = format!("State has no field {name}. It has {}.", state.join(", "));
        return Err(wrong("balances", why));
    }
    // The function takes the state in this order, so the file has to show it.
    let (first, metadata) = state.split_at(balances.len());
    if let Some(name) = metadata.iter().find(|name| balances.contains(name)) {
        let why = format!("The balances come first in State, and {name} stands after {}. Move it, or change the form with aivk form {own}.", metadata[0]);
        return Err(beside(0, why));
    }
    let mut all = table([
        ("balances", first.to_vec().into()),
        ("metadata", metadata.to_vec().into()),
        ("inputs", inputs.clone().into()),
    ]);
    if sheet.get("amount").is_some_and(|amount| amount != "none") {
        for field in ["amount", "by"] {
            let name = text(sheet, field);
            if !inputs.contains(&name) {
                let why = format!("The function {function} has no input {name}. It has {}.", inputs.join(", "));
                return Err(wrong(field, why));
            }
        }
        let route = |text: &str| {
            let (from, to) = text.split_once("->").expect("a judged route");
            vec![from.to_owned(), to.to_owned()].into()
        };
        all.insert(
            "transfer".into(),
            table([
                ("amount", text(sheet, "amount").into()),
                ("by", text(sheet, "by").into()),
                ("routes", pairs(sheet, "routes", route).into()),
            ])
            .into(),
        );
    }
    Ok((function, all))
}

/// The pages of a program. What fits its type is a question for the checked program.
fn pages(name: &str, sheet: &Sheet) -> Table {
    let page = |page: &String| {
        let field = |own: &str| format!("{page}.{own}");
        let own = table([
            ("path", text(sheet, &field("path")).into()),
            ("state", pairs(sheet, &field("state"), |start| start.into()).into()),
        ]);
        (page.clone(), own.into())
    };
    let mut all = table([
        ("module", name.into()),
        ("view", text(sheet, "view").into()),
        ("session_minutes", number(sheet, "session_minutes")),
        ("img", list(sheet, "img").into()),
        ("page", Value::Table(sheet.parts().iter().map(page).collect())),
    ]);
    given(&mut all, sheet, &["write", "missing", "failed", "sign_in"]);
    all
}

/// The queue of the records of a program. The first state is the one that a person
/// may always write, so in a service with roles it has to be among `people`.
fn queue(name: &str, sheet: &Sheet, roles: bool) -> Result<Table, Problem> {
    let mut people = list(sheet, "people");
    if !roles && !people.is_empty() {
        let why = "This program has no roles, so it cannot tell a person from the queue. Write people=none, or give the record its roles with aivk form access/RECORD.";
        return Err(problem("U018", 0, "people", why));
    }
    let states = sheet.parts();
    let asks = |state: &&String| people.contains(state);
    let first = match states.iter().find(asks) {
        None if roles => {
            let why = format!(
                "It names no state that asks for a call, so nobody could ask for one. Add it, as aivk form queue/{name} people+={}.",
                states.first().map_or("STATE", String::as_str)
            );
            return Err(problem("U018", 0, "people", why));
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
