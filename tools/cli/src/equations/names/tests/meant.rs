//! Two promises about the rows that the Kit prints. No rewrite changes what a program
//! answers, and a printed row is accepted at its place. The expected answers come from the
//! generators below, which never ask the Kit what a program means.
use super::*;
use crate::runtime;
use std::{collections::BTreeMap, process::Command};

type Text = std::string::String;

const DOMAIN: &str = "Two(a String, b String)\nThree(a String, b String, c String)\nFour(a String, b String, c String, d String)\n";
const FIELDS: [&str; 4] = ["a", "b", "c", "d"];
const NAMES: [&str; 5] = ["", "", "Two", "Three", "Four"];

/// `domain` is the source of a module that `main` imports, or empty. One that holds `Twin`
/// is a second module too, so each of its names needs its module.
fn config(domain: &str) -> Text {
    let names: &[&str] = match () {
        _ if domain.is_empty() => &[],
        _ if domain.contains("Twin") => &["domain", "other"],
        _ => &["domain"],
    };
    let imports: Text = names.iter().map(|name| format!(", '{name}'")).collect();
    let own: Text = names.iter().map(|name| format!("[modules.{name}]\n")).collect();
    format!(
        "entry = 'main'\n[modules.main]\nexports = ['main']\nimports = ['aiv/console'{imports}]\ngrants = ['Print']\n{own}"
    )
}

fn sources(domain: &str, main: &str) -> Sources {
    let mut sources = Sources::from([("main".to_owned(), main.to_owned())]);
    if !domain.is_empty() {
        sources.insert("domain".into(), domain.into());
    }
    if domain.contains("Twin") {
        sources.insert("other".into(), domain.into());
    }
    sources
}

fn check(config: &str, sources: &Sources) -> Result<project::Checked, Diagnostic> {
    project::check_config(config, &mut sources.clone(), &Default::default())
}

/// Write every rewrite that `aivk repair` would, until none is left.
fn repaired(config: &str, sources: &mut Sources) -> Option<Diagnostic> {
    for _ in 0..40 {
        let error = check(config, sources).err()?;
        let Some(edits) = project::mechanical(&error).filter(|edits| !edits.is_empty()) else {
            return Some(error);
        };
        for edit in edits {
            edit.apply(sources.get_mut(&edit.module).unwrap());
        }
    }
    panic!("40 repairs\n{sources:#?}");
}

/// The rows that a refusal offers for the row at fault, each with what it is for.
fn offered(message: &str) -> Vec<(Text, Text)> {
    let own = message.split("\nThen ").next().unwrap();
    let rows = own.lines().filter_map(|line| {
        let (says, row) = line.strip_prefix("  ")?.split_once(", write ")?;
        Some((says.to_owned(), row.to_owned()))
    });
    rows.collect()
}

fn row_of(source: &str, at: u32) -> usize {
    crate::position(source, at as usize).0
}

/// Put a printed row in the place of the row at fault.
fn put(source: &str, row: usize, text: &str) -> Text {
    let mut lines: Vec<_> = source.lines().map(str::to_owned).collect();
    let old = &lines[row - 1];
    let indent = old[..old.len() - old.trim_start().len()].to_owned();
    lines[row - 1] = format!("{indent}{text}");
    lines.join("\n") + "\n"
}

/// Run equations that each give a String, all in one program.
fn answers(domain: &str, declared: &str, equations: &[Text]) -> Vec<Text> {
    let names: Vec<_> = (0..equations.len()).map(|i| format!("probe_{i}")).collect();
    let main = format!(
        "{declared}main!Print = lines([{}])\nlines rows!Print = case rows\n  [] -> print(\"end\")\n  [row, ..rest] ->\n    let _ = print(row)\n    lines(rest)\n",
        names.join(", ")
    );
    run(domain, main, equations)
}

/// Run equations that print, all in one program.
fn printed(domain: &str, equations: &[Text]) -> Vec<Text> {
    let calls = (0..equations.len()).map(|i| format!("  let _ = probe_{i}()\n"));
    let main = format!(
        "main!Print =\n{}  print(\"end\")\n",
        calls.collect::<Text>()
    );
    run(domain, main, equations)
}

fn run(domain: &str, mut main: Text, equations: &[Text]) -> Vec<Text> {
    for (i, equation) in equations.iter().enumerate() {
        let equation = equation.replace("probe", &format!("probe_{i}"));
        main += &equation.replace("Probe", &format!("Probe{i}"));
        main.push('\n');
    }
    let config = config(domain);
    let sources = sources(domain, &main);
    let app = check(&config, &sources).unwrap_or_else(|e| {
        let row = row_of(&sources[&e.module], e.offset);
        panic!(
            "{} {}",
            sources[&e.module].lines().nth(row - 1).unwrap(),
            e.message
        )
    });
    let dir = tempfile::tempdir().unwrap();
    let program = runtime::compile(&app, dir.path()).unwrap();
    let out = Command::new("escript").arg(program).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = Text::from_utf8(out.stdout).unwrap();
    let mut rows: Vec<_> = text.lines().map(str::to_owned).collect();
    assert_eq!(rows.pop().as_deref(), Some("end"));
    rows
}

