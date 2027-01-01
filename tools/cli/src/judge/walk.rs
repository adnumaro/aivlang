//! `aivk walk` goes from page to page as a person does, and judges each one. A program beside
//! the host of the pages gives them (`runtime/beam/walk.hrl`), so nothing is served and no
//! database runs. Its records come from the type and the rule of the service.
use super::{
    Defect, Functions, functions, rules, tell,
    tree::{self, Page, quoted},
    twice,
};
use crate::{
    Diagnostic,
    acts::Acts,
    backend,
    contract::{learns, unseen},
    pages::{Site, binary, word},
    project::{self, Checked},
    record::{self, Record},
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
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Stdio},
};

/// The pages of one kind that each person gets at most, unless `--limit` says another number. With
/// one number for all of them a page would hide another one as soon as a program has many kinds.
const LIMIT: usize = 1000;
/// The same for a check, which an author runs after each change.
const CHECKED: usize = 60;
/// The pages without an address of their own, as the program knows them.
const ALONE: [&str; 2] = ["404.html", "failed"];

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(default_value = ".")]
    pub path: PathBuf,
    /// The pages of one kind that each person gets at most.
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
    /// Whether this is a view. A number that aiv/html gets, as for the size of an image, is no
    /// condition.
    view: bool,
}

impl Literals {
    fn number(&mut self, text: &str) {
        self.numbers.extend(text.replace('_', "").parse::<i64>());
    }
}

fn is_reject(fun: &TypedExpr) -> bool {
    match fun {
        TypedExpr::Var { name, .. } => name == "Reject",
        TypedExpr::ModuleSelect { label, .. } => label == "Reject",
        _ => false,
    }
}

