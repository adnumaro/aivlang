//! `aivk walk` goes from page to page as a person does, and judges each one. A program beside
//! the host of the pages gives them (`runtime/beam/walk.hrl`), so nothing is served and no
//! database runs. Its records come from the type and the rule of the service.
use super::{
    Defect, Functions, functions, rules, tell,
    tree::{self, Page, quoted},
};
use crate::{
    Diagnostic,
    acts::Acts,
    backend,
    pages::{Site, binary, word},
    project::Checked,
    runtime,
};
use aiv_core::ast::{
    Pattern, TypedConstant, TypedExpr, TypedPattern,
    visit::{self, Visit},
};
use aiv_transition::show::{self, Message, Name, Shown};
use aiv_transition::shown;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet, VecDeque},
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Stdio},
};

/// The pages that each person gets at most, unless `--limit` says another number.
const LIMIT: usize = 1000;
/// The pages without an address of their own, as the program knows them.
const ALONE: [&str; 2] = ["404.html", "failed"];

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// The pages that each person gets at most.
    #[arg(long, default_value_t = LIMIT, value_name = "PAGES")]
    limit: usize,
    #[arg(long)]
    pub json: bool,
}

/// The texts and the numbers that these functions compare or write.
#[derive(Default)]
struct Literals {
    texts: BTreeSet<String>,
    numbers: BTreeSet<i64>,
}

impl Literals {
    fn number(&mut self, text: &str) {
        self.numbers.extend(text.replace('_', "").parse::<i64>());
    }
}

impl<'ast> Visit<'ast> for Literals {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        match expr {
            TypedExpr::String { value, .. } => drop(self.texts.insert(value.to_string())),
            TypedExpr::Int { value, .. } => self.number(value),
            _ => visit::visit_typed_expr(self, expr),
        }
    }
    fn visit_typed_constant(&mut self, constant: &'ast TypedConstant) {
        match constant {
            TypedConstant::String { value, .. } => drop(self.texts.insert(value.to_string())),
            TypedConstant::Int { value, .. } => self.number(value),
            _ => visit::visit_typed_constant(self, constant),
        }
    }
    fn visit_typed_pattern(&mut self, pattern: &'ast TypedPattern) {
        match pattern {
            Pattern::String { value, .. } => drop(self.texts.insert(value.to_string())),
            Pattern::Int { value, .. } => self.number(value),
            _ => visit::visit_typed_pattern(self, pattern),
        }
    }
}

/// What the rule of the service compares, and the pages that the contract names in `write`.
fn given(app: &Checked, functions: &Functions, site: &Site) -> String {
    let mut found = Literals::default();
    let rule = super::reached(functions, vec![format!("{}.main", app.entry)]);
    for (module, name, fun) in functions {
        if app.web.is_some() && rule.contains(&format!("{module}.{name}")) {
            found.visit_typed_function(fun);
        }
    }
    // The walk has texts of its own for these, and a sentence for a person is no condition.
    let texts = found
        .texts
        .iter()
        .filter(|text| (1..=40).contains(&text.len()));
    let texts: Vec<_> = texts.take(12).map(|text| binary(text)).collect();
    let numbers = found.numbers.iter().take(12).map(i64::to_string);
    let numbers: Vec<_> = numbers.collect();
    let written = match &site.write {
        None => "[]".to_owned(),
        Some(name) => {
            let (module, name) = name.split_once('.').expect("a judged name");
            format!("'{}':'{name}'()", backend::beam_name(module))
        }
    };
    format!(
        "walk_words() -> [{}].\nwalk_numbers() -> [{}].\nwalk_written() -> {written}.\nwalk_tags() -> [{}].\n",
        texts.join(","),
        numbers.join(","),
        app.acts.as_ref().map_or_else(String::new, Acts::tags)
    )
}

/// The program that gives one page after the other.
struct Program {
    dir: tempfile::TempDir,
    child: Child,
    ask: ChildStdin,
    told: BufReader<ChildStdout>,
}

struct Answer {
    /// `page`, `lost`, `closed`, `failed` or `none`.
    what: String,
    address: String,
    kind: String,
    text: String,
}