fn orders(items: &[usize]) -> Vec<Vec<usize>> {
    if items.is_empty() {
        return vec![vec![]];
    }
    let mut all = Vec::new();
    for (i, first) in items.iter().enumerate() {
        let mut rest = items.to_vec();
        rest.remove(i);
        all.extend(orders(&rest).into_iter().map(|mut order| {
            order.insert(0, *first);
            order
        }));
    }
    all
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Written {
    /// `domain.Two(b, a)`, as every edition before this syntax.
    Qualified,
    /// The same where a second module declares the type, so the module stays.
    Needed,
    /// `Two(b, a)` for a type that this module declares as other languages do.
    Declared,
    /// `Two(b, a)`, from an author who gives values by place out of habit.
    Bare,
}

/// One equation with values whose names are fields of the type, in every order.
struct Case {
    written: Written,
    text: Text,
    row: Text,
    /// What it answers if each value takes the field at its place, or of its name.
    places: Text,
    names: Text,
}

fn letter(field: usize) -> Text {
    FIELDS[field].to_uppercase()
}

fn cases() -> Vec<Case> {
    let mut all = Vec::new();
    for size in 2..=4usize {
        let name = NAMES[size];
        let fields: Vec<usize> = (0..size).collect();
        let labels = fields
            .iter()
            .map(|i| format!("{}: \"{}\"", FIELDS[*i], letter(*i)));
        let labels = labels.collect::<Vec<_>>().join(", ");
        for order in orders(&fields) {
            for written in [
                Written::Qualified,
                Written::Needed,
                Written::Declared,
                Written::Bare,
            ] {
                let front = match written {
                    Written::Qualified | Written::Needed => "domain.",
                    Written::Declared | Written::Bare => "",
                };
                let whose = if written == Written::Needed { front } else { "" };
                let given: Vec<_> = order.iter().map(|i| FIELDS[*i]).collect();
                let lets: Text = fields
                    .iter()
                    .map(|i| format!("  let {} = \"{}\"\n", FIELDS[*i], letter(*i)))
                    .collect();
                let read: Vec<_> = fields.iter().map(|i| format!("t.{}", FIELDS[*i])).collect();
                let row = format!("  let t = {front}{name}({})", given.join(","));
                all.push(Case {
                    written,
                    text: format!("probe =\n{lets}{row}\n  {}\n", read.join(" <> ")),
                    row,
                    places: order.iter().map(|i| letter(*i)).collect(),
                    names: fields.iter().map(|i| letter(*i)).collect(),
                });
                let mut pattern = |shown: Vec<Text>, bound: Vec<(usize, usize)>| {
                    let result = match bound.is_empty() {
                        true => "\"-\"".to_owned(),
                        false => {
                            let names = bound.iter().map(|(_, i)| FIELDS[*i]);
                            names.collect::<Vec<_>>().join(" <> ")
                        }
                    };
                    let text = |pick: fn(&(usize, usize)) -> usize| match bound.is_empty() {
                        true => "-".to_owned(),
                        false => bound.iter().map(|pair| letter(pick(pair))).collect(),
                    };
                    let row = format!("  {front}{name}({}) -> {result}", shown.join(","));
                    all.push(Case {
                        written,
                        text: format!("probe = case {whose}{name}({labels})\n{row}\n"),
                        row,
                        places: text(|(place, _)| *place),
                        names: text(|(_, field)| *field),
                    });
                };
                // With `_` in every set of places.
                for mask in 0..1u32 << size {
                    let skip = |k: usize| mask & (1 << k) != 0;
                    let shown = order.iter().enumerate();
                    let shown =
                        shown.map(|(k, i)| if skip(k) { "_" } else { FIELDS[*i] }.to_owned());
                    let bound = order.iter().copied().enumerate().filter(|(k, _)| !skip(*k));
                    pattern(shown.collect(), bound.collect());
                }
                // The first ones, and `..` for the rest.
                for some in 1..size {
                    let shown = order[..some].iter().map(|i| FIELDS[*i].to_owned());
                    let shown = shown.chain(["..".to_owned()]).collect();
                    pattern(shown, order[..some].iter().copied().enumerate().collect());
                }
            }
        }
    }
    all
}

/// The old form of a type that stands beside equations.
fn declared(size: usize, old: bool) -> Text {
    let fields = FIELDS[..size].iter();
    match old {
        true => {
            let fields: Vec<_> = fields.map(|f| format!("{f}: String")).collect();
            format!("type {0} {{ {0}({1}) }}\n", NAMES[size], fields.join(", "))
        }
        false => {
            let fields: Vec<_> = fields.map(|f| format!("{f} String")).collect();
            format!("{}({})\n", NAMES[size], fields.join(", "))
        }
    }
}

/// A value whose name is the field of another place has two readings, and only its author
/// knows which one is meant. Either a program keeps the answer that it had, or the repair
/// leaves the row alone and shows both rows, each with the answer that it stands for.
#[test]
fn a_repair_never_moves_a_value_to_another_field() {
    let cases = cases();
    let (mut kept, mut asked) = (0, 0);
    let twins = format!("{DOMAIN}Twin = One | Other\n");
    let mut programs = BTreeMap::from([(DOMAIN, vec![]), (twins.as_str(), vec![])]);
    let found = std::thread::scope(|scope| {
        let parts: Vec<_> = cases
            .chunks(cases.len() / 8 + 1)
            .map(|cases| scope.spawn(move || cases.iter().map(settled).collect::<Vec<_>>()))
            .collect();
        let parts = parts.into_iter().map(|part| part.join().unwrap());
        parts.flatten().collect::<Vec<_>>()
    });
    for (case, (questions, rows)) in cases.iter().zip(found) {
        kept += usize::from(!questions);
        asked += usize::from(questions);
        let domain = match case.written {
            Written::Needed => &twins,
            _ => DOMAIN,
        };
        programs.get_mut(domain).unwrap().extend(rows);
    }
    let own: Text = (2..=4).map(|size| declared(size, false)).collect();
    // The equations about own types name the same types as the shared ones.
    assert_eq!(own, DOMAIN);
    for (domain, rows) in programs {
        let (equations, expected): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        assert_eq!(answers(domain, "", &equations), expected);
    }
    println!(
        "{} cases: {kept} kept their answer, {asked} are a question",
        cases.len()
    );
    assert!(
        cases.len() > 2000 && asked > 1400 && kept > 300,
        "{kept} {asked}"
    );
}

/// The repair of another row can hold a rewrite for the header of the row that asks. It
/// leaves that row as it is, and the rows that the message prints have both.
#[test]
fn a_repair_leaves_a_row_with_two_readings_alone() {
    let config = config(DOMAIN);
    let asks = "swap b:String a:String = domain.Two(b, a)";
    let main = format!("main!Print = print(\"a\")\nkeep s:String = s\n{asks}\n");
    let start = sources(DOMAIN, &main);
    let first = check(&config, &start).err().unwrap();
    assert!(project::finished(&first), "{}", first.message);
    for row in ["swap b a = Two(a, b)", "swap b a = Two(a: b, b: a)"] {
        assert!(first.message.contains(&format!(", write {row}")), "{}", first.message);
        let next = put(&main, 2, "keep s = s");
        assert!(check(&config, &sources(DOMAIN, &put(&next, 3, row))).is_ok(), "{row}");
    }
    let mut end = start;
    let left = repaired(&config, &mut end).expect("a question");
    assert_eq!(end["main"], main.replace("keep s:String", "keep s String"));
    assert_eq!(row_of(&main, left.offset), 3, "{}", left.message);
    assert_eq!(offered(&left.message).len(), 2, "{}", left.message);
}

/// Whether the case ends in a question, with every program that it leads to and its answer.
fn settled(case: &Case) -> (bool, Vec<(Text, Text)>) {
    let size = NAMES
        .iter()
        .rposition(|name| !name.is_empty() && case.row.contains(name));
    let own = case.written == Written::Declared;
    let twins = format!("{DOMAIN}Twin = One | Other\n");
    let (domain, head) = match case.written {
        Written::Declared => ("", declared(size.unwrap(), true)),
        Written::Needed => (twins.as_str(), Text::new()),
        _ => (DOMAIN, Text::new()),
    };
    let config = config(domain);
    let main = format!("{head}main!Print = print(probe)\n{}", case.text);
    let start = sources(domain, &main);
    let mut end = start.clone();
    let equation = |sources: &Sources| {
        let main = &sources["main"];
        main[main.rfind("\nprobe").unwrap() + 1..].to_owned()
    };
    // Without a module, a `_` or a value for each field, a bare name is a field. That is
    // the rule of this syntax and no habit from another one.
    let plain = case.written == Written::Bare && case.row.contains("..");
    let Some(error) = repaired(&config, &mut end) else {
        let answer = if plain { &case.names } else { &case.places };
        return (false, vec![(equation(&end), answer.clone())]);
    };
    assert_ne!(
        case.places, case.names,
        "a question about one reading\n{main}"
    );
    assert_eq!(error.code, "P009", "{main}\n{}", error.message);
    let same = |sources: &Sources| sources["main"].lines().any(|line| line == case.row);
    assert!(same(&end), "{main}\n{}", end["main"]);
    let row = row_of(&end["main"], error.offset);
    let rows = offered(&error.message);
    let says: Vec<_> = rows.iter().map(|(says, _)| says.as_str()).collect();
    assert_eq!(
        says,
        [
            "For the fields of these names",
            "For the fields at these places"
        ],
        "{main}\n{}",
        error.message
    );
    let rows = rows.into_iter().zip([&case.names, &case.places]);
    let rows = rows.map(|((_, text), answer)| {
        let mut next = end.clone();
        let mut main = put(&end["main"], row, &text);
        if own {
            // The message names the row of the declaration too.
            let (_, note) = error.message.split_once("\n  and ").unwrap();
            let (declaration, at) = note
                .lines()
                .next()
                .unwrap()
                .rsplit_once(" in row ")
                .unwrap();
            let at = at.trim_end_matches('.').parse().unwrap();
            main = put(&main, at, declaration);
        }
        next.insert("main".into(), main);
        if let Err(error) = check(&config, &next) {
            panic!("{text}\n{}\n{}", next["main"], error.message);
        }
        (equation(&next), answer.clone())
    });
    (true, rows.collect())
}

/// Pseudo-random and the same on every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }

    fn pick<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.below(from.len())]
    }
}