impl<'ast> Visit<'ast> for Literals {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        match expr {
            TypedExpr::String { value, .. } => drop(self.texts.insert(value.to_string())),
            TypedExpr::Int { value, .. } => self.number(value),
            // What a rule says when it refuses something is no condition either.
            TypedExpr::Call { fun, .. } if is_reject(fun) => {}
            TypedExpr::Call { fun, arguments, .. }
                if self.view
                    && crate::effects::function_name(fun)
                        .is_some_and(|name| name.starts_with("aiv/html.") || name.starts_with("aiv/ui.")) =>
            {
                let written = |arg: &&_| !matches!(arg, TypedExpr::Int { .. });
                for value in arguments.iter().map(|arg| &arg.value).filter(written) {
                    self.visit_typed_expr(value);
                }
            }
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

/// The time at which the clock of a walk stands still (`runtime::assemble`).
const NOW: i64 = 1_767_225_600;

/// What the rules, the operations and the view of the service compare, and the pages that the
/// contract names in `write`.
fn given(app: &Checked, functions: &Functions, site: &Site) -> String {
    let rules = app.kinds.iter().map(|kind| kind.main());
    let operations = app.kinds.iter().flat_map(|kind| kind.operations.values());
    let deciding: Vec<_> = rules.chain(operations.map(|own| own.function.clone())).collect();
    let mut found = Literals::default();
    let rule = super::reached(functions, deciding.clone());
    let own = [
        Some(&site.view),
        site.missing.as_ref(),
        site.sign_in.as_ref(),
    ];
    let view = super::reached(functions, own.into_iter().flatten().cloned().collect());
    if app.service() {
        for (own, is_view) in [(&rule, false), (&view, true)] {
            let texts = found.texts.clone();
            found.view = is_view;
            for (module, name, fun) in functions {
                if own.contains(&format!("{module}.{name}")) {
                    found.visit_typed_function(fun);
                }
            }
            // The texts of a view are for a person, and no condition.
            if is_view {
                found.texts = texts;
            }
        }
        let clock = |name: &String| {
            app.effects
                .get(name)
                .is_some_and(|all| all.contains("Clock"))
        };
        if deciding.iter().any(clock) || clock(&site.view) {
            found.numbers.insert(NOW);
        }
    }
    let texts = found.texts.iter().filter(|text| !text.is_empty());
    let texts: Vec<_> = texts.map(|text| binary(text)).collect();
    let numbers: Vec<_> = found.numbers.iter().map(i64::to_string).collect();
    let written = match &site.write {
        None => "[]".to_owned(),
        Some(name) => {
            let (module, name) = name.split_once('.').expect("a judged name");
            format!("'{}':'{name}'()", backend::beam_name(module))
        }
    };
    // A service whose people stand in a file has no list of its kinds.
    let only = match (&app.rows, &app.kinds[..]) {
        (None, [kind]) => format!("walk_only() -> {}.\n", binary(&kind.name)),
        (Some(_), _) => format!("walk_loads() -> [{}].\n", loads(app)),
        _ => String::new(),
    };
    let twice = match app.service() {
        true => format!("walk_people() -> [{}].\n{}", people(app).join(","), twice::given(app, functions, site, NOW)),
        false => String::new(),
    };
    format!(
        "{only}{twice}walk_words() -> [{}].\nwalk_numbers() -> [{}].\nwalk_written() -> {written}.\nwalk_tags() -> [{}].\n",
        texts.join(","),
        numbers.join(","),
        app.acts.as_ref().map_or_else(String::new, Acts::tags)
    )
}

fn loads(app: &Checked) -> String {
    let each = app.kinds.iter().flat_map(|kind| kind.loads().into_iter().map(move |load| (kind, load)));
    let each = each.map(|(kind, (name, before, wanted, single))| {
        let before: Vec<_> = before.into_iter().map(binary).collect();
        format!("{{{},{},[{}],{},{single}}}", binary(&kind.name), binary(name), before.join(","), binary(wanted))
    });
    each.collect::<Vec<_>>().join(",")
}

/// The program that gives the pages.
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
    /// `most` ends it after so many seconds.
    /// `stuck` asks for the records that nobody can change after an erasure.
    fn start(app: &Checked, own: &str, most: Option<u64>, stuck: bool) -> Result<Program, Diagnostic> {
        let (dir, mut command) = runtime::walked(app, own)?;
        let said = fs::File::create(dir.path().join("said"))?;
        command
            .args(most.map(|most| most.to_string()))
            .args(stuck.then_some("stuck"))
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

    /// Ask for these pages at once. The program makes them side by side and answers in this order.
    fn pages<T: AsRef<str>>(
        &mut self,
        world: &str,
        person: &str,
        addresses: &[T],
    ) -> Result<Vec<Answer>, Diagnostic> {
        if addresses.is_empty() {
            return Ok(Vec::new());
        }
        let all: Vec<_> = addresses.iter().map(AsRef::as_ref).collect();
        let line = format!("{world}\t{person}\t{}\n", all.join("\t"));
        self.ask.write_all(line.as_bytes())?;
        all.iter().map(|_| self.answer()).collect()
    }

    fn page(&mut self, world: &str, person: &str, address: &str) -> Result<Answer, Diagnostic> {
        Ok(self.pages(world, person, &[address])?.remove(0))
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A place in the source, as a finding has it.
pub(super) type Place = Option<(String, u32)>;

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
fn ways(page: &Page, from: &str, word: &str) -> Vec<Way> {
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
            let own = word_of(page);
            let word = if word.is_empty() {
                own.as_deref().unwrap_or("the")
            } else {
                word
            };
            let sent = searches(page, at, word);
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
            ("textarea", _) => {
                let text = page.children(at).map(|at| page.nodes[at].text);
                own.push((name, text.collect()));
            }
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

/// The names of the controls in which a person types a text.
fn typed<'a>(page: &'a Page<'a>, form: usize) -> BTreeSet<&'a str> {
    let nodes = page.inside(form).map(|at| &page.nodes[at]);
    let text = |node: &&tree::Node| match node.tag {
        "input" => matches!(node.get("type"), None | Some("text" | "search")),
        tag => tag == "textarea",
    };
    nodes
        .filter(text)
        .filter_map(|node| node.get("name"))
        .collect()
}

/// A word that no page has.
const NOWHERE: &str = "qxzzyv";

/// What a browser sends from this search as it stands, once for each other choice in it, and
/// with two words in place of the text: one that something has and one that nothing has.
fn searches(page: &Page, form: usize, word: &str) -> Vec<String> {
    let (own, other) = sent(page, form);
    let changed = other
        .iter()
        .map(|(name, value)| query(&own, Some((name, value.as_deref()))));
    let mut all: Vec<_> = std::iter::once(query(&own, None)).chain(changed).collect();
    let typed = typed(page, form);
    // On the page of a word the results say nothing new about others.
    let empty = |(name, value): &&(String, String)| typed.contains(&**name) && value.is_empty();
    if !typed.is_empty() && own.iter().filter(empty).count() == typed.len() {
        for word in [word, NOWHERE] {
            let with = |(name, value): &(String, String)| {
                let value = if typed.contains(&**name) { word } else { value };
                (name.clone(), value.to_owned())
            };
            all.push(query(&own.iter().map(with).collect::<Vec<_>>(), None));
        }
    }
    all.iter().map(|query| format!("?{query}")).collect()
}

/// A word that stands in what a page shows, for the search of a site without records: the last
/// long one outside its forms.
fn word_of(page: &Page) -> Option<String> {
    let main = page.find("main")?;
    let forms = page.inside(main).filter(|at| page.nodes[*at].tag == "form");
    let forms: HashSet<_> = forms.flat_map(|at| page.inside(at)).collect();
    let items = page.inside(main).filter(|at| {
        !forms.contains(at) && matches!(page.nodes[*at].tag, "a" | "li" | "td" | "h2")
    });
    let texts: Vec<_> = items.map(|at| page.words(at)).collect();
    let words = texts
        .iter()
        .flat_map(|text| text.split(|c: char| !c.is_alphanumeric()));
    words
        .filter(|word| word.chars().count() > 3)
        .last()
        .map(str::to_owned)
}

/// A form with a value that its control does not show: the act, the field, the value and the
/// question for the program, with what somebody could send.
struct Unshown {
    act: String,
    field: String,
    value: String,
    ask: String,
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
        let nodes = || page.inside(form).map(|at| &page.nodes[at]);
        let fields: BTreeSet<_> = nodes()
            .filter(chooses)
            .filter_map(|node| node.get("name"))
            .collect();
        let open: BTreeSet<_> = nodes()
            .filter(|node| node.get("type") != Some("hidden"))
            .filter_map(|node| node.get("name"))
            .collect();
        let open = open.into_iter().collect::<Vec<_>>().join(",");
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
            // A choice that the control has says whether the service takes this form at all.
            let known = values.iter().find(|(value, _)| shown(value));
            let known = known.map(|(value, _)| query(&rest, Some((field, Some(value)))));
            let known = known.unwrap_or_else(|| "-".into());
            for (value, name) in values.iter().filter(|(value, _)| !shown(value)) {
                let hidden = query(&rest, Some((field, Some(value))));
                all.push(Unshown {
                    act: act.clone(),
                    field: field.to_owned(),
                    ask: format!("!{open} {field} {hidden} {known}"),
                    value: name.clone(),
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
    sheets: super::LocalStyles,
    /// What the stylesheets of the project have a rule for.
    looks: Option<crate::pages::Looks>,
    /// The acts that some page offers, as the hidden value of a form names them.
    offered: BTreeSet<String>,
    /// Kinds of pages that somebody got, and those whose view failed.
    kinds: BTreeSet<String>,
    failed: BTreeSet<String>,
    /// The known addresses of each kind that somebody did not get because of the limit.
    left: BTreeMap<String, BTreeSet<String>>,
    /// The address and the kind of the page behind each address that a page writes, and nothing
    /// for a file.
    read: HashMap<String, Option<(String, String)>>,
    /// What the walk could not ask the service.
    unasked: BTreeSet<String>,
}

impl Walk {
    /// Nothing found yet. The judge asks what the stylesheets of the program say.
    fn of(app: &Checked) -> Self {
        Self { looks: app.statics.as_ref().map(crate::pages::Files::looks), ..Self::default() }
    }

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
                message: message.into(),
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
        "newcomer" => "somebody who has just signed in and has nothing yet".into(),
        "person" => "somebody who has only records of their own".into(),
        "editor" => "an editor".into(),
        "owner" => "the owner".into(),
        other => format!("a {other}"),
    }
}

/// Where every walk of a program starts.
struct Plan<'a> {
    site: &'a Site,
    acts: Option<&'a Acts>,
    /// The pages without a field, and those in `write`.
    starts: Vec<String>,
    /// The page of each record. Somebody gets its address in a message, also if no page leads
    /// there.
    keyed: Vec<String>,
    /// A word that some record has, if there is one.
    word: String,
    /// Where each function begins, by its name.
    places: BTreeMap<String, (String, u32)>,
    limit: usize,
}

impl Walk {
    /// A page that leads nowhere else, for this person. A link to itself is no way out, one to
    /// another website is none back into this one, and the button to sign out is none either.
    fn dead_end(&mut self, plan: &Plan, page: &Page, answer: &Answer, person: &str) {
        let own = |to: &str| to.split('#').next() == Some(&*answer.address);
        // The form of a button that nobody can press now asks nothing.
        let asks = |at: usize| {
            let named = |at: usize| page.nodes[at].get("name").is_some();
            page.nodes[at].get("action").is_some() || page.inside(at).any(named)
        };
        let leads = |(at, node): (usize, &tree::Node)| match node.tag {
            "form" => node.get("action") != Some("/aiv/session/end") && asks(at),
            "a" => node
                .get("href")
                .is_some_and(|to| to.starts_with('/') && !own(to)),
            _ => false,
        };
        if plan.site.pages.len() < 2 || page.nodes.iter().enumerate().any(leads) {
            return;
        }
        let mut others = plan.site.pages.iter().filter(|page| page.plain());
        let other = others.find(|page| page.fixed().as_deref() != Some(&*answer.address));
        let other = other.map(|page| format!(", as html.a({}, \"...\")", page.name));
        let place = placed(page, page.find("main").unwrap_or_default());
        let message = format!(
            "{} has no link to another page, no form and no button for {}, who can only go back. Put a link into it{}.",
            answer.address,
            who(person),
            other.unwrap_or_default()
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

/// What helps if a view gives no page for this reason.
fn repair(why: &str) -> &'static str {
    match why {
        "time" | "memory" => {
            "A served page has a second and 32 MB for every value, so show fewer things on one page or compute less for each."
        }
        "asks" => {
            "A page may ask 32 times. A list asks once, however many records it has."
        }
        _ => {
            "The service accepts the records that this page shows, so the view needs a row for each of them."
        }
    }
}

/// The way of one person through one world.
struct Tour<'a> {
    world: &'a str,
    person: &'a str,
    /// The addresses that are known, as their pages write them.
    known: HashSet<String>,
    queues: BTreeMap<String, VecDeque<String>>,
    /// Every link that this person has seen to a page, once for each place in the source.
    links: BTreeMap<(Place, String), Way>,
    anchors: Vec<(String, String, Way)>,
    seen: Vec<Seen>,
    /// The addresses at which the view gives this person an Error.
    lost: BTreeSet<String>,
    count: usize,
    /// The same for each kind of page.
    kinds: BTreeMap<String, usize>,
    /// Whether the limit left something out.
    cut: bool,
}

impl<'a> Tour<'a> {
    fn new(person: &'a str, world: &'a str) -> Self {
        Tour {
            world,
            person,
            known: HashSet::new(),
            queues: BTreeMap::new(),
            links: BTreeMap::new(),
            anchors: Vec::new(),
            seen: Vec::new(),
            lost: BTreeSet::new(),
            count: 0,
            kinds: BTreeMap::new(),
            cut: false,
        }
    }

    /// Take these addresses for later, and give for each the one that its page writes. Anything
    /// else on the site is a file, which `aivk check` has looked for.
    fn open<T: AsRef<str>>(
        &mut self,
        program: &mut Program,
        walk: &mut Walk,
        all: &[T],
    ) -> Result<Vec<Option<String>>, Diagnostic> {
        let new = all.iter().map(AsRef::as_ref);
        let new: BTreeSet<_> = new.filter(|to| !walk.read.contains_key(*to)).collect();
        let new: Vec<_> = new.into_iter().collect();
        for (to, own) in new.iter().zip(program.pages("full", "-", &new)?) {
            let own = (own.what == "page").then_some((own.address, own.kind));
            walk.read.insert((*to).to_owned(), own);
        }
        let mut own = |to: &T| {
            let (address, kind) = walk.read[to.as_ref()].as_ref()?;
            if self.known.insert(address.clone()) {
                let queue = self.queues.entry(kind.clone()).or_default();
                queue.push_back(address.clone());
            }
            Some(address.clone())
        };
        Ok(all.iter().map(&mut own).collect())
    }

    /// Get every page that is open, and those to which it leads.
    fn go(
        &mut self,
        program: &mut Program,
        walk: &mut Walk,
        plan: &Plan,
    ) -> Result<(), Diagnostic> {
        loop {
            let turn: Vec<_> = self
                .queues
                .iter_mut()
                .filter_map(|(kind, queue)| Some((kind.clone(), queue.pop_front()?)))
                .collect();
            if turn.is_empty() {
                return Ok(());
            }
            // A turn has one page of each kind, so none of them counts for the limit of another.
            let (over, turn): (Vec<_>, Vec<_>) = turn.into_iter().partition(|(kind, _)| {
                let got = self.kinds.get(kind);
                got.is_some_and(|got| *got >= plan.limit)
            });
            self.cut |= !over.is_empty();
            for (kind, address) in over {
                walk.left.entry(kind).or_default().insert(address);
            }
            let (kinds, turn): (Vec<_>, Vec<_>) = turn.into_iter().unzip();
            let answers = program.pages(self.world, self.person, &turn)?;
            for ((kind, address), answer) in kinds.into_iter().zip(&turn).zip(answers) {
                let before = self.count;
                self.page(program, walk, plan, address, answer)?;
                *self.kinds.entry(kind).or_default() += self.count - before;
            }
        }
    }

    fn page(
        &mut self,
        program: &mut Program,
        walk: &mut Walk,
        plan: &Plan,
        address: &str,
        answer: Answer,
    ) -> Result<(), Diagnostic> {
        match &*answer.what {
            "page" => {
                self.count += 1;
                walk.kinds.insert(answer.kind.clone());
                self.shown(program, walk, plan, &answer)?;
            }
            "lost" => drop(self.lost.insert(answer.address)),
            "failed" => {
                self.count += 1;
                walk.failed.insert(answer.kind.clone());
                let (why, place) = answer.text.split_once('\t').unwrap_or_default();
                let once = format!("{}{why}{place}", answer.kind);
                let own = plan.places.get(place).or(plan.places.get(&plan.site.view));
                let message = format!(
                    "The view {} for {address}, so {} gets the page for a failure. {}",
                    super::stopped(why, place),
                    who(self.person),
                    repair(why)
                );
                walk.say("Y015", "failed-page", once, own.cloned(), address, message);
            }
            // The page for signing in stands there, which the contract names.
            "closed" if !answer.text.is_empty() => {
                self.count += usize::from(!walk.judged.contains(&answer.text));
                walk.kinds.insert(answer.kind.clone());
                let page = read(walk, plan.site, &answer)?;
                walk.dead_end(plan, &page, &answer, self.person);
            }
            _ => {}
        }
        Ok(())
    }

    fn shown(
        &mut self,
        program: &mut Program,
        walk: &mut Walk,
        plan: &Plan,
        answer: &Answer,
    ) -> Result<(), Diagnostic> {
        let page = read(walk, plan.site, answer)?;
        walk.dead_end(plan, &page, answer, self.person);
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
                && let Some((to, id)) = node.get("href").and_then(|to| to.split_once('#'))
                && to.starts_with('/')
                && !id.is_empty()
            {
                let way = Way {
                    to: to.to_owned(),
                    from: answer.address.clone(),
                    place: placed(&page, at),
                };
                self.anchors
                    .push((answer.address.clone(), rules::decoded(id), way));
            }
        }
        if let Some(acts) = plan.acts.filter(|_| self.person != "nobody") {
            for one in unshown(&page, acts) {
                self.choice(program, walk, acts, answer, one)?;
            }
        }
        let ways = ways(&page, &answer.address, &plan.word);
        let all: Vec<_> = ways.iter().map(|way| &way.to).collect();
        for (to, way) in self.open(program, walk, &all)?.into_iter().zip(ways) {
            if let Some(to) = to {
                self.links.entry((way.place.clone(), to)).or_insert(way);
            }
        }
        self.seen.push(Seen {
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
        Ok(())
    }

    /// Whether the service takes a choice that the control does not show.
    fn choice(
        &self,
        program: &mut Program,
        walk: &mut Walk,
        acts: &Acts,
        answer: &Answer,
        one: Unshown,
    ) -> Result<(), Diagnostic> {
        let once = format!("{} {} {}", one.act, one.field, one.value);
        if walk.known.contains_key(&("hidden-choice", once.clone())) {
            return Ok(());
        }
        let name = acts.spelled(&one.act).unwrap_or(&one.act);
        match &*program.page(self.world, self.person, &one.ask)?.what {
            "page" => {
                let message = format!(
                    "The control of {} in the form for {name} on {} does not show {}, and the service takes it from {}. What a control shows is no limit for what somebody sends. Put the condition in the rule or the rights, or show the choice.",
                    one.field,
                    answer.address,
                    one.value,
                    who(self.person)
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
            "unasked" => {
                walk.unasked.insert(format!(
                    "whether the service takes {} for {} of {name}, which no control shows",
                    one.value, one.field
                ));
            }
            _ => {}
        }
        Ok(())
    }

    /// What only the whole way shows.
    fn end(&self, walk: &mut Walk) {
        for ((place, to), way) in &self.links {
            if self.lost.contains(to) {
                let kind = &walk.read[&way.to].as_ref().expect("a page").1;
                let once = format!("{place:?}{kind}");
                let empty = match self.world {
                    "empty" => ", as long as nobody has added a record",
                    _ => "",
                };
                walk.say("Y014", "lost-page", once, place.clone(), &way.from, format!("{} leads to {to}, and {} gets no page there{empty}, because the view gives an Error. Leave the link out where there is nothing to show, or give the page a text for this case.", way.from, who(self.person)));
            }
        }
        let pages: BTreeMap<&str, &Seen> = self
            .seen
            .iter()
            .map(|page| (&*page.address, page))
            .collect();
        for (from, id, way) in &self.anchors {
            // Whether the part is there shows only on a page that this person got.
            let to = walk.read.get(&way.to).and_then(Option::as_ref);
            let Some(own) = to.and_then(|(to, _)| pages.get(&**to)) else {
                continue;
            };
            if !own.ids.contains(id) && !id.eq_ignore_ascii_case("top") {
                let once = format!("{:?}{id}", way.place);
                let message = format!(
                    "The link leads to the part {} of {}, and that page has no part with this id. Put html.id({}) in the list of the part that it means.",
                    quoted(id),
                    own.address,
                    quoted(id)
                );
                walk.say(
                    "Y003",
                    "far-fragment",
                    once,
                    way.place.clone(),
                    from,
                    message,
                );
            }
        }
        titles(walk, &self.seen);
    }
}

/// The page in the text of an answer, with what is wrong in it.
fn read<'a>(walk: &mut Walk, site: &Site, answer: &'a Answer) -> Result<Page<'a>, Diagnostic> {
    let page = tree::read(&answer.text).ok_or_else(|| super::unread(&answer.address))?;
    if walk.judged.insert(answer.text.clone()) {
        if page.nodes.iter().any(tree::Node::local) {
            walk.sheets.insert((answer.kind.clone(), super::local_styles(&page, walk.looks.as_ref())));
        }
        for finding in rules::judge(&page, Some(site), walk.looks.as_ref()) {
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

/// Every address of a page with the key of a record in its path, once for each record.
fn keyed(page: &crate::pages::Page, known: &BTreeMap<&str, Vec<&str>>) -> Vec<String> {
    let first = |kind: &str| known.get(kind).and_then(|keys| keys.first()).copied();
    let kinds = page.records().into_iter();
    let each = kinds.flat_map(|own| {
        let keys = known.get(own).into_iter().flatten().copied();
        keys.filter_map(move |key| {
            page.filled(&|kind| match kind == own {
                true => Some(key.to_owned()),
                false => first(kind).map(str::to_owned),
            })
        })
    });
    let mut once = HashSet::new();
    each.filter(|address| once.insert(address.clone())).collect()
}

/// Everybody who has other rights than the one before.
fn people(app: &Checked) -> Vec<&'static str> {
    let shared = match &app.gate {
        Some(gate) => {
            let owned = app.web.as_ref().is_some_and(|web| !web.report["owned"].is_null());
            !owned || gate.policy.share.is_some()
        }
        None => app.kinds.iter().any(|kind| kind.share().is_some()),
    };
    let owned = app.kinds.iter().any(|kind| kind.owned().is_some());
    // An operator starts some records, and then most people have no role on them.
    let started = app.rows.is_some()
        && app.kinds.iter().any(|kind| kind.within.is_none() && kind.owned().is_none());
    let mut all = vec!["nobody"];
    if app.service() {
        all.extend((app.rows.is_some() && app.kinds.len() > 1).then_some("newcomer"));
        all.extend((started && owned).then_some("person"));
        all.extend(shared.then_some(["member", "editor"]).into_iter().flatten());
        all.push("owner");
    }
    all
}

/// A service without pages answers in JSON, and there somebody learns things too.
pub(crate) fn sited(app: Checked) -> Checked {
    match app.pages.is_none() && app.service() && app.shards().is_empty() {
        true => Checked {
            pages: Some(Site::none()),
            ..app
        },
        false => app,
    }
}

/// The program with its records, what it says about them, and where every walk of it starts.
/// `check` says that the pages are for `aivk check`.
fn started<'a>(app: &'a Checked, functions: &Functions, limit: usize, most: Option<u64>, check: bool) -> Result<(Program, [Answer; 3], Plan<'a>), Diagnostic> {
    let Some(site) = &app.pages else {
        return Err(Diagnostic::project(
            "Y010",
            "This project has no site, so there is no page to walk to. aivk judge judges the equations that give an Html. A site has a form in contracts/pages/.",
        ));
    };
    // A program that goes out has a limit of time, and nobody reads the answer there or in a check.
    let stuck = !check && most.is_none();
    let mut program = Program::start(app, &given(app, functions, site), most, stuck)?;
    let records = program.answer()?;
    let keys = program.answer()?;
    let mut known_keys = BTreeMap::<&str, Vec<&str>>::new();
    let mut later = Vec::new();
    let mut states = HashSet::new();
    for line in keys.text.lines() {
        let [kind, key, state] = line.split('\t').collect::<Vec<_>>()[..] else { continue };
        // A check gets only the first ones, so one record of each state comes before the others.
        let new = state.split(',').filter(|own| states.insert((kind, *own))).count() > 0;
        match new || !check {
            true => known_keys.entry(kind).or_default().push(key),
            false => later.push((kind, key)),
        }
    }
    for (kind, key) in later {
        known_keys.entry(kind).or_default().push(key);
    }
    let written = program.answer()?;
    let many = program.answer()?;
    let stuck = program.answer()?;
    let mut starts: Vec<_> = site
        .pages
        .iter()
        .filter_map(crate::pages::Page::fixed)
        .collect();
    starts.extend(written.text.lines().map(str::to_owned));
    let plan = Plan {
        site,
        acts: app.acts.as_ref(),
        starts,
        keyed: site.pages.iter().flat_map(|page| keyed(page, &known_keys)).collect(),
        word: written.address,
        places: functions
            .iter()
            .map(|(module, name, fun)| {
                let begin = (module.to_string(), fun.location.start);
                (format!("{module}.{name}"), begin)
            })
            .collect(),
        limit,
    };
    Ok((program, [records, many, stuck], plan))
}

/// Go through these worlds as each of these people, until nobody finds another page.
fn gone<'a>(
    program: &mut Program,
    walk: &mut Walk,
    plan: &Plan,
    people: &[&'a str],
    worlds: &[&'a str],
) -> Result<Vec<Tour<'a>>, Diagnostic> {
    let mut tours: Vec<_> = people
        .iter()
        .flat_map(|who| worlds.iter().map(|world| Tour::new(who, world)))
        .collect();
    for tour in &mut tours {
        // Nobody finds these by a link.
        for own in ALONE {
            let answer = program.page(tour.world, tour.person, own)?;
            if answer.what == "page" {
                tour.count += 1;
                walk.kinds.insert(answer.kind.clone());
                let page = read(walk, plan.site, &answer)?;
                walk.dead_end(plan, &page, &answer, tour.person);
            }
        }
        tour.open(program, walk, &plan.starts)?;
        if tour.world == "full" {
            tour.open(program, walk, &plan.keyed)?;
        }
        tour.go(program, walk, plan)?;
    }
    // One person can send another the address of any page.
    loop {
        let got: Vec<_> = tours
            .iter()
            .map(|tour| {
                let got = tour.seen.iter().map(|page| page.address.clone());
                (tour.world, got.collect::<Vec<_>>())
            })
            .collect();
        let known = |tours: &[Tour]| tours.iter().map(|tour| tour.known.len()).sum::<usize>();
        let before = known(&tours);
        for tour in &mut tours {
            let world = tour.world;
            for (_, all) in got.iter().filter(|(own, _)| *own == world) {
                tour.open(program, walk, all)?;
            }
            tour.go(program, walk, plan)?;
        }
        if before == known(&tours) {
            break;
        }
    }
    Ok(tours)
}

/// The pages of a service that a check has judged as each person gets them.
pub(super) struct Judged {
    pub sheets: super::LocalStyles,
    pub pages: usize,
    pub found: Vec<Defect>,
    /// The kinds of pages of which nobody got one.
    pub left: Vec<String>,
    /// The others of which somebody did not get all, with how many pages were judged and how many
    /// the walk knows.
    pub partly: Vec<(String, usize, usize)>,
}

/// What a check leaves to `aivk walk`, because other records than those of the walk could show that
/// there is nothing wrong: the two about titles depend on the texts of the records.
const UNSURE: [&str; 2] = ["same-title", "one-title"];

/// Walk through a service and say what is wrong on its pages and between them. It gets fewer pages of
/// each kind than `aivk walk` and has no limit of time, so every check of a program sees the same
/// pages, and it writes nothing.
pub(super) fn judged(app: &Checked, functions: &Functions) -> Result<Judged, Diagnostic> {
    let (mut program, [_, many, _], plan) = started(app, functions, CHECKED, None, true)?;
    let mut walk = Walk::of(app);
    too_many(&mut walk, &plan, &many);
    let worlds = ["empty", "full"];
    let tours = gone(&mut program, &mut walk, &plan, &people(app), &worlds)?;
    ended(&tours, &mut walk, &worlds);
    endless(&mut program, &mut walk, &plan)?;
    walk.found.retain(|one| !UNSURE.contains(&one.rule));
    let got = |name: &String| walk.kinds.contains(name) || walk.failed.contains(name);
    let names = plan.site.pages.iter().map(|page| &page.name);
    let left = names.filter(|name| !got(name)).cloned().collect();
    let partly = walk.left.iter().map(|(kind, over)| {
        let seen = tours.iter().flat_map(|tour| &tour.seen).filter(|page| page.kind == *kind);
        let seen: BTreeSet<_> = seen.map(|page| &page.address).collect();
        (kind.clone(), seen.len(), seen.union(&over.iter().collect()).count())
    });
    // Whatever one person did not get, another one did.
    let partly = partly.filter(|(_, judged, known)| judged < known).collect();
    Ok(Judged { sheets: walk.sheets, pages: tours.iter().map(|tour| tour.count).sum(), found: walk.found, left, partly })
}

/// A record that names more records than the service gives one operation.
fn too_many(walk: &mut Walk, plan: &Plan, many: &Answer) {
    for line in many.text.lines() {
        let [kind, name, of, field, wanted, limit, most] = line.split('\t').collect::<Vec<_>>()[..] else { continue };
        let place = plan.places.get(&format!("{of}.main")).cloned();
        let message = format!(
            "{kind}.{name} gets each {wanted} that a {of} names, and the service gives one operation at most {limit} records in all. The rule accepts a {of} with {} in {field}, and the service refuses {kind}.{name} for it each time. Let the rule refuse it before, as list.length(next.{field}) <= {most}.",
            most.parse::<usize>().unwrap_or_default() + 1
        );
        walk.say("Y020", "too-many-records", line.to_owned(), place, "", message);
    }
}

/// The rules and the operations that did not come to their end. The walk has asked none of them
/// again, so it does not know what the service would do there.
fn endless(program: &mut Program, walk: &mut Walk, plan: &Plan) -> Result<(), Diagnostic> {
    let told = program.page("full", "-", "!endless")?;
    for (name, why) in told.text.lines().filter_map(|line| line.split_once('\t')) {
        let what = match why {
            "time" => "did not come to its end in a second, three times in a row",
            _ => "needs more memory than the service gives it",
        };
        let message = format!("{name} {what}. The service stops it then and refuses what somebody has asked for. Let each call of a function to itself come nearer to its last row.");
        walk.say("Y015", "endless-function", name.to_owned(), plan.places.get(name).cloned(), "", message);
    }
    Ok(())
}

/// What shows only after everybody has gone everywhere. A link that leads nowhere with records and
/// without any is one finding, and not one of the world without.
fn ended(tours: &[Tour], walk: &mut Walk, worlds: &[&str]) {
    for world in worlds.iter().rev() {
        for tour in tours.iter().filter(|tour| tour.world == *world) {
            tour.end(walk);
        }
    }
}

/// Who learns a field that they may not read, after a walk through the pages. The same service runs
/// in several stores, and says of which act none of them showed anything.
fn learned(program: &mut Program, plan: &Plan) -> Result<twice::Told, Diagnostic> {
    let told = program.page("full", "-", "!twice")?;
    // A part of a page says where it stands, and a rule or an operation has its name.
    let place = |own: &str| match own.rsplit_once(':') {
        Some((module, offset)) => Some((module.to_owned(), offset.parse().ok()?)),
        None => plan.places.get(own).or(plan.places.get(&plan.site.view)).cloned(),
    };
    Ok(twice::told(&told.text, place))
}

/// How many seconds whoever signs a program or sends it out waits for the comparison.
const MOST: u64 = 60;

/// Keep in the contracts who learns what in a program that goes out or that somebody signs. The
/// lines say what came or went there, or why nobody has looked at all of the program and the
/// contracts stay as they are. The findings are those of the pages that this walk has seen. None
/// of this stops the command.
pub(crate) fn kept(root: &Path, app: Checked) -> (Checked, Vec<String>, Findings) {
    let bare = app.pages.is_none();
    let app = sited(app);
    let began = std::time::Instant::now();
    let mut walk = Walk::of(&app);
    let mut looked = || {
        let functions = functions(&app);
        let (mut program, _, plan) = started(&app, &functions, LIMIT, Some(MOST), false)?;
        gone(&mut program, &mut walk, &plan, &people(&app), &["full"])?;
        endless(&mut program, &mut walk, &plan)?;
        let told = learned(&mut program, &plan)?;
        walk.found.extend(told.found.into_iter().filter(|one| twice::fails(one.code)));
        told.whole.then(|| learns(root, &told.learned)).transpose()
    };
    let lines = match looked() {
        Ok(Some(lines)) => lines,
        _ if began.elapsed().as_secs() >= MOST => vec![unseen("that takes more than a minute. aivk walk takes all the time that it needs")],
        Ok(None) => vec![unseen("something had no time left or was at fault. See aivk walk")],
        Err(why) => vec![unseen(&format!("it ended with {}. See aivk walk", why.code))],
    };
    walk.found.sort_by(|a, b| a.place.cmp(&b.place));
    (Checked { pages: app.pages.filter(|_| !bare), ..app }, lines, Findings(walk.found))
}

/// What is wrong on the pages of a program that goes out or that somebody signs.
pub(crate) struct Findings(Vec<Defect>);

impl Findings {
    /// One line with the codes and how often each one comes. Whoever signs reads nothing here that
    /// the source has written, because an author could write what looks like a line of the review.
    pub(crate) fn line(&self) -> Option<Shown> {
        let mut codes = BTreeMap::<&'static str, usize>::new();
        for one in &self.0 {
            *codes.entry(one.code).or_default() += 1;
        }
        let what = match self.0.len() {
            0 => return None,
            1 => " finding",
            _ => " findings",
        };
        let codes = codes.into_iter().map(|(code, count)| shown![code, " ", count]);
        Some(shown![self.0.len(), what, " on the pages of this program · ", Shown::list(codes, ", "), " · aivk walk shows all of them."])
    }

    /// Print the first one of each kind, and give all of them back for a program. Only a service
    /// that gives somebody a field of others does not go out.
    fn shown(mut self, root: &Path, app: &Checked) -> Result<serde_json::Value, Diagnostic> {
        let functions = functions(app);
        let all = tell(root, app, &functions, &self.0, true)?;
        let line = self.line();
        let fault = self.0.iter().find(|one| twice::fails(one.code)).map(|one| one.code);
        let mut kinds = HashSet::new();
        self.0.retain(|one| kinds.insert(one.rule));
        tell(root, app, &functions, &self.0, false)?;
        line.into_iter().for_each(show::warn);
        match fault {
            Some(code) => Err(Diagnostic::project(code, "The service itself gives somebody a field that the contracts keep from them, so nothing goes out. The finding above says which one.")),
            None => Ok(json!(all)),
        }
    }
}

/// The same for a program that goes out, which is another one if its contracts are others then.
pub(crate) fn out(root: &Path, app: Checked, sources: &mut BTreeMap<String, String>) -> Result<Checked, Diagnostic> {
    if !app.guarded() {
        return Ok(app);
    }
    let (app, lines, findings) = kept(root, app);
    let findings = Some(findings.shown(root, &app)?);
    lines.iter().for_each(|line| show::warn((&Message::from(line.clone())).into()));
    if lines.len() < 2 {
        return Ok(Checked { findings, ..app });
    }
    *sources = project::load(root)?;
    Ok(Checked { findings, ..project::check(root, sources)? })
}

/// Walk through the pages of a project. The answer says whether all of them are right.
pub(crate) fn run(root: &Path, app: &Checked, args: &Args) -> Result<bool, Diagnostic> {
    let functions = functions(app);
    let (mut program, [records, many, stuck], plan) = started(app, &functions, args.limit, None, false)?;
    // Nothing is wrong with a page here, and nobody would notice it before somebody is erased.
    let stuck: Vec<_> = stuck.text.lines().map(|line| {
        let [kind, fields, state] = line.split('\t').collect::<Vec<_>>()[..] else { return line.to_owned() };
        let with = if state.is_empty() { String::new() } else { format!(", as of one with {state}") };
        format!("The rule of {kind} refuses each change of a record whose {fields} went with somebody{with}. Let it accept Error(Nil) there.")
    }).collect();
    let site = plan.site;
    let mut missing: Vec<_> = records.text.lines().map(str::to_owned).collect();
    let service = app.service();
    let known: usize = records.address.parse().unwrap_or_default();
    let worlds: &[&str] = if service {
        &["empty", "full"]
    } else {
        &["full"]
    };
    let mut walk = Walk::of(app);
    too_many(&mut walk, &plan, &many);
    let tours = gone(&mut program, &mut walk, &plan, &people(app), worlds)?;
    // What the service would do for somebody whom no page offers it.
    let mut open = Vec::<(&str, String)>::new();
    let mut counts = Vec::<(&str, usize)>::new();
    ended(&tours, &mut walk, worlds);
    for tour in &tours {
        if tour.world == "full" && tour.person != "nobody" && !tour.cut {
            let told = program.page("full", tour.person, "!acts")?;
            open.extend(told.text.lines().map(|line| (tour.person, line.to_owned())));
        }
        match counts.last_mut().filter(|(who, _)| *who == tour.person) {
            Some((_, count)) => *count += tour.count,
            None => counts.push((tour.person, tour.count)),
        }
    }
    if service && known == 0 {
        missing.push("no record at all, because the rule of the service accepted none".into());
    }

    let mut out: Vec<Shown> = Vec::new();
    for (kind, known) in &walk.left {
        let more = if known.len() == 1 {
            "address"
        } else {
            "addresses"
        };
        out.push(shown![
            known.len(),
            " more ",
            more,
            " of ",
            Name(kind),
            " past the limit of ",
            args.limit
        ]);
    }
    // Every page that the view gives to nobody, and of a kind with a page of its own the address.
    let kind = |to: &String| walk.read.get(to).and_then(Option::as_ref).map(|own| &own.1);
    let got: HashSet<_> = tours
        .iter()
        .flat_map(|tour| tour.seen.iter().map(|page| &page.address))
        .collect();
    let lost: BTreeSet<_> = tours.iter().flat_map(|tour| &tour.lost).collect();
    for page in &site.pages {
        let shown = walk.kinds.contains(&page.name) || walk.failed.contains(&page.name);
        if shown || walk.left.contains_key(&page.name) {
            continue;
        }
        out.push(match lost.iter().any(|to| kind(to) == Some(&page.name)) {
            true => shown![
                Name(&page.name),
                ", for which the view gives everybody an Error"
            ],
            false => shown![Name(&page.name), ", to which no page leads"],
        });
    }
    let alone = lost
        .iter()
        .filter(|to| plan.starts.contains(to) && !got.contains(*to));
    for to in alone.filter(|to| kind(to).is_some_and(|kind| walk.kinds.contains(kind))) {
        out.push(shown![
            Name(to),
            ", for which the view gives everybody an Error"
        ]);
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
    for (person, line) in &open {
        let [act, count, page, state, change] = line.split('\t').collect::<Vec<_>>()[..] else {
            continue;
        };
        // If nobody is offered it, that is one thing to say and not two.
        let name = app.acts.as_ref().and_then(|acts| acts.spelled(act));
        let Some(name) = name.filter(|_| offered.contains(act)) else {
            continue;
        };
        if let "?" | "-" = count {
            walk.unasked.insert(match count {
                "?" => format!("a change by {name} that the service stores"),
                _ => format!("what the service says to {name} where no page offers it"),
            });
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
        let published = app.acts.as_ref().is_some_and(|acts| acts.publishes(name));
        let with = match published || change.is_empty() {
            true => String::new(),
            false => format!(" with {change}"),
        };
        let agreed = if published {
            ", as soon as enough people have agreed"
        } else {
            ""
        };
        let more = match count.parse().unwrap_or(0) {
            0 | 1 => String::new(),
            n => format!(" The same holds for {} more.", n - 1),
        };
        let message = format!(
            "No page offers {who} {name}{with}{about}. The service does it for {who} who asks{agreed}.{more} The condition stands only in the view. Put it in the rule or the rights."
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
    endless(&mut program, &mut walk, &plan)?;
    let mut told = Vec::new();
    let mut changed = Vec::new();
    if service {
        let twice::Told { found, learned, never, whole } = learned(&mut program, &plan)?;
        // A walk with another limit sees other pages. The contracts say what every command sees.
        match (whole && args.limit == LIMIT).then(|| learns(root, &learned)) {
            Some(Ok(lines)) => changed = lines,
            Some(Err(why)) => out.push(shown!["a change of contracts/learns/, which nobody could write · ", Name(&why.code)]),
            None if !whole => out.push("who learns a field or what keeps a copy of it where something had no time left or was at fault, so contracts/learns/ stays as it is".into()),
            None => {}
        }
        let (fails, others): (Vec<_>, _) = found.into_iter().partition(|one| twice::fails(one.code));
        told = others;
        walk.found.extend(fails);
        let never = never.iter().map(|name| format!("a change by {name} that the service stores"));
        walk.unasked.extend(never);
    }
    let unasked = std::mem::take(&mut walk.unasked);
    out.extend(unasked.iter().map(|text| Name(text).into()));
    let complete = out.is_empty();

    walk.found.sort_by(|a, b| a.place.cmp(&b.place));
    let findings = tell(root, app, &functions, &walk.found, args.json)?;
    let good = findings.is_empty();
    // It comes once, and again if somebody else learns the field, or by another way.
    let (now, earlier) = (Record::of(told.iter().map(Defect::sentence)), Record::read(root, record::TOLD));
    let before = |one: &Defect| earlier.as_ref().is_some_and(|old| old.told(&one.sentence()));
    let told_before: Vec<_> = told.iter().filter(|one| before(one)).map(|one| one.code).collect();
    let old = told_before.len();
    let pages: usize = counts.iter().map(|(_, count)| count).sum();
    let kinds = walk.kinds.len();
    if args.json {
        let people: BTreeMap<_, _> = counts.iter().copied().collect();
        let left: Vec<_> = out.iter().map(|text| Message::from(text.clone())).collect();
        let mut notices = tell(root, app, &functions, &told, true)?;
        for (notice, one) in notices.iter_mut().zip(&told) {
            notice["told_before"] = json!(before(one));
        }
        show::json(&json!({
            "ok":good, "complete":complete, "pages":pages, "kinds":kinds, "people":people,
            "records":known,
            "findings":findings, "notices":notices, "not_shown":left, "after_erasure":stuck,
            "changed":changed.iter().skip(1).map(|line| line.trim_start()).collect::<Vec<_>>(),
        }));
        if show::intact() {
            now.write(root, record::TOLD);
        }
        return Ok(good);
    }
    told.retain(|one| !before(one));
    tell(root, app, &functions, &told, false)?;
    if show::intact() {
        now.write(root, record::TOLD);
    }
    let many = |n: usize, one: &'static str| shown![n, " ", one, if n == 1 { "" } else { "s" }];
    let start = match (findings.len(), complete) {
        (0, true) => "OK · ".into(),
        (0, false) => "No finding in ".into(),
        (n, _) => shown![many(n, "finding"), " in "],
    };
    let mut line = match site.pages.is_empty() {
        true => vec![shown![start, "0 pages"], many(known, "record")],
        false => vec![shown![start, many(pages, "page"), " of ", many(kinds, "kind")]],
    };
    if service && !site.pages.is_empty() {
        line.extend(counts.iter().map(|(who, count)| shown![*who, " ", *count]));
        line.push(many(known, "record"));
    }
    let say = if good { show::say } else { show::warn };
    say(Shown::list(line.into_iter(), " · "));
    if !complete {
        say(shown!["Not shown · ", Shown::list(out.into_iter(), " · ")]);
    }
    for text in &stuck {
        say(shown!["After an erasure · ", Name(text)]);
    }
    if old > 0 {
        // Whoever is erased leaves a copy, and nobody learns anything by that.
        let kept = told_before.iter().any(|code| *code == twice::KEPT);
        say(shown!["Told before · ", many(old, "thing"), " that somebody learns", if kept { " or an erasure leaves" } else { "" }, " · aivk walk --json has all of them"]);
    }
    changed.iter().for_each(|line| say((&Message::from(line.clone())).into()));
    if !site.pages.is_empty() && app.kinds.iter().any(|kind| !kind.lists.is_empty()) {
        say("The walk divides a list into pages itself. Which record and which field a person gets comes from the service.".into());
    }
    Ok(good)
}