impl Program {
    fn start(app: &Checked, own: &str) -> Result<Program, Diagnostic> {
        let (dir, mut command) = runtime::walked(app, own)?;
        let said = fs::File::create(dir.path().join("said"))?;
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(said);
        let mut child = command.spawn()?;
        let ask = child.stdin.take().expect("a pipe");
        let told = BufReader::new(child.stdout.take().expect("a pipe"));
        Ok(Program {
            dir,
            child,
            ask,
            told,
        })
    }

    fn answer(&mut self) -> Result<Answer, Diagnostic> {
        let mut line = String::new();
        self.told.read_line(&mut line)?;
        if let [what, address, kind, size] = line.trim_end().split('\t').collect::<Vec<_>>()[..] {
            let size = size.parse().unwrap_or_default();
            let mut text = vec![0; size];
            self.told.read_exact(&mut text)?;
            return Ok(Answer {
                what: what.into(),
                address: address.into(),
                kind: kind.into(),
                text: String::from_utf8_lossy(&text).into_owned(),
            });
        }
        let _ = self.child.wait();
        let said = fs::read_to_string(self.dir.path().join("said")).unwrap_or_default();
        Err(Diagnostic::project(
            "R001",
            Message::framed("The walk has lost its program. ".into(), &said),
        ))
    }