/// A program as the editions before this syntax wrote it, and what it answers.
struct Old {
    text: Text,
    answer: Text,
    /// It prints its answer itself.
    prints: bool,
}

const OLD_DOMAIN: &str = "pub type Two { Two(a: String, b: String) }\npub type Three { Three(a: String, b: String, c: String) }\npub type Four { Four(a: String, b: String, c: String, d: String) }\npub type Stage { Paid Held(String) }\n";
const NEW_DOMAIN: &str = "Stage = Paid | Held(String)\n";

/// Each arm writes one equation `probe` with its helpers and works out the answer itself.
fn old(kind: usize, dice: &mut Dice) -> Old {
    // Names that are fields of the types, and names that are not.
    let mut names = vec!["a", "b", "c", "d", "x", "note"];
    for i in (1..names.len()).rev() {
        names.swap(i, dice.below(i + 1));
    }
    let (p, q) = match kind < 2 && dice.below(3) > 0 {
        // A value with the name of a field is where a place and a name can differ.
        true => (FIELDS[dice.below(2)], "other"),
        false => (names[0], names[1]),
    };
    let words = ["ana", "bob", "x1", "", "$5", "a b"];
    let (v, w) = (dice.pick(&words), dice.pick(&words));
    let whole = |text: Text, answer: Text| Old {
        text,
        answer,
        prints: false,
    };
    match kind {
        // Values by place, read back by field.
        0 => {
            let size = 2 + dice.below(3);
            let mut given = FIELDS[..size].to_vec();
            for i in (1..size).rev() {
                given.swap(i, dice.below(i + 1));
            }
            if dice.below(4) == 0 {
                given[0] = "x";
            }
            let field = dice.below(size);
            whole(
                format!(
                    "probe = probe_of(\"A{v}\", \"B\", \"C\", \"D\", \"X\")\nprobe_of a:String b:String c:String d:String x:String =\n  let t = domain.{}({})\n  \"[\" <> t.{} <> \"]\"\n",
                    NAMES[size],
                    given.join(", "),
                    FIELDS[field]
                ),
                match given[field] {
                    "a" => format!("[A{v}]"),
                    name => format!("[{}]", name.to_uppercase()),
                },
            )
        }
        // Patterns by place, in a list, a tuple or alone, below a row that does not fit.
        1 => {
            let size = 2 + dice.below(3);
            let own: Vec<Text> = (0..size)
                .map(|i| format!("{}{i}", dice.pick(&words)))
                .collect();
            let given: Vec<_> = own.iter().map(|text| format!("\"{text}\"")).collect();
            let value = format!("probe_new({})", given.join(", "));
            let fields = &FIELDS[..size];
            let header: Vec<_> = fields.iter().map(|f| format!("{f}:String")).collect();
            let new = format!(
                "probe_new {} = domain.{}({})",
                header.join(" "),
                NAMES[size],
                fields.join(", ")
            );
            let (first, second) = (dice.below(size), dice.below(size));
            let part = |k: usize| match k {
                _ if k == first => p,
                _ if k == second => q,
                _ => "_",
            };
            let parts: Vec<_> = (0..size).map(part).collect();
            let pattern = format!("domain.{}({})", NAMES[size], parts.join(","));
            let (value, pattern) = match dice.below(3) {
                0 => (value, pattern),
                1 => (format!("[{value}]"), format!("[{pattern}, .._]")),
                _ => (format!("#({value}, 1)"), format!("#({pattern}, 1)")),
            };
            let (result, answer) = match first == second {
                true => (p.to_owned(), own[first].clone()),
                false => (
                    format!("{p} <> \"/\" <> {q}"),
                    format!("{}/{}", own[first], own[second]),
                ),
            };
            whole(
                format!("{new}\nprobe = case {value}\n  {pattern} -> {result}\n  _ -> \"none\"\n"),
                answer,
            )
        }
        // A String that holds the name of a value, as text and as a slot.
        2 => {
            let slot = dice.pick(&[p, q]);
            let value = if slot == p { v } else { w };
            let tail = dice.pick(&["", " and more", ".", "-1"]);
            let (f, answer) = match dice.below(2) {
                0 => ("", format!("to ${slot}{tail}")),
                _ => ("f", format!("to {value}{tail}")),
            };
            whole(
                format!(
                    "probe = probe_of(\"{v}\", \"{w}\")\nprobe_of {p}:String {q}:String = {f}\"to ${slot}{tail}\" <> \"|\" <> {p} <> {q}\n"
                ),
                format!("{answer}|{v}{w}"),
            )
        }
        // A name in a pattern that has a value already. It was always a new name.
        3 => {
            let result = dice.pick(&["probe_limit", "probe_limit <> \"!\""]);
            let end = if result.ends_with('!') || result.contains('!') {
                "!"
            } else {
                ""
            };
            let (subject, pattern) = match dice.below(4) {
                0 => (format!("\"{v}\""), "probe_limit"),
                1 => (format!("[\"{v}\"]"), "[probe_limit, .._]"),
                2 => (format!("#(1, \"{v}\")"), "#(1, probe_limit)"),
                _ => (format!("domain.Held(\"{v}\")"), "domain.Held(probe_limit)"),
            };
            whole(
                format!(
                    "probe_limit = \"L\"\nprobe = case {subject}\n  {pattern} -> {result}\n  _ -> \"none\"\n"
                ),
                format!("{v}{end}"),
            )
        }
        // Equations without parameters are called, alone and in a chain.
        4 => {
            let (body, answer) = match dice.below(3) {
                0 => ("probe_base() <> \"+\"".to_owned(), format!("{v}+")),
                1 => ("probe_base() |> probe_up probe_up".into(), format!("{v}!!")),
                _ => (
                    "probe_base() |> probe_up probe_put(\"z\")".into(),
                    format!("{v}!z"),
                ),
            };
            whole(
                format!(
                    "probe_base = \"{v}\"\nprobe_up s:String = s <> \"!\"\nprobe_put s:String t:String = s <> t\nprobe = {body}\n"
                ),
                answer,
            )
        }
        // A failure, and a Result that is matched.
        5 => {
            let fails = dice.below(2) == 0;
            let given = if fails { "" } else { "ok" };
            let (failure, code) = match dice.below(2) {
                0 => ("~e\"no_id\"", "no_id"),
                _ => ("~e(s <> \"gone\")", "gone"),
            };
            whole(
                format!(
                    "probe = case probe_read(\"{given}\")\n  Ok({p}) -> {p}\n  Error({q}) -> \"no \" <> {q}\nprobe_read s:String =\n  s == \"\" -> {failure}\n  _ -> Ok(s)\n"
                ),
                if fails {
                    format!("no {code}")
                } else {
                    "ok".into()
                },
            )
        }
        // A type of the module, whose alternatives have at most one value.
        6 => {
            let held = dice.below(2) == 0;
            let start = if held {
                format!("ProbeHeld(\"{v}\")")
            } else {
                "ProbeFree".into()
            };
            whole(
                format!(
                    "ProbeKind = ProbeHeld(String) | ProbeFree\nprobe = probe_of({start})\nprobe_of k = case k\n  ProbeHeld({p}) -> {p} <> \".\"\n  ProbeFree -> \"free\"\n"
                ),
                if held { format!("{v}.") } else { "free".into() },
            )
        }
        // Decisions over numbers, with a type on each parameter.
        7 => {
            let (n, top) = (dice.below(9), 1 + dice.below(8));
            let answer = match n {
                _ if n > top => "over",
                _ if n == top || n == 0 => "edge",
                _ => "under",
            };
            whole(
                format!(
                    "probe = probe_of({n}, {top})\nprobe_of n:Int top:Int =\n  n > top -> \"over\"\n  n == top || n == 0 -> \"edge\"\n  _ -> \"under\"\n"
                ),
                answer.into(),
            )
        }
        // A choice whose types come from another module.
        8 => {
            let paid = dice.below(2) == 0;
            let start = if paid {
                "domain.Paid".into()
            } else {
                format!("domain.Held(\"{v}\")")
            };
            whole(
                format!(
                    "probe = probe_of({start})\nprobe_of s:domain.Stage = case s\n  domain.Paid -> \"paid\"\n  domain.Held({p}) if {p} == \"\" -> \"empty\"\n  domain.Held({p}) -> {p}\n"
                ),
                match v {
                    _ if paid => "paid",
                    "" => "empty",
                    v => v,
                }
                .into(),
            )
        }
        // Every way to print.
        _ => {
            let (body, answer) = match dice.below(4) {
                0 => ("~p\"to $s\"".to_owned(), format!("to {v}")),
                1 => ("~p(probe_up(s))".into(), format!("{v}!")),
                2 => ("s |> probe_up probe_up ~p".into(), format!("{v}!!")),
                _ => ("~p(s <> \"$\")".into(), format!("{v}$")),
            };
            Old {
                text: format!(
                    "probe!Print = probe_say(\"{v}\")\nprobe_up s:String = s <> \"!\"\nprobe_say s!Print = {body}\n"
                ),
                answer,
                prints: true,
            }
        }
    }
}

