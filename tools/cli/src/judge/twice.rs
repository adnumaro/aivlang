//! Who learns what. The program of the walk does the same thing in several stores that differ in
//! one field, and tells what somebody learned about it who may not read it
//! (`runtime/beam/twice.hrl`). Here is what it has to know from the source, and what follows for
//! the author.
use super::{Defect, Functions, reached, walk::Place};
use crate::{
    acts::Acts,
    contract::Learned,
    effects::{function_name, is_constructor},
    equations::{forms, html},
    pages::{MODULE, Site, behind, binary, word},
    project::Checked,
};
use aiv_core::{
    ast::{
        BinOp, Pattern, TypedConstant, TypedExpr, TypedPattern,
        visit::{self, Visit},
    },
    strings::to_snake_case,
};
use aiv_transition::show::{Message, Shown};
use aiv_transition::shown;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Another site gets the field by itself, somebody learns it, and the service gives it away. The last one is
/// another question to the same runs: a copy of it stays when the person is erased whom it is about.
const SITE: &str = "Y040";
const LEARNED: &str = "Y041";
const SERVICE: &str = "Y042";
pub(super) const KEPT: &str = "Y043";

/// What a code does: the walk fails, or it tells the author once and accepts the program. A program
/// can mean what it tells, so only a fault of the service fails. Nothing else decides about it.
pub(super) fn fails(code: &str) -> bool {
    code == SERVICE
}

/// The longest text that somebody compares.
const LONGEST: usize = 80;

/// The texts and the numbers that a function compares: in a pattern, beside an operator, or given
/// to a function that writes no page with them. Every other text is for a person.
#[derive(Default)]
struct Compared {
    texts: BTreeSet<String>,
    numbers: BTreeSet<i64>,
    /// Whether a value counts where it stands.
    counts: bool,
}

impl Compared {
    fn number(&mut self, text: &str) {
        self.numbers.extend(text.replace('_', "").parse::<i64>());
    }
}

impl<'ast> Visit<'ast> for Compared {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        let counts = match expr {
            TypedExpr::String { value, .. } if self.counts => {
                self.texts.insert(value.to_string());
                return;
            }
            TypedExpr::Int { value, .. } if self.counts => return self.number(value),
            TypedExpr::BinOp { operator, .. } => *operator != BinOp::Concatenate,
            TypedExpr::Call { fun, .. } if !is_constructor(fun) => {
                // The Kit itself writes the names of the fields into the calls for a form.
                let writes = |name: String| [html::MODULE, crate::base::MODULE, forms::MODULE, MODULE].contains(&name.split('.').next().unwrap_or_default());
                !function_name(fun).is_some_and(writes)
            }
            // A value inside another one counts as that one does, as in Ok("paid").
            TypedExpr::Call { .. } | TypedExpr::List { .. } | TypedExpr::Tuple { .. } | TypedExpr::Block { .. } => self.counts,
            _ => false,
        };
        let outer = std::mem::replace(&mut self.counts, counts);
        visit::visit_typed_expr(self, expr);
        self.counts = outer;
    }
    /// Only a condition of a case has one inside a function.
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