    fn page(&mut self, world: &str, person: &str, address: &str) -> Result<Answer, Diagnostic> {
        writeln!(self.ask, "{world}\t{person}\t{address}")?;
        self.answer()
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A place in the source, as a finding has it.
type Place = Option<(String, u32)>;

fn placed(page: &Page, mut at: usize) -> Place {
    while page.nodes[at].place.is_none() && at > 0 {
        at = page.nodes[at].parent;
    }
    let place = page.nodes[at].place;
    place.map(|(module, offset)| (module.to_owned(), offset))
}

/// An address that a page leads to, and the call that writes it.
struct Way {
    to: String,
    from: String,
    place: Place,
}

/// Where a person can go from a page without changing anything: its links and its searches.
fn ways(page: &Page, from: &str) -> Vec<Way> {
    let way = |to: &str, at: usize| Way {
        to: to.to_owned(),
        from: from.to_owned(),
        place: placed(page, at),
    };
    let mut all = Vec::new();
    for (at, node) in page.nodes.iter().enumerate() {
        let get = |name: &str| node.get(name).unwrap_or_default();
        if node.tag == "a" && get("href").starts_with('/') {
            all.push(way(get("href").split('#').next().unwrap_or_default(), at));
        }
        if node.tag == "form" && get("method") != "post" && get("action").starts_with('/') {
            let sent = searches(page, at);
            all.extend(
                sent.iter()
                    .map(|query| way(&format!("{}{query}", get("action")), at)),
            );
        }
    }
    all
}

/// The names and the values that a form sends as it stands, and for each control with choices
/// its name with every other value. A box that nobody ticks sends none.
type Sent = (Vec<(String, String)>, Vec<(String, Option<String>)>);

fn sent(page: &Page, form: usize) -> Sent {
    let (mut own, mut other) = Sent::default();
    for at in page.inside(form) {
        let node = &page.nodes[at];
        let Some(name) = node.get("name").map(str::to_owned) else {
            continue;
        };
        let value = node.get("value").unwrap_or_default().to_owned();
        match (node.tag, node.get("type").unwrap_or_default()) {
            ("select", _) => {
                let options: Vec<_> = page
                    .inside(at)
                    .filter(|at| page.nodes[*at].tag == "option")
                    .map(|at| &page.nodes[at])
                    .collect();
                let chosen = options.iter().find(|node| node.get("selected").is_some());
                let chosen = chosen
                    .or(options.first())
                    .and_then(|node| node.get("value"));
                own.push((name.clone(), chosen.unwrap_or_default().to_owned()));
                let rest = options.iter().filter_map(|node| node.get("value"));
                let rest = rest.filter(|value| Some(*value) != chosen && !value.is_empty());
                other.extend(rest.map(|value| (name.clone(), Some(value.to_owned()))));
            }
            ("input", "radio" | "checkbox") => match node.get("checked") {
                Some(_) => {
                    own.push((name.clone(), value));
                    if node.get("type") == Some("checkbox") {
                        other.push((name, None));
                    }
                }
                None => other.push((name, Some(value))),
            },
            ("textarea", _) => own.push((name, page.words(at))),
            ("input", _) => own.push((name, value)),
            ("button", _) => other.push((name, Some(value))),
            _ => {}
        }
    }
    (own, other)
}

/// These pairs as a browser writes them, with another value for one name.
fn query(own: &[(String, String)], changed: Option<(&str, Option<&str>)>) -> String {
    let kept = own
        .iter()
        .filter(|(name, _)| changed.is_none_or(|(other, _)| name != other));
    let kept = kept.map(|(name, value)| (&**name, &**value));
    let new = changed.and_then(|(name, value)| Some((name, value?)));
    let pairs = kept.chain(new);
    let pairs = pairs.map(|(name, value)| format!("{}={}", encoded(name), encoded(value)));
    pairs.collect::<Vec<_>>().join("&")
}

/// What a browser sends from this search as it stands, and once for each other choice in it.
fn searches(page: &Page, form: usize) -> Vec<String> {
    let (own, other) = sent(page, form);
    let other = other
        .iter()
        .map(|(name, value)| Some((&**name, value.as_deref())));
    std::iter::once(None)
        .chain(other)
        .map(|changed| format!("?{}", query(&own, changed)))
        .collect()
}

/// A form with a value that its control does not show: the act, the field, the value and what
/// somebody could send.
struct Unshown {
    act: String,
    field: String,
    value: String,
    body: String,
}

/// A control shows the choices that the view gives it, and the type can have more.
fn unshown(page: &Page, acts: &Acts) -> Vec<Unshown> {
    let mut all = Vec::new();
    let forms = (0..page.nodes.len()).filter(|at| page.nodes[*at].tag == "form");
    for form in forms {
        let (mut own, other) = sent(page, form);
        let act = own.iter().find(|(name, _)| name == "Act");
        let Some(act) = act.and_then(|(_, value)| value.split(' ').next().map(str::to_owned))
        else {
            continue;
        };
        for (name, value) in own.iter_mut().filter(|(_, value)| value.trim().is_empty()) {
            *value = acts.plain(&act, name).unwrap_or_default();
        }
        let given: BTreeSet<_> = own.iter().map(|(name, _)| name.clone()).collect();
        let chooses = |node: &&tree::Node| {
            matches!(node.tag, "select" | "button")
                || matches!(node.get("type"), Some("radio" | "checkbox"))
        };
        let nodes = page.inside(form).map(|at| &page.nodes[at]);
        let fields: BTreeSet<_> = nodes
            .filter(chooses)
            .filter_map(|node| node.get("name"))
            .collect();
        for field in fields {
            let shown = |value: &String| {
                other
                    .iter()
                    .any(|(name, other)| name == field && other.as_ref() == Some(value))
                    || own
                        .iter()
                        .any(|(name, other)| name == field && other == value)
            };
            let values = acts.values(&act, field).unwrap_or_default();
            // A group in which nobody has chosen anything sends nothing.
            let mut rest = own.clone();
            for (name, value) in other
                .iter()
                .filter(|(name, _)| !given.contains(name) && name != field)
            {
                if rest.iter().all(|(own, _)| own != name) {
                    rest.extend(value.clone().map(|value| (name.clone(), value)));
                }
            }
            for (value, name) in values.into_iter().filter(|(value, _)| !shown(value)) {
                all.push(Unshown {
                    act: act.clone(),
                    field: field.to_owned(),
                    body: query(&rest, Some((field, Some(&value)))),
                    value: name,
                });
            }
        }
    }
    all
}

fn encoded(text: &str) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte);
    let one = |byte: u8| match plain(byte) {
        true => char::from(byte).to_string(),
        false => format!("%{byte:02X}"),
    };
    text.bytes().map(one).collect()
}