const KINDS: usize = 10;

fn olds() -> Vec<Old> {
    let mut dice = Dice(20_261_223);
    (0..KINDS * 60).map(|i| old(i % KINDS, &mut dice)).collect()
}

/// The reading that has the meaning of the editions before.
const BEFORE: [&str; 3] = [
    "For the characters",
    "To take anything",
    "For the fields at these places",
];

/// Write what the message prints for this reading, with the names that change below it.
fn placed(source: &str, error: &Diagnostic, says: &str, row: &str) -> Text {
    let at = row_of(source, error.offset);
    let mut next = put(source, at, row);
    let line = format!("  {says}, write {row}\n  and ");
    if let Some((_, note)) = error.message.split_once(&line) {
        let note = note.lines().next().unwrap();
        let (fresh, rest) = note.split_once(" for ").unwrap();
        let name = rest.strip_suffix(" in the rows below it.").unwrap();
        let width = |line: &str| line.len() - line.trim_start().len();
        let mut lines: Vec<_> = next.lines().map(str::to_owned).collect();
        let own = width(&lines[at - 1]);
        for line in lines[at..].iter_mut().take_while(|line| width(line) > own) {
            *line = line.replace(name, fresh);
        }
        next = lines.join("\n") + "\n";
    }
    next
}

/// Take an old program to its end as an author does who writes what the Kit prints. For a
/// question, follow the reading of the editions before and only try the other ones.
fn upgraded(old: &Old) -> Result<(Text, bool), Text> {
    let config = config(OLD_DOMAIN);
    let main = format!(
        "main!Print = {}\n{}",
        if old.prints { "probe()" } else { "~p(probe())" },
        old.text
    );
    let mut sources = sources(OLD_DOMAIN, &main);
    let mut asked = false;
    for _ in 0..40 {
        let Err(error) = check(&config, &sources) else {
            let main = &sources["main"];
            return Ok((main[main.find('\n').unwrap() + 1..].to_owned(), asked));
        };
        if let Some(edits) = project::mechanical(&error).filter(|edits| !edits.is_empty()) {
            let mut written = sources.clone();
            // The printed rows and the repair are the same program.
            if finished::obey(&mut written, &error) {
                let mut repaired = sources.clone();
                for edit in edits {
                    edit.apply(repaired.get_mut(&edit.module).unwrap());
                }
                assert_eq!(
                    written[&error.module], repaired[&error.module],
                    "{}",
                    error.message
                );
            } else {
                for edit in edits {
                    edit.apply(written.get_mut(&edit.module).unwrap());
                }
            }
            assert_ne!(written, sources, "{}\n{main}", error.message);
            sources = written;
            continue;
        }
        let source = sources[&error.module].clone();
        let mut followed = None;
        for (says, row) in offered(&error.message) {
            let next = placed(&source, &error, &says, &row);
            let mut then = sources.clone();
            then.insert(error.module.clone(), next);
            if let Err(after) = check(&config, &then) {
                let here = after.module == error.module
                    && row_of(&then[&after.module], after.offset) == row_of(&source, error.offset);
                assert!(!here, "{row}\n{}\n{}\n{main}", error.message, after.message);
            }
            if BEFORE.contains(&says.as_str()) {
                followed = Some(then);
            }
        }
        let Some(next) = followed else {
            return Err(format!("{} {}", error.code, error.message));
        };
        asked = true;
        sources = next;
    }
    panic!("40 rounds\n{main}");
}

