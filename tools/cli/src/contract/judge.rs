//! What is wrong with a contract as its files stand. `check`, `build`, `seal` and
//! a fill ask this and nothing else, so what one of them accepts, no other
//! refuses. The rules about a destination are in `Destination::faults`. Here are
//! those that need the names of the form or of the types.
//!
//! A value that nobody has given yet is replaced by a neutral one, which breaks
//! no rule. So no rule is left out because something else is open.
use super::{
    Beside, DIR, FORM, Lowered, OUTBOUND, Parts, Problem, Row, Sheet, TYPES, evidence,
    evidence::Sample,
    form::{Place, Slot},
    granted, opened, place, problem, sent, statements,
    types::{self, Decl, Item},
};
use crate::{Diagnostic, MANIFEST};
use aiv_transition::{At, Call, Case, Choice, Destination, input_type, limit, rule};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    /// Not given or not declared yet. A draft can do without it.
    Open,
    /// The same, and nobody can approve a contract without it.
    Needed,
    Wrong,
}

/// One reason why a contract does not build, and the file to correct.
#[derive(Clone)]
pub struct Fault {
    pub file: String,
    pub problem: Problem,
    pub how: How,
}

impl Fault {
    fn new(file: &str, problem: Problem, how: How) -> Self {
        let file = file.to_owned();
        Self { file, problem, how }
    }
    pub fn wrong(file: &str, problem: Problem) -> Self {
        Self::new(file, problem, How::Wrong)
    }
    pub fn open(file: &str, problem: Problem) -> Self {
        Self::new(file, problem, How::Open)
    }
    pub fn is_wrong(&self) -> bool {
        self.how == How::Wrong
    }
    /// A recording has something else there. Nothing builds until the two agree. That
    /// is no reason to refuse a fill, because the next one can be what corrects it.
    pub fn is_contradicted(&self) -> bool {
        self.problem.code == "U005"
    }
}

/// Stands for a reply that nobody has seen yet, so that a draft can send.
pub const UNSEEN: &str = "Unrecorded";

/// A record that decodes anything. A draft never decodes a reply.
fn unseen() -> Vec<String> {
    vec!["unrecorded:String?".into()]
}

/// A contract as its files stand.
pub struct Judged {
    pub faults: Vec<Fault>,
    /// Nothing if a part of it is wrong.
    pub lowered: Option<Lowered>,
    pub samples: Vec<Sample>,
    /// Statements about the provider that no recording shows.
    pub claims: Vec<Row>,
    /// Recorded items that the program will not see.
    pub lost: Vec<String>,
    /// The samples are no samples. That is wrong in their own file.
    pub unread: Option<Diagnostic>,
}

/// Judge the files, and the types by the recordings.
pub fn judge(name: &str, parts: &Parts) -> Judged {
    let (lowered, faults) = lower(name, parts);
    let mut judged = Judged {
        faults,
        lowered,
        samples: Vec::new(),
        claims: Vec::new(),
        lost: Vec::new(),
        unread: None,
    };
    let Some(lowered) = &judged.lowered else {
        return judged;
    };
    match evidence::samples(name, parts.samples.as_deref(), &lowered.destination) {
        Ok(samples) => {
            let misfits = evidence::misfits(name, lowered, &samples);
            if misfits.is_empty() {
                judged.claims = evidence::claims(name, lowered, &samples);
            }
            let misfits = misfits.into_iter();
            judged
                .faults
                .extend(misfits.map(|(file, problem)| Fault::wrong(&file, problem)));
            judged.lost = evidence::lost(lowered, &samples);
            judged.samples = samples;
        }
        Err(why) => judged.unread = Some(why),
    }
    judged
}