/// A page that a person got.
struct Seen {
    address: String,
    kind: String,
    title: String,
    place: Place,
    ids: HashSet<String>,
}

/// Everything that the walk of a program found out.
#[derive(Default)]
struct Walk {
    found: Vec<Defect>,
    known: BTreeMap<(&'static str, String), usize>,
    judged: HashSet<String>,
    /// The acts that some page offers, as the hidden value of a form names them.
    offered: BTreeSet<String>,
    /// Kinds of pages that somebody got.
    kinds: BTreeSet<String>,
    /// The known addresses of each kind that were left out.
    left: BTreeMap<String, usize>,
    /// What the walk could not ask the service.
    unasked: BTreeSet<String>,
}

impl Walk {
    fn say(
        &mut self,
        code: &'static str,
        rule: &'static str,
        once: String,
        place: Place,
        page: &str,
        message: String,
    ) {
        let found = &mut self.found;
        // A layout has its defects once, however many pages use it.
        let at = *self.known.entry((rule, once)).or_insert_with(|| {
            found.push(Defect {
                code,
                rule,
                message,
                place,
                pages: BTreeSet::new(),
            });
            found.len() - 1
        });
        if !page.is_empty() {
            found[at].pages.insert(page.to_owned());
        }
    }
}

/// The page that a person has in a sentence.
fn who(person: &str) -> String {
    match person {
        "nobody" => "somebody who has not signed in".into(),
        "editor" => "an editor".into(),
        "owner" => "the owner".into(),
        other => format!("a {other}"),
    }
}

/// Where every walk of a program starts.
struct Plan<'a> {
    site: &'a Site,
    acts: Option<&'a Acts>,
    starts: Vec<String>,
    /// The keys of the records, for a page of one that no other page leads to. Somebody gets
    /// its address in a message.
    keys: Vec<String>,
    limit: usize,
}

impl Walk {
    /// A page that leads nowhere else, for this person. A link to itself is no way out, and the
    /// button to sign out is none either.
    fn dead_end(&mut self, page: &Page, answer: &Answer, person: &str) {
        let own = |to: &str| to.split('#').next() == Some(&*answer.address);
        let leads = |node: &tree::Node| match node.tag {
            "form" => node.get("action") != Some("/aiv/session/end"),
            "a" => node
                .get("href")
                .is_some_and(|to| !to.starts_with('#') && !own(to)),
            _ => false,
        };
        if !page.nodes.iter().any(leads) {
            let place = placed(page, page.find("main").unwrap_or_default());
            let message = format!(
                "{} has no link to another page, no form and no button for {}, who can only go back. Put a link into it, as html.a(Home, [html.text(\"...\")]).",
                answer.address,
                who(person)
            );
            self.say(
                "Y017",
                "dead-end",
                answer.kind.clone(),
                place,
                &answer.address,
                message,
            );
        }
    }
}