/// An old program that reaches the end answers what it did before. Where only its author
/// can tell, the repair stops, and the reading of the editions before is one of the rows.
#[test]
fn an_old_program_keeps_its_answer_to_the_end() {
    let olds = olds();
    let ended = std::thread::scope(|scope| {
        let parts: Vec<_> = olds
            .chunks(olds.len() / 8 + 1)
            .map(|olds| scope.spawn(move || olds.iter().map(upgraded).collect::<Vec<_>>()))
            .collect();
        let parts = parts.into_iter().map(|part| part.join().unwrap());
        parts.flatten().collect::<Vec<_>>()
    });
    let (mut equations, mut expected) = (Vec::new(), Vec::new());
    let (mut asked, mut stopped) = (0, BTreeMap::new());
    let mut kinds = [0; KINDS];
    for (i, (old, end)) in olds.iter().zip(ended).enumerate() {
        match end {
            Ok((text, question)) => {
                asked += usize::from(question);
                kinds[i % KINDS] += 1;
                equations.push((text, old.prints));
                expected.push(old.answer.clone());
            }
            Err(why) => {
                // Without a row there is nothing that could be wrong.
                assert!(!why.contains(", write "), "{why}\n{}", old.text);
                let first = why.split(['.', ':']).next().unwrap().to_owned();
                *stopped.entry(first).or_insert(0) += 1;
            }
        }
    }
    println!(
        "{} old programs, {asked} with a question, ended by kind {kinds:?}, stopped {stopped:?}",
        olds.len()
    );
    assert!(
        kinds.iter().filter(|n| **n > 10).count() >= KINDS - 1,
        "{kinds:?} {stopped:?}"
    );
    assert!(asked > 60, "{asked}");
    let domain = format!("{DOMAIN}{NEW_DOMAIN}");
    let pure: Vec<_> = equations
        .iter()
        .filter(|(_, prints)| !prints)
        .map(|(text, _)| text.clone())
        .collect();
    let answer = answers(&domain, "", &pure);
    let wanted = equations
        .iter()
        .zip(&expected)
        .filter(|((_, prints), _)| !prints);
    let wanted: Vec<_> = wanted.map(|(_, answer)| answer.clone()).collect();
    assert_eq!(answer, wanted);
    let prints: Vec<_> = equations
        .iter()
        .filter(|(_, prints)| *prints)
        .map(|(text, _)| text.clone())
        .collect();
    let printed = printed(&domain, &prints);
    let wanted = equations
        .iter()
        .zip(&expected)
        .filter(|((_, prints), _)| *prints);
    let wanted: Vec<_> = wanted.map(|(_, answer)| answer.clone()).collect();
    assert_eq!(printed, wanted);
}