/// A destination as the manifest declares one, and everything that is open or
/// wrong. There is a destination unless something is wrong. A draft of it still
/// has neutral values, and no command builds or runs a draft.
pub fn lower(name: &str, parts: &Parts) -> (Option<Lowered>, Vec<Fault>) {
    let (file, data) = (place(name, FORM), place(name, TYPES));
    let Some(sheet) = &parts.sheet else {
        let why = format!(
            "This file is missing. Other files refer to this destination. Fill it with aivk form {OUTBOUND}/{name}."
        );
        // The types are judged beside an empty form, as when somebody fills one.
        let sheet = Some(Sheet::default());
        let empty = Parts {
            sheet,
            ..parts.clone()
        };
        let (_, mut found) = lower(name, &empty);
        found.retain(Fault::is_wrong);
        found.push(Fault::new(&file, problem("U001", 0, "", why), How::Needed));
        return (None, found);
    };
    let mut found = Vec::new();
    // What aiv.toml says is no part of a form, and a value has to fit it.
    let Beside {
        broken,
        key_env,
        table,
    } = &parts.beside;
    if *broken {
        let why = "Invalid TOML. Nobody can say whether a contract fits it.";
        found.push(Fault::wrong(MANIFEST, problem("A001", 0, "", why)));
    }
    if key_env.is_some() && sheet.get("secret_env") == key_env.as_deref() {
        let why = format!(
            "{MANIFEST} names this variable in [encryption]. It holds the key of the database, and the host would send it to {name}. Name another one."
        );
        let own = problem("U003", 0, "secret_env", why);
        found.push(Fault::wrong(&file, own));
    }
    if let Some(table) = table {
        // Two spellings of one thing would need two sets of rules.
        let why = format!(
            "A project with {DIR}/ declares every destination there. Move this one to {DIR}/{OUTBOUND}/."
        );
        let own = problem("U000", 0, &format!("outbound.{table}"), why);
        found.push(Fault::wrong(MANIFEST, own));
    }
    let slots = sheet.slots("");
    let calls = sheet.parts().iter();
    let forms: Vec<_> = calls
        .map(|call| (call.as_str(), sheet.slots(call)))
        .collect();
    let all = slots
        .iter()
        .chain(forms.iter().flat_map(|(_, slots)| slots));
    let undecided = sheet.places().iter().filter(|(_, at)| at.is_none());
    for (own, _) in undecided {
        let why = "Two branches gave this name two values, and nobody has chosen one.";
        found.push(Fault::new(&file, problem("U001", 0, own, why), How::Needed));
    }
    found.extend(all.filter(|slot| slot.value.is_none()).map(|slot| {
        let how = if slot.field.sealed {
            How::Needed
        } else {
            How::Open
        };
        Fault::new(&file, slot.open(), how)
    }));
    if forms.is_empty() {
        let why = format!("No call yet. Give one a name, as aivk form {OUTBOUND}/{name} CALL.method=POST.");
        found.push(Fault::new(&file, problem("U001", 0, "", why), How::Needed));
    }
    let mut decls = Vec::new();
    // An empty file declares as much as none.
    let source = parts.types.as_ref();
    let source = source.filter(|text| !text.trim().is_empty());
    match source {
        None => {
            let is = parts.types.as_ref().map_or("missing", |_| "empty");
            let why = format!(
                "This file is {is}. It declares, as Aiv types, what the calls send and what the program reads of a reply."
            );
            found.push(Fault::open(&data, problem("U001", 0, "", why)));
        }
        Some(source) => {
            let (own, wrong) = types::read(name, source, sheet);
            (decls, found) = (own, found.into_iter().chain(wrong).collect());
        }
    }
    // A declaration that nobody could read makes nothing else wrong.
    let readable = !found.iter().any(Fault::is_wrong);
    let mut types = Types {
        name,
        file: &file,
        data: &data,
        decls: &decls,
        found: Vec::new(),
    };
    let mut d = destination(&slots);
    for (call, slots) in &forms {
        d.calls
            .insert((*call).into(), types.call(call, slots, readable));
    }
    let reached = types.reached(&d);
    if readable {
        types.places(sheet, source.is_some());
        types.replies(&mut d, &reached);
    } else {
        // Every rule that no type has a part in still holds.
        d.types.insert(UNSEEN.into(), unseen());
        d.error = d.error.map(|_| UNSEEN.into());
        for call in d.calls.values_mut() {
            call.reply = UNSEEN.into();
        }
    }
    let refuses = d.calls.values().any(|call| !call.refuse.is_empty());
    let open = |own: &str| {
        slots
            .iter()
            .any(|s| s.field.name == own && s.value.is_none())
    };
    if open("error") && refuses {
        d.types.insert(UNSEEN.into(), unseen());
        d.error = Some(UNSEEN.into());
    }
    let faults = d.faults();
    for fault in &faults {
        types.explain(fault, &forms);
    }
    found.append(&mut types.found);
    // What is wrong before what is open. Then the form as somebody reads it, and the
    // types from the top.
    let order: Vec<_> = sheet.rows().into_iter().map(|(name, ..)| name).collect();
    found.sort_by_key(|fault| {
        let field = fault.problem.field.as_str();
        let at = order.iter().position(|name| name == field);
        let form = fault.file == file;
        let at = at.filter(|_| form).unwrap_or(usize::MAX);
        (!fault.is_wrong(), !form, fault.problem.line, at)
    });
    if found.iter().any(Fault::is_wrong) {
        return (None, found);
    }
    if open("error") {
        d.error = None;
    }
    // Without the text that chooses, nobody can say what an object is.
    let choices = named(decls.iter().filter(|decl| decl.open()));
    for choice in &choices {
        d.choices.remove(choice);
        d.types.insert(choice.clone(), unseen());
    }
    decls.retain(|decl| decl.of.as_ref().is_none_or(|of| !choices.contains(of)));
    let judged = judged(&decls, &d);
    let mut lowered = Lowered {
        authority: granted(&file, &slots),
        stated: statements(None, &file, &slots),
        open: opened(&file, &slots),
        destination: d,
        decls,
        judged,
    };
    for (call, slots) in &forms {
        lowered.authority.extend(granted(&file, slots));
        lowered.stated.extend(statements(Some(call), &file, slots));
        lowered.open.extend(opened(&file, slots));
    }
    let sent = sent(&data, &lowered.decls, &lowered.destination);
    lowered.authority.extend(sent);
    (Some(lowered), found)
}