/// Go through every page that this person reaches in this world, and give their kinds.
fn person(
    program: &mut Program,
    walk: &mut Walk,
    plan: &Plan,
    (world, person): (&str, &str),
    count: &mut usize,
) -> Result<BTreeSet<String>, Diagnostic> {
    let limit = plan.limit;
    let mut met = BTreeSet::new();
    let mut asked = HashSet::new();
    let mut known = HashSet::new();
    let mut queues = BTreeMap::<String, VecDeque<(String, Option<Way>)>>::new();
    let mut seen = Vec::<Seen>::new();
    let mut anchors = Vec::<(String, String, Way)>::new();
    let starts = plan.starts.iter();
    let mut open: Vec<_> = starts.map(|start| (start.clone(), None)).collect();
    let mut keyed = world == "empty";
    loop {
        for (to, way) in open.drain(..) {
            if !asked.insert(to.clone()) {
                continue;
            }
            let own = program.page(world, "-", &to)?;
            // Any other address on the site is a file, which `aivk check` has looked for.
            if own.what == "page" && known.insert(own.address.clone()) {
                met.insert(own.kind.clone());
                queues
                    .entry(own.kind)
                    .or_default()
                    .push_back((own.address, way));
            }
        }
        if *count >= limit {
            for (kind, rest) in &queues {
                *walk.left.entry(kind.clone()).or_default() += rest.len();
            }
            break;
        }
        // One page of each kind in turn, so a list without an end takes nothing from the others.
        let turn: Vec<_> = queues
            .values_mut()
            .filter_map(VecDeque::pop_front)
            .collect();
        if turn.is_empty() {
            if std::mem::replace(&mut keyed, true) {
                break;
            }
            let alone = plan
                .site
                .pages
                .iter()
                .filter(|page| !met.contains(&page.name));
            let own =
                alone.flat_map(|page| plan.keys.iter().filter_map(|key| page.filled(Some(key))));
            open.extend(own.map(|address| (address, None)));
            continue;
        }
        for (address, way) in turn {
            if *count >= limit {
                let kind = program.page(world, "-", &address)?.kind;
                *walk.left.entry(kind).or_default() += 1;
                continue;
            }
            let answer = program.page(world, person, &address)?;
            *count += usize::from(matches!(&*answer.what, "page" | "failed"));
            walk.kinds.insert(answer.kind.clone());
            match &*answer.what {
                "page" => {
                    let page = read(walk, &answer)?;
                    if plan.site.pages.len() > 1 {
                        walk.dead_end(&page, &answer, person);
                    }
                    let get = |node: &tree::Node, name: &str| node.get(name).map(str::to_owned);
                    for node in &page.nodes {
                        if node.get("name") == Some("Act") {
                            let act = node.get("value").unwrap_or_default();
                            let act = act.split(' ').next().unwrap_or_default();
                            walk.offered.insert(act.to_owned());
                        }
                    }
                    for (at, node) in page.nodes.iter().enumerate() {
                        if node.tag == "a"
                            && let Some((to, id)) =
                                node.get("href").and_then(|to| to.split_once('#'))
                            && to.starts_with('/')
                            && !id.is_empty()
                        {
                            let way = Way {
                                to: to.to_owned(),
                                from: answer.address.clone(),
                                place: placed(&page, at),
                            };
                            anchors.push((answer.address.clone(), rules::decoded(id), way));
                        }
                    }
                    let more = plan.acts.filter(|_| person != "nobody");
                    for one in more.map(|acts| unshown(&page, acts)).unwrap_or_default() {
                        let once = format!("{} {} {}", one.act, one.field, one.value);
                        // The body of a form is no address, and none begins with this sign.
                        if walk.known.contains_key(&("hidden-choice", once.clone())) {
                            continue;
                        }
                        let name = plan
                            .acts
                            .and_then(|acts| acts.spelled(&one.act))
                            .unwrap_or(&one.act);
                        match &*program.page(world, person, &format!("!{}", one.body))?.what {
                            "page" => {}
                            "unasked" => {
                                walk.unasked.insert(format!("what the service says to {name} with {}, which no control shows", one.value));
                                continue;
                            }
                            _ => continue,
                        }
                        let message = format!(
                            "The control of {} in the form for {name} on {} does not show {}, and the service takes it from {}. What a control shows is no limit for what somebody sends. Put the condition in the rule or the rights, or show the choice.",
                            one.field,
                            answer.address,
                            one.value,
                            who(person)
                        );
                        walk.say(
                            "Y018",
                            "hidden-choice",
                            once,
                            None,
                            &answer.address,
                            message,
                        );
                    }
                    open.extend(
                        ways(&page, &answer.address)
                            .into_iter()
                            .map(|way| (way.to.clone(), Some(way))),
                    );
                    seen.push(Seen {
                        address: answer.address.clone(),
                        kind: answer.kind.clone(),
                        title: page.title(),
                        place: placed(&page, page.find("main").unwrap_or_default()),
                        ids: page
                            .nodes
                            .iter()
                            .filter_map(|node| get(node, "id"))
                            .collect(),
                    });
                }
                "lost" => {
                    if let Some(way) = way {
                        let once = format!("{:?}{}", way.place, answer.kind);
                        walk.say("Y014", "lost-page", once, way.place, &way.from, format!("{} leads to {address}, and {} gets no page there, because the view gives an Error. Leave the link out where there is nothing to show, or give the page a text for this case.", way.from, who(person)));
                    }
                }
                "failed" => {
                    let (why, place) = answer.text.split_once('\t').unwrap_or_default();
                    let why = super::stopped(why, place);
                    let once = format!("{}{why}", answer.kind);
                    walk.say("Y015", "failed-page", once, None, &address, format!("The view {why} for {address}, so {} gets the page for a failure. The service accepts the records that this page shows. Give the view a row for them.", who(person)));
                }
                // The page for signing in stands there, which the contract names.
                "closed" => {
                    if !answer.text.is_empty() {
                        *count += usize::from(!walk.judged.contains(&answer.text));
                        let page = read(walk, &answer)?;
                        walk.dead_end(&page, &answer, person);
                    }
                }
                _ => {}
            }
        }
    }
    let pages: BTreeMap<&str, &Seen> = seen.iter().map(|page| (&*page.address, page)).collect();
    for (from, id, way) in anchors {
        let to = program.page(world, "-", &way.to)?.address;
        // Whether the part is there shows only on a page that this person got.
        let Some(own) = pages.get(&*to) else {
            continue;
        };
        if !own.ids.contains(&id) && !id.eq_ignore_ascii_case("top") {
            let once = format!("{:?}{id}", way.place);
            let message = format!(
                "The link leads to the part {} of {}, and that page has no part with this id. Put html.id({}) in the list of the part that it means.",
                quoted(&id),
                own.address,
                quoted(&id)
            );
            walk.say("Y003", "far-fragment", once, way.place, &from, message);
        }
    }
    titles(walk, &seen);
    Ok(met)
}