/// The old programs for a Kit that still reads them: `cargo test old_programs -- --ignored
/// --nocapture`. They ran once on the Kit of 0.3.0-dev.5 to check the generator.
#[test]
#[ignore]
fn old_programs() {
    println!("{}", serde_json::json!({"domain":OLD_DOMAIN}));
    for old in olds() {
        println!(
            "{}",
            serde_json::json!({"text":old.text, "answer":old.answer, "prints":old.prints})
        );
    }
}

/// Write each row that the refusal of a program with one fault prints. Each one has to give
/// a program that checks. Returns what each row is for, and the program.
fn followed(config: &str, sources: &Sources, beside: &project::Beside) -> Vec<(Text, Sources)> {
    let check = |sources: &Sources| project::check_config(config, &mut sources.clone(), beside);
    let error = check(sources).err().expect("a program with a fault");
    let source = &sources[&error.module];
    let mut all = Vec::new();
    let mut next = sources.clone();
    if project::finished(&error) && finished::obey(&mut next, &error) {
        all.push(("the row".to_owned(), next));
    }
    for (says, row) in offered(&error.message) {
        let mut next = sources.clone();
        next.insert(error.module.clone(), placed(source, &error, &says, &row));
        all.push((says, next));
    }
    let row = row_of(source, error.offset);
    for (says, next) in &all {
        // P010 is the last rule, so a program that gets there with another row has no fault.
        let last = |after: &Diagnostic| {
            after.code == "P010" && row_of(&next[&after.module], after.offset) != row
        };
        if let Some(after) = check(next).err().filter(|after| !last(after)) {
            panic!(
                "{says}\n{source}\n{}\n{}\n{}",
                error.message, next[&error.module], after.message
            );
        }
    }
    all
}