fn named<'a>(decls: impl Iterator<Item = &'a Decl>) -> BTreeSet<String> {
    decls.map(|decl| decl.name.clone()).collect()
}

/// The names that a recording or a claim covers. What only leaves the program
/// rests on the seal, which lists it. A set that also comes back is a statement
/// about the provider.
fn judged(decls: &[Decl], d: &Destination) -> BTreeSet<String> {
    let inputs: BTreeSet<_> = d.calls.keys().map(|call| input_type(call)).collect();
    let reply = |decl: &&Decl| decl.wraps.is_none() && !inputs.contains(&decl.name);
    let used = |set: &Decl, sent: bool| {
        let users = decls
            .iter()
            .filter(|decl| inputs.contains(&decl.name) == sent);
        let mut items = users.flat_map(|decl| &decl.items);
        items.any(|item| item.base == set.name)
    };
    let sent = |decl: &&Decl| decl.set && used(decl, true) && !used(decl, false);
    let own = decls.iter().filter(reply);
    named(own.filter(|decl| !sent(decl)))
}

/// The destination that the form gives, before its calls and types. Each value
/// was judged when it came in.
fn destination(slots: &[Slot]) -> Destination {
    let [
        host,
        port,
        timeout,
        max,
        secret,
        loopback,
        body,
        fixed,
        keep,
        error,
    ] = slots
    else {
        unreachable!("aligned with the definition")
    };
    let number = |slot: &Slot| slot.number().unwrap_or(1);
    // One of the two that is open fits the other.
    let (host, double) = match (host.value, loopback.value) {
        (Some(host), Some(double)) => (host, double == "true"),
        (Some(host), None) => (host, host == "localhost"),
        (None, Some("true")) => ("localhost", true),
        (None, _) => ("open.invalid", false),
    };
    Destination {
        host: host.into(),
        port: port.number().unwrap_or(1),
        timeout_ms: number(timeout),
        max_bytes: number(max),
        secret_env: secret.optional(),
        test_loopback: double,
        body: body.value.unwrap_or("json").into(),
        fixed: fixed.texts().unwrap_or_default(),
        keep: words(keep),
        samples: None,
        error: error.optional(),
        types: BTreeMap::new(),
        constructors: None,
        choices: BTreeMap::new(),
        calls: BTreeMap::new(),
    }
}

fn words(slot: &Slot) -> Vec<String> {
    let words = slot.stated().unwrap_or_default();
    words.into_iter().map(str::to_owned).collect()
}