/// The page in the text of an answer, with what is wrong in it.
fn read<'a>(walk: &mut Walk, answer: &'a Answer) -> Result<Page<'a>, Diagnostic> {
    let page = tree::read(&answer.text).ok_or_else(|| super::unread(&answer.address))?;
    if walk.judged.insert(answer.text.clone()) {
        for finding in rules::judge(&page) {
            let place = finding
                .place
                .map(|(module, offset)| (module.to_owned(), offset));
            let once = match &place {
                Some(place) => format!("{place:?}"),
                None => finding.message.clone(),
            };
            walk.say(
                finding.code,
                finding.rule,
                once,
                place,
                &answer.address,
                finding.message,
            );
        }
    }
    Ok(page)
}

/// Two kinds of pages with one title, and a kind whose pages all have the same one.
fn titles(walk: &mut Walk, seen: &[Seen]) {
    let path = |page: &Seen| {
        page.address
            .split('?')
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    let mut kinds = BTreeMap::<&str, BTreeMap<String, &Seen>>::new();
    let mut titles = BTreeMap::<&str, &Seen>::new();
    for page in seen {
        kinds
            .entry(&page.kind)
            .or_default()
            .entry(path(page))
            .or_insert(page);
        let first = *titles.entry(&page.title).or_insert(page);
        if first.kind != page.kind {
            let mut both = [&*first.kind, &*page.kind];
            both.sort();
            walk.say("Y013", "same-title", both.join(" "), page.place.clone(), &page.address, format!("{} and {} have the title {}, so nobody can tell them apart in a list of tabs. Say in each title what its page is about.", first.address, page.address, quoted(&page.title)));
        }
    }
    for (kind, all) in kinds {
        let mut pages = all.values();
        if let (Some(first), Some(second)) = (pages.next(), pages.next())
            && pages.all(|page| page.title == first.title)
            && first.title == second.title
        {
            walk.say("Y013", "one-title", kind.to_owned(), second.place.clone(), &second.address, format!("{} and {} have the title {}, and so has every page of the kind {kind}. Nobody can tell them apart in a list of tabs. Put into the title what the page shows, such as the name of the record.", first.address, second.address, quoted(&first.title)));
        }
    }
}

/// Walk through the pages of a project. The answer says whether all of them are right.
pub(crate) fn run(root: &Path, app: &Checked, args: &Args) -> Result<bool, Diagnostic> {
    let Some(site) = &app.pages else {
        return Err(Diagnostic::project(
            "Y010",
            "This project has no site, so there is no page to walk to. aivk judge judges the equations that give an Html. A site has a form in contracts/pages/.",
        ));
    };
    let functions = functions(app);
    let mut program = Program::start(app, &given(app, &functions, site))?;
    let mut missing = Vec::new();
    let records = program.answer()?;
    for line in records.text.lines() {
        missing.push(match line.split_once('\t') {
            Some((field, "")) => format!("no record with a value in {field}"),
            Some((field, value)) => format!("no record with {field} {value}"),
            None => line.to_owned(),
        });
    }
    let written = program.answer()?;
    let mut starts: Vec<_> = site
        .pages
        .iter()
        .filter_map(crate::pages::Page::fixed)
        .collect();
    starts.extend(written.text.lines().map(str::to_owned));

    let service = app.web.is_some();
    let known: usize = records.address.parse().unwrap_or_default();
    let own = (1..known).map(|at| format!("r{at:03}"));
    let theirs = (known > 0).then(|| "theirs".to_owned());
    let plan = Plan {
        site,
        acts: app.acts.as_ref(),
        starts,
        keys: own.chain(theirs).collect(),
        limit: args.limit,
    };
    let people = match (&app.web, &app.gate) {
        // Nobody can share a record there, so only its owner has a role.
        (Some(web), Some(gate))
            if !web.report["owned"].is_null() && gate.policy.share.is_none() =>
        {
            vec!["nobody", "owner"]
        }
        (Some(_), _) => vec!["nobody", "member", "editor", "owner"],
        _ => vec!["nobody"],
    };
    let worlds: &[&str] = if service {
        &["empty", "full"]
    } else {
        &["full"]
    };
    let mut walk = Walk::default();
    let mut counts = Vec::new();
    // What the service would do for somebody whom no page offers it.
    let mut open = Vec::<(&str, String)>::new();
    let mut unmet = Vec::<(&str, &str)>::new();
    let acting = |page: &&crate::pages::Page| !page.asks.is_empty();
    for who in &people {
        let mut count = 0;
        let left: usize = walk.left.values().sum();
        let mut met = BTreeSet::new();
        for world in worlds {
            // Nobody finds these by a link.
            for own in ALONE {
                let answer = program.page(world, who, own)?;
                if answer.what == "page" {
                    count += 1;
                    walk.kinds.insert(answer.kind.clone());
                    let page = read(&mut walk, &answer)?;
                    if site.pages.len() > 1 {
                        walk.dead_end(&page, &answer, who);
                    }
                }
            }
            met.extend(person(
                &mut program,
                &mut walk,
                &plan,
                (world, who),
                &mut count,
            )?);
        }
        // A page that this person does not come to could offer an act too.
        let whole = left == walk.left.values().sum::<usize>();
        if whole && *who != "nobody" {
            let other = site.pages.iter().filter(acting);
            let other: Vec<_> = other.filter(|page| !met.contains(&page.name)).collect();
            if other.is_empty() {
                let told = program.page("full", who, "!acts")?;
                open.extend(told.text.lines().map(|line| (*who, line.to_owned())));
            }
            unmet.extend(other.iter().map(|page| (&*page.name, *who)));
        }
        counts.push((*who, count));
    }
    if service && known == 0 {
        missing.push("no record at all, because the rule of the service accepted none".into());
    }

    let mut out: Vec<Shown> = Vec::new();
    for (kind, known) in walk.left.iter().filter(|(_, known)| **known > 0) {
        let more = if *known == 1 { "address" } else { "addresses" };
        out.push(shown![
            *known,
            " more ",
            more,
            " of ",
            Name(kind),
            " past the limit of ",
            args.limit
        ]);
    }
    for page in site
        .pages
        .iter()
        .filter(|page| !walk.kinds.contains(&page.name))
    {
        let why = match walk.left.is_empty() {
            true => ", to which no page leads",
            false => ", which the limit left out",
        };
        out.push(shown![Name(&page.name), why]);
    }
    out.extend(missing.iter().map(|text| Name(text).into()));
    let doing: Vec<_> = app.acts.iter().flat_map(|acts| acts.doing()).collect();
    let offered = std::mem::take(&mut walk.offered);
    for act in doing.iter().filter(|act| !offered.contains(&word(act))) {
        match out.is_empty() {
            true => walk.say("Y016", "unoffered-act", (*act).to_owned(), None, "", format!("No page offers {act} to anybody, so nobody can ask for it. Put it in a form or a button of a page, or take it out of the type Act.")),
            false => out.push(shown![Name(act), ", which no page offered"]),
        }
    }
    for (page, person) in unmet {
        // If nobody comes to this page, it stands in the list already.
        if walk.kinds.contains(page) {
            let own = format!("{page} for {}, to which no page leads", who(person));
            walk.unasked.insert(own);
        }
    }
    for (person, line) in &open {
        let [act, count, page, state, change] = line.split('\t').collect::<Vec<_>>()[..] else {
            continue;
        };
        // If nobody is offered it, that is one thing to say and not two.
        let name = app.acts.as_ref().and_then(|acts| acts.spelled(act));
        let Some(name) = name.filter(|_| offered.contains(act)) else {
            continue;
        };
        if count == "-" {
            let own = format!("what the service says to {name} where no page offers it");
            walk.unasked.insert(own);
            continue;
        }
        let who = who(person);
        let state = match state.rsplit_once(", ") {
            Some((all, last)) => format!("{all} and {last}"),
            None => state.to_owned(),
        };
        let about = match (page, &*state) {
            ("", _) => String::new(),
            (page, "") => format!(" for a record that {page} shows"),
            (page, state) => format!(" for a record that {page} shows, with {state}"),
        };
        let change = if change.is_empty() {
            String::new()
        } else {
            format!(" and stores {change}")
        };
        let more = match count.parse().unwrap_or(0) {
            0 | 1 => String::new(),
            n => format!(" The same holds for {} more.", n - 1),
        };
        let message = format!(
            "No page offers {who} {name}{about}. The service does it for {who} who asks{change}.{more} The condition stands only in the view. Put it in the rule or the rights."
        );
        walk.say(
            "Y018",
            "unoffered-act-done",
            name.to_owned(),
            None,
            page,
            message,
        );
    }
    let unasked = std::mem::take(&mut walk.unasked);
    out.extend(unasked.iter().map(|text| Name(text).into()));
    let complete = out.is_empty();

    walk.found.sort_by(|a, b| a.place.cmp(&b.place));
    let findings = tell(root, app, &functions, &walk.found, args.json)?;
    let good = findings.is_empty();
    let pages: usize = counts.iter().map(|(_, count)| count).sum();
    let kinds = walk.kinds.len();
    if args.json {
        let people: BTreeMap<_, _> = counts.iter().copied().collect();
        let left: Vec<_> = out.iter().map(|text| Message::from(text.clone())).collect();
        show::json(&json!({
            "ok":good, "complete":complete, "pages":pages, "kinds":kinds, "people":people,
            "records":known,
            "findings":findings, "not_shown":left,
        }));
        return Ok(good);
    }
    let many = |n: usize, one: &'static str| shown![n, " ", one, if n == 1 { "" } else { "s" }];
    let start = match (findings.len(), complete) {
        (0, true) => "OK · ".into(),
        (0, false) => "No finding in ".into(),
        (n, _) => shown![many(n, "finding"), " in "],
    };
    let mut line = vec![shown![
        start,
        many(pages, "page"),
        " of ",
        many(kinds, "kind")
    ]];
    if service {
        line.extend(counts.iter().map(|(who, count)| shown![*who, " ", *count]));
        line.push(many(known, "record"));
    }
    let say = if good { show::say } else { show::warn };
    say(Shown::list(line.into_iter(), " · "));
    if !complete {
        say(shown!["Not shown · ", Shown::list(out.into_iter(), " · ")]);
    }
    if app
        .web
        .as_ref()
        .is_some_and(|web| !web.report["collection"].is_null())
    {
        say("The walk divides a list into pages itself. Which record and which field a person gets comes from the service.".into());
    }
    Ok(good)
}