/// The functions that twice.hrl gets from the source.
pub(super) fn given(app: &Checked, functions: &Functions, site: &Site, now: i64) -> String {
    let own: BTreeMap<_, _> = functions
        .iter()
        .map(|(module, name, fun)| {
            let mut found = Compared::default();
            found.visit_typed_function(fun);
            (format!("{module}.{name}"), found)
        })
        .collect();
    let row = |of: String, names: BTreeSet<String>, clock: bool| {
        let all = || names.iter().filter_map(|name| own.get(name));
        let texts: BTreeSet<_> = all().flat_map(|own| &own.texts).filter(|text| (1..=LONGEST).contains(&text.len())).collect();
        let mut numbers: BTreeSet<_> = all().flat_map(|own| &own.numbers).copied().collect();
        let asks = |name: &String| app.effects.get(name).is_some_and(|all| all.contains("Clock"));
        numbers.extend((clock || names.iter().any(asks)).then_some(now));
        let texts: Vec<_> = texts.into_iter().map(|text| binary(text)).collect();
        let numbers: Vec<_> = numbers.iter().map(i64::to_string).collect();
        format!("twice_literals({of}) -> {{[{}],[{}]}};\n", texts.join(","), numbers.join(","))
    };
    let mut out = String::new();
    for page in &site.pages {
        out += &row(format!("{{page,'{}'}}", to_snake_case(&page.name)), behind(app, &site.view, &page.name), false);
    }
    let mut runs = Vec::new();
    for kind in &app.kinds {
        let operations = || kind.operations.iter();
        let roots = operations().map(|(_, own)| own.function.clone()).chain([kind.main()]);
        let clock = operations().any(|(_, own)| own.context.iter().any(|name| name == "now"));
        out += &row(format!("{{kind,{}}}", binary(&kind.name)), reached(functions, roots.collect()), clock);
        let one = |name: &str, function: &str| format!("{{{},{},{}}}", binary(&kind.name), binary(name), binary(function));
        runs.push(one("main", &kind.main()));
        runs.extend(operations().map(|(name, own)| one(name, &own.function)));
    }
    let acts = app.acts.iter().flat_map(|acts: &Acts| &acts.all);
    let acts: Vec<_> = acts.map(|act| format!("{} => {}", binary(&word(&act.name)), binary(&act.name))).collect();
    format!(
        "{out}twice_literals(_) -> {{[],[]}}.\ntwice_runs() -> [{}].\ntwice_acts() -> #{{{}}}.\n",
        runs.join(","),
        acts.join(",")
    )
}

/// What the program has found.
pub(super) struct Told {
    /// Each way that a field goes.
    pub found: Vec<Defect>,
    /// The same for the contracts, without what changes although nobody learns anything new.
    pub learned: Learned,
    /// The operations and acts of which the service stored nothing in any store.
    pub never: Vec<String>,
    /// Whether every run came to its end. Otherwise nobody knows what the others would have told.
    pub whole: bool,
}

/// `place` finds the place in the source.
pub(super) fn told(text: &str, place: impl Fn(&str) -> Place) -> Told {
    let mut lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("a line of the comparison"))
        .collect();
    let last = lines.pop().unwrap_or_default();
    let names = |all: &Value| -> Vec<String> {
        let all = all.as_array().into_iter().flatten();
        all.filter_map(|one| one.as_str().map(str::to_owned)).collect()
    };
    let mut learned = Learned::new();
    let one = |line: &Value| {
        let (code, rule) = match line["rule"].as_str().unwrap_or_default() {
            "site" => (SITE, "field-to-a-site"),
            "differs" | "replaces" => (SERVICE, "field-of-others"),
            "keeps" => (KEPT, "kept-copy"),
            _ => (LEARNED, "learned-field"),
        };
        let edit = Shown::parts(&line["edit"]);
        let edit = match fails(code) {
            true => shown!["So ", edit, "."],
            false => shown![
                "Is this intended? If it is, do nothing. If not, ",
                edit,
                ". Whoever signs the contracts hears of it too."
            ],
        };
        let [says, example, count] = ["says", "example", "count"].map(|part| Shown::parts(&line[part]));
        let [kind, by, much] = ["kind", "by", "much"].map(|part| line[part].as_str().unwrap_or_default());
        for field in names(&line["fields"]).iter().filter(|_| !fails(code)) {
            let way = learned.entry(kind.to_owned()).or_default().entry(format!("{field}.{by}")).or_default();
            for who in names(&line["who"]) {
                *way.entry(who).or_default() |= much == "the value";
            }
        }
        Defect {
            code,
            rule,
            message: Message::lines(&[says, example, edit, count]),
            place: place(line["place"].as_str().unwrap_or_default()),
            pages: names(&line["pages"]).into_iter().collect(),
        }
    };
    let found: Vec<_> = lines.iter().map(one).collect();
    let whole = last["whole"] == true && !found.iter().any(|one| fails(one.code));
    Told { found, learned, never: names(&last["never"]), whole }
}