/// A field or a constructor as an author names it, in the form and in the types.
pub fn field(decl: &Decl, item: Option<&Item>) -> String {
    let title = decl.title();
    match item {
        Some(item) if decl.set => format!("{title}.{}", item.constructor),
        Some(item) => format!("{title}.{}", item.name),
        None => title,
    }
}

/// The plain type that travels for one that wraps it. Any other is itself.
pub fn under<'a>(decls: &'a [Decl], base: &'a str) -> &'a str {
    let decl = decls.iter().find(|decl| decl.name == base);
    decl.and_then(|decl| decl.wraps.as_deref()).unwrap_or(base)
}

struct Types<'a> {
    name: &'a str,
    file: &'a str,
    data: &'a str,
    decls: &'a [Decl],
    found: Vec<Fault>,
}

impl<'a> Types<'a> {
    fn find(&self, name: &str) -> Option<&'a Decl> {
        self.decls.iter().find(|decl| decl.name == name)
    }

    /// A value of the form does not fit what else the contract says.
    fn value(&mut self, name: &str, why: impl Into<aiv_transition::show::Message>) {
        let problem = problem("U003", 0, name, why);
        self.found.push(Fault::wrong(self.file, problem));
    }

    /// The host cannot do what a type asks. Each limit is in the book.
    fn limit(&mut self, decl: &Decl, item: Option<&Item>, why: &'static str) {
        let line = item.map_or(decl.line, |item| item.line);
        let problem = problem("U004", line, &field(decl, item), why);
        self.found.push(Fault::wrong(self.data, problem));
    }

    fn open(&mut self, file: &str, line: usize, name: &str, why: String, how: How) {
        let problem = problem("U001", line, name, why);
        self.found.push(Fault::new(file, problem, how));
    }

    /// A call with the inputs that the types declare for it.
    fn call(&mut self, call: &str, slots: &[Slot], readable: bool) -> Call {
        let [method, path, sequence, inputs, reply, accept, refuse] = slots else {
            unreachable!("aligned with the definition")
        };
        // Without one of the two nobody can say that an input has no place.
        let method = method.value.filter(|_| path.value.is_some());
        let mut spec = Call {
            method: method.unwrap_or("POST").into(),
            path: path.value.unwrap_or("/").into(),
            headers: BTreeMap::new(),
            inputs: Vec::new(),
            distinct: BTreeMap::new(),
            // Nobody has named the reply yet, and any success is one.
            reply: reply.optional().unwrap_or(UNSEEN.into()),
            accept: match accept.value {
                None => (200..=299).collect(),
                Some(_) => accept.numbers().unwrap_or_default(),
            },
            refuse: refuse.numbers().unwrap_or_default(),
            sequence: sequence.number().unwrap_or(1),
        };
        let pieces = types::pieces(&spec.path);
        let neutral = || pieces.iter().map(|name| format!("{name}:String")).collect();
        let record = input_type(call);
        let decl = self.find(&record).filter(|_| readable);
        let Some(decl) = decl else {
            if inputs.value == Some("none") && readable {
                return spec;
            }
            spec.inputs = neutral();
            if readable {
                let field = |name: &str| (name.to_owned(), "String".to_owned());
                let mut example: Vec<_> = pieces.iter().map(|name| field(name)).collect();
                let none = match example.is_empty() {
                    true => format!(" If the call sends nothing, give {}=none.", inputs.name),
                    false => String::new(),
                };
                if example.is_empty() {
                    example.push(field("NAME"));
                }
                let why = format!(
                    "{} declares no {record} yet. Declare it with a field for each value that the call sends, as {}.{none}",
                    self.data,
                    types::declaration(&record, &example)
                );
                self.open(self.file, 0, &inputs.name, why, How::Needed);
            }
            return spec;
        };
        if inputs.value == Some("none") {
            spec.inputs = neutral();
            let why = format!(
                "{} declares {record}, the inputs of this call. Write {record}, or take the type out.",
                self.data
            );
            self.value(&inputs.name, why);
            return spec;
        }
        if !decl.record() {
            spec.inputs = neutral();
            self.limit(decl, None, limit::INPUT);
            return spec;
        }
        self.confusable(decl);
        for item in &decl.items {
            let own = field(decl, Some(item));
            // A list or a value that may be missing travels as it is, which no
            // input does.
            let plain = under(self.decls, &item.base);
            let plain = Some(plain).filter(|_| item.single());
            spec.inputs
                .push(plain.map_or(item.row(), |plain| item.row_as(plain)));
            if plain.is_some_and(|plain| plain != item.base) {
                spec.distinct.insert(item.name.clone(), item.base.clone());
            }
            if item.given && item.in_path {
                self.value(&own, rule::TWICE);
            } else if let Place::Header(header) = &item.place {
                let old = spec.headers.insert(header.clone(), item.name.clone());
                if let Some(old) = old {
                    spec.headers.insert(header.clone(), old);
                    self.value(&own, rule::HEADER);
                }
            }
        }
        spec
    }

    /// Aiv passes inputs by position, so two of one plain type could change places
    /// and still compile. Two of one declared type are the author's statement that
    /// they hold the same kind of value.
    fn confusable(&mut self, decl: &Decl) {
        for (i, item) in decl.items.iter().enumerate() {
            let twin = decl.items[..i].iter().find(|other| other.base == item.base);
            let Some(twin) = twin.filter(|_| item.single() && types::plain(&item.base)) else {
                continue;
            };
            let own = aiv_transition::pascal(&item.name);
            let why = format!(
                "{} is {} too. Declare {} and give {} that type.",
                twin.name,
                item.base,
                types::wrapper(&own, &item.base),
                item.name
            );
            let problem = problem("U008", item.line, &field(decl, Some(item)), why);
            self.found.push(Fault::wrong(self.data, problem));
        }
    }

    /// The types that a reply or a refusal holds.
    fn reached(&self, d: &Destination) -> BTreeSet<String> {
        let replies = d.calls.values().map(|call| call.reply.clone());
        let mut next: Vec<_> = replies.chain(d.error.clone()).collect();
        let mut reached = BTreeSet::new();
        while let Some(name) = next.pop() {
            let own = |decl: &&Decl| decl.name == name || decl.of.as_ref() == Some(&name);
            let items = self.decls.iter().filter(own).flat_map(|decl| &decl.items);
            let inner: Vec<_> = items.map(|item| item.base.clone()).collect();
            if reached.insert(name) {
                next.extend(inner);
            }
        }
        reached
    }

    /// Nothing in the form is without a meaning.
    fn places(&mut self, sheet: &Sheet, declared: bool) {
        for own in sheet.places().keys().filter(|_| declared) {
            let ty = own.split('.').next().unwrap_or("");
            if self.find(ty).is_none() {
                let why = format!("{} declares no {ty} yet.", self.data);
                self.open(self.file, 0, own, why, How::Open);
            } else if !types::names(ty, self.decls).iter().any(|n| n.name == *own) {
                let known = super::sheet::lacks(ty, self.decls);
                let why = format!("{known} aivk contract fill {} drops it.", self.name);
                let problem = problem("U002", 0, own, why);
                self.found.push(Fault::wrong(self.file, problem));
            }
        }
    }

    /// Every type that comes back, as the manifest declares one.
    fn replies(&mut self, d: &mut Destination, reached: &BTreeSet<String>) {
        let inputs: BTreeSet<_> = d.calls.keys().map(|call| input_type(call)).collect();
        // The record of a call that is not in the form yet.
        let waits = |decl: &&Decl| {
            let name = &decl.name;
            decl.record()
                && name.ends_with("Input")
                && !inputs.contains(name)
                && !reached.contains(name)
        };
        let sends = |decl: &&Decl| inputs.contains(&decl.name) || waits(decl);
        for decl in self.decls {
            let base = |item: &Item| item.base == decl.name;
            let mut users = self.decls.iter().filter(sends);
            if waits(&decl) {
                let why = "No call of the form takes these inputs yet.";
                self.open(self.data, decl.line, &decl.name, why.into(), How::Open);
            } else if decl.wraps.is_some() && !users.any(|decl| decl.items.iter().any(base)) {
                let why = "No input of a call has this type yet. It keeps one input from being mistaken for another.";
                self.open(self.data, decl.line, &decl.name, why.into(), How::Open);
            }
        }
        let mut names = BTreeMap::new();
        let mut undeclared: BTreeSet<_> = d.calls.values().map(|c| c.reply.clone()).collect();
        undeclared.extend(d.error.clone());
        let reply = |decl: &&Decl| decl.wraps.is_none() && !sends(decl);
        for decl in self.decls.iter().filter(reply) {
            for item in &decl.items {
                undeclared.insert(item.base.clone());
                if item.travels_out() {
                    let why = "A header carries an input of a call, and this comes back.";
                    self.value(&field(decl, Some(item)), why);
                }
            }
            for item in decl.items.iter().filter(|_| decl.set) {
                let text = format!("{}.{}", decl.name, item.name);
                names.insert(text, item.constructor.clone());
            }
            let rows = decl.rows();
            if let Some(choice) = &decl.of {
                names.insert(decl.name.clone(), decl.constructor.clone());
                let text = decl.text().to_owned();
                let choice = d.choices.get_mut(choice).expect("it stands first");
                choice.cases.push(Case { text, rows });
            } else if decl.choice {
                let by = decl.by.as_ref().map(|(by, _)| by.clone());
                if by.is_none() {
                    let why = "Still open. It takes key.key, the place of the text that says which constructor an object is. aivk contract fill finds it if a recording shows it.";
                    let name = format!("{}.by", decl.name);
                    self.open(self.file, 0, &name, why.into(), How::Open);
                }
                let choice = Choice {
                    by: by.unwrap_or("type".into()),
                    other: decl.other.clone(),
                    cases: Vec::new(),
                };
                d.choices.insert(decl.name.clone(), choice);
            } else {
                d.types.insert(decl.name.clone(), rows);
            }
        }
        d.constructors = Some(names);
        for name in undeclared {
            if !name.is_empty() && !types::plain(&name) && self.find(&name).is_none() {
                d.types.insert(name, unseen());
            }
        }
        self.undeclared(d);
    }

    /// A reply that nobody has declared yet.
    fn undeclared(&mut self, d: &Destination) {
        let calls = d.calls.iter();
        let calls = calls.map(|(call, spec)| (format!("{call}.reply"), &spec.reply));
        let error = d.error.iter().map(|error| ("error".to_owned(), error));
        let named: Vec<_> = calls.chain(error).collect();
        for (own, name) in named {
            if name != UNSEEN && self.find(name).is_none() {
                let why = format!(
                    "{} declares no {name} yet. Record a reply, and the Kit prints a declaration to choose from.",
                    self.data
                );
                self.open(self.file, 0, &own, why, How::Open);
            }
        }
    }

    /// Say a broken rule of the destination where the author can correct it: at a
    /// value of the form, or at a declaration.
    fn explain(&mut self, fault: &aiv_transition::Fault, forms: &[(&str, Vec<Slot>)]) {
        let why = fault.why;
        let refused = |own: &str, call: &str| {
            let slots = forms.iter().filter(|(name, _)| *name == call);
            let mut slots = slots.flat_map(|(_, slots)| slots);
            let slot = slots.find(|slot| slot.field.name == own);
            slot.map(|slot| slot.refuse())
        };
        match &fault.at {
            At::Key(key) if why == rule::RECORD => {
                let why = format!("{} declares it, and it is no record.", self.data);
                self.value(key, why);
            }
            At::Key(key) => self.value(key, why),
            // An empty form is open and not wrong.
            At::Calls if forms.is_empty() => {}
            At::Calls => self.value("", why),
            At::Call(_, "inputs") if why == limit::INPUTS => {
                let At::Call(call, _) = &fault.at else {
                    unreachable!("matched above")
                };
                if let Some(decl) = self.find(&input_type(call)) {
                    self.limit(decl, None, why);
                }
            }
            At::Call(call, "reply") => {
                let why = format!("{} declares it, and it is no record.", self.data);
                self.value(&format!("{call}.reply"), why);
            }
            At::Call(call, key) => match refused(key, call).filter(|_| why == rule::VALUE) {
                Some(problem) => self.found.push(Fault::wrong(self.file, problem)),
                None => self.value(&format!("{call}.{key}"), why),
            },
            At::Piece(call, name) => {
                let own = format!("{call}.path");
                let record = input_type(call);
                let input = self.find(&record);
                let item = input.and_then(|d| d.items.iter().find(|item| item.name == *name));
                let why = match item {
                    None => format!(
                        "{{{name}}} is no input of this call. Correct it, or give {record} a field of that name."
                    ),
                    Some(item) => format!(
                        "{{{name}}} is no String but {}. {}",
                        under(self.decls, &item.base),
                        rule::CARRIES
                    ),
                };
                self.value(&own, why);
            }
            At::Input(call, i) => {
                let Some(decl) = self.find(&input_type(call)) else {
                    return;
                };
                let Some(item) = decl.items.get(*i) else {
                    return;
                };
                let own = field(decl, Some(item));
                let other = fault.with.and_then(|i| decl.items.get(i));
                if why == limit::INPUT {
                    self.limit(decl, Some(item), why);
                } else if why == rule::BODILESS && !item.given {
                    let why = format!(
                        "{own} has no place, and this call sends no body. Write {{{}}} here as a whole segment or query value, or give it a header.",
                        item.name
                    );
                    self.value(&format!("{call}.path"), why);
                } else {
                    // The form says a place that somebody gave.
                    let given = other.filter(|_| !item.given).unwrap_or(item);
                    self.value(&field(decl, Some(given)), why);
                }
            }
            At::Type(name, row) => {
                let Some(decl) = self.find(name) else {
                    return self.unknown(name);
                };
                let item = row.and_then(|row| decl.items.get(row));
                let other = fault.with.and_then(|row| decl.items.get(row));
                let given = item.filter(|item| item.given);
                let given = given.or(other.filter(|item| item.given));
                self.declared(decl, item, given.map(|item| field(decl, Some(item))), why);
            }
            At::Case(name, i, row) => {
                let case = |i: usize| {
                    let mut cases = self.decls.iter();
                    cases
                        .by_ref()
                        .filter(|decl| decl.of.as_ref() == Some(name))
                        .nth(i)
                };
                let Some(decl) = case(*i) else {
                    return self.unknown(name);
                };
                let item = row.and_then(|row| decl.items.get(row));
                let given = match item {
                    Some(item) => item.given.then(|| field(decl, Some(item))),
                    None => {
                        let other = fault.with.and_then(case);
                        let own = Some(decl).filter(|decl| decl.given);
                        let own = own.or(other.filter(|decl| decl.given));
                        own.map(|decl| decl.title())
                    }
                };
                self.declared(decl, item, given, why);
            }
        }
    }

    /// `given` is the value of the form that has a part in it.
    fn declared(
        &mut self,
        decl: &Decl,
        item: Option<&Item>,
        given: Option<String>,
        why: &'static str,
    ) {
        if why == rule::ENTRY {
            // The type inside has the key, and somebody gave that its place.
            let inner = item.and_then(|item| self.find(&item.base));
            let key = |decl: &&Decl| decl.items.iter().any(|item| item.place == Place::Key);
            let inner = inner.filter(key).and_then(|decl| {
                let mut items = decl.items.iter();
                let item = items.find(|item| item.place == Place::Key);
                Some(field(decl, Some(item?)))
            });
            let own = given.or(inner).unwrap_or_else(|| field(decl, item));
            return self.value(&own, why);
        }
        // The form says no text, and the one that the name makes is no text either.
        let text = match item {
            Some(item) if decl.set => item.name.as_str(),
            None if decl.of.is_some() => decl.text(),
            _ => "",
        };
        if why == rule::VALUE && text.len() > 64 {
            let why = "A text of the provider has at most 64 characters, and this name makes a longer one. Give the text that the provider writes.";
            return self.value(&field(decl, item), why);
        }
        match given.filter(|_| why == rule::TEXTS) {
            // Two names never say one text, so somebody gave one of them.
            Some(own) => self.value(&own, why),
            None if limit::ALL.contains(&why) => self.limit(decl, item, why),
            None => self.unknown(&decl.name),
        }
    }

    /// Every rule has a place above. If one has none, the contract is refused all
    /// the same.
    fn unknown(&mut self, name: &str) {
        let why = "The Kit has no word for what is wrong here. Please report it.";
        let problem = problem("U000", 0, name, why);
        self.found.push(Fault::wrong(self.data, problem));
    }
}