/// A row that the Kit prints as finished is a row that it accepts. This is a rule for every
/// refusal, so add a program here for each row that ever broke it.
#[test]
fn a_printed_row_is_accepted_at_its_place() {
    const HEAD: &str = "User(id String, by String)\nPair(left User, right Int)\nid = \"root\"\nlimit = 3\nmain!Print = f(User(id: \"root\", by: \"z\"), 4, [\"a\", \"b\"])\n";
    let mut rows = 0;
    let mut try_one = |text: &str, wanted: usize| {
        let text = format!("{HEAD}{text}");
        let found = followed(&config(""), &sources("", &text), &Default::default());
        assert_eq!(found.len(), wanted, "{text}");
        rows += found.len();
        found
    };
    // A name with a value, in every place of a pattern, with every guard beside it.
    for (subject, pattern, result) in [
        ("u.id", "id", "id"),
        ("u", "User(id, by)", "id <> by"),
        ("u", "User(id, ..)", "id"),
        ("u", "User(id: by, by: id)", "id <> by"),
        (
            "Pair(left: u, right: n)",
            "Pair(left: User(id, ..), ..)",
            "id",
        ),
        (
            "Pair(left: u, right: n)",
            "Pair(left: User(by: id, ..), ..)",
            "id",
        ),
        ("xs", "[id, .._]", "id"),
        ("xs", "[_, id]", "id"),
        ("#(n, u.by)", "#(4, id)", "id"),
        ("Ok(u.by)", "Ok(id)", "id"),
        ("u.by", "\"z\" <> id", "id"),
        ("u.by", "\"z\" as id", "id"),
        ("u", "User(..) as id", "id.by"),
        ("n", "limit", "\"n\""),
        ("#(n, 1)", "#(limit, _)", "\"n\""),
    ] {
        for guard in ["", " if n > 1", " if n > 9 || n == 4", " if n > limit"] {
            for result in [
                format!(" {result}"),
                format!("\n      let y = {result}\n      y"),
            ] {
                let text = format!(
                    "f u User n xs!Print =\n  let s = case {subject}\n    {pattern}{guard} ->{result}\n    _ -> two(xs) <> u.by\n  print(s)\ntwo xs = case xs\n  [x, ..] -> x\n  [] -> \"\"\n"
                );
                // The type of the whole record is no String, so only one reading is left.
                let apart = pattern.ends_with("as id") && subject == "u";
                try_one(&text, if apart { 1 } else { 2 });
            }
        }
    }
    // A String with the name of a value, whose type decides the slot.
    for (text, value) in [
        ("total $n", "total $n:d"),
        ("cost $s", "cost $s"),
        ("cost $s:d", "cost $s"),
        ("total $n:d", "total $n:d"),
        ("$s has $n of $s", "$s has $n:d of $s"),
        // A plain String holds both signs, and a template writes each one twice.
        ("$s-$n:d.txt for $$", "$s-$n:d.txt for $$$$"),
    ] {
        let program = format!(
            "f u User n xs!Print = u.id,n |> show print\nshow s n =\n  n > 1 -> \"{text}\"\n  _ -> s\n"
        );
        let found = try_one(&program, 2);
        let row = format!("  n > 1 -> f\"{value}\"\n");
        assert!(found[0].1["main"].contains(&row), "{}", found[0].1["main"]);
    }
    println!("{rows} rows");
    assert!(rows > 230, "{rows}");
    // Guards that name a value beside a label, and before a binding that takes the name.
    for (text, says) in [
        (
            "f u n xs!Print = u |> g print\ng u = case u\n  User(id: a, ..) if a == id -> \"yes\"\n  _ -> \"no\"\n",
            "yes",
        ),
        (
            "f u n xs!Print = u |> g print\ng u =\n  let first = case u\n    User(id: a, ..) if a == id -> \"yes\"\n    _ -> \"no\"\n  let id = \"!\"\n  first <> id\n",
            "yes!",
        ),
        // A binding cannot see its own name, and a name inside a row ends with the row.
        (
            "f u n xs!Print = u |> g print\ng u =\n  let id = case u\n    User(id: a, ..) if a == id -> \"yes\"\n    _ -> \"no\"\n  id <> \"!\"\n",
            "yes!",
        ),
        (
            "f u n xs!Print = u,n |> g print\ng u n =\n  let first = case n\n    4 ->\n      let id = \"inner\"\n      id <> \" \"\n    _ -> \"\"\n  case u\n    User(id: a, ..) if a == id -> first <> \"yes\"\n    _ -> \"no\"\n",
            "inner yes",
        ),
        (
            "f u n xs!Print = u |> g print\ng u =\n  let id = \"other\"\n  case u\n    User(id: a, ..) if a == id -> \"yes\"\n    _ -> \"no\"\n",
            "no",
        ),
        (
            "f u n xs!Print = xs |> g print\ng xs = case xs\n  [\"a\", id2] -> case id2\n    x if x == id -> \"root\"\n    x if x == id2 -> \"same\"\n    _ -> \"no\"\n  _ -> \"none\"\n",
            "same",
        ),
        (
            "f u n xs!Print = n |> g print\ng n =\n  let a = case n\n    limit2 if limit2 > limit -> 1\n    _ -> 0\n  let b = case n\n    x if x > limit && a == 1 -> \"both\"\n    _ -> \"one\"\n  b\n",
            "both",
        ),
    ] {
        let sources = sources("", &format!("{HEAD}{text}"));
        let app = check(&config(""), &sources).unwrap_or_else(|e| panic!("{text}{}", e.message));
        let dir = tempfile::tempdir().unwrap();
        let program = runtime::compile(&app, dir.path()).unwrap();
        let out = Command::new("escript").arg(program).output().unwrap();
        assert_eq!(Text::from_utf8(out.stdout).unwrap().trim(), says, "{text}");
    }
}

/// Take the `f` from each template of a project. The Kit asks what the String means, and
/// the row for the value is the row that its author wrote.
pub(super) fn templates(config: &str, beside: &project::Beside, app: &Sources) -> usize {
    let mut asked = 0;
    for (module, source) in app {
        for (at, _) in source.match_indices("f\"") {
            let word = source[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
            let end = source[at + 2..].find('"').unwrap();
            if word || !source[at + 2..][..end].contains('$') || source[..at].ends_with('$') {
                continue;
            }
            let mut spoiled = app.clone();
            spoiled.get_mut(module).unwrap().remove(at);
            // `$0` names no value, so that String is one more program.
            let error = project::check_config(config, &mut spoiled.clone(), beside).err();
            let asks = error.is_some_and(|e| e.message.starts_with("This String prints $"));
            if !asks {
                continue;
            }
            let found = followed(config, &spoiled, beside);
            assert_eq!(found[0].0.split(" of ").next(), Some("For the value"));
            assert_eq!(found[0].1[module], *source);
            asked += 1;
        }
    }
    asked
}
