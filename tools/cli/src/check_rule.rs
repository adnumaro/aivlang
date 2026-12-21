//! Check a business rule against cases supplied by somebody other than its
//! author. Remove and invert every comparison of the acting identity and require
//! the same cases to notice. Expected outcomes are data. The rule stays in Aiv.
use crate::{
    Diagnostic, EXT, backend, compose, evidence, infra, project, runtime, typed_vote, web,
};
use crate::{advice::comparison, operation::InterfaceType as Ty, operation::Sources, witness};
use identity::{Comparison, Path as Place};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

mod identity;

const MAX_CASES: usize = 256;
const MAX_FILE_BYTES: u64 = 256 * 1024;
const LIMIT: &str = "The cases check the rule against whoever wrote the cases. They cannot show that the cases match what the operator meant.";

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(default_value = ".")]
    path: PathBuf,
    /// Independent cases as JSON. Keep this file outside the author's write access.
    #[arg(long, value_name = "FILE")]
    cases: PathBuf,
    /// Approved project. Required when the project declares read access.
    #[arg(long, value_name = "PROJECT")]
    against: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suite {
    operation: String,
    /// Only a Boolean decision names where its two identities live.
    actor: Option<String>,
    author: Option<String>,
    cases: Vec<Case>,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    actor: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    author: Option<Value>,
    given: Map<String, Value>,
    /// true or false for a decision. The stored value or null for a record.
    expect: Value,
}

struct Snapshot {
    app: project::Checked,
    manifest: String,
    sources: Sources,
    inputs: infra::Inputs,
    base: String,
}

fn snapshot(path: &Path) -> Result<Snapshot, Diagnostic> {
    let manifest = project::config(path)?;
    let sources = project::load(path)?;
    let inputs = infra::inputs(path)?;
    let base = compose::input_base(
        EXT,
        &manifest,
        evidence::product(path)?.as_deref(),
        evidence::decision(path)?.as_deref(),
        &inputs,
        &sources,
    );
    let app = project::check_config(&manifest, &mut sources.clone())?;
    infra::compile(&inputs, &app)?;
    Ok(Snapshot {
        app,
        manifest,
        sources,
        inputs,
        base,
    })
}

fn invalid(reason: impl Into<String>) -> Diagnostic {
    Diagnostic::project("K001", reason)
}

fn read(path: &Path) -> Result<(Vec<Suite>, String), Diagnostic> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return Err(invalid("Use a regular JSON case file up to 256 KiB."));
    }
    let text = fs::read_to_string(path)?;
    let suites: Vec<Suite> =
        serde_json::from_str(&text).map_err(|e| invalid(format!("Unreadable case file · {e}")))?;
    let names: BTreeSet<_> = suites.iter().map(|s| &s.operation).collect();
    if suites.is_empty() || names.len() != suites.len() {
        return Err(invalid("List each operation once and at least one."));
    }
    for suite in &suites {
        let names: BTreeSet<_> = suite.cases.iter().map(|c| &c.name).collect();
        if !(1..=MAX_CASES).contains(&suite.cases.len()) || names.len() != suite.cases.len() {
            return Err(invalid(format!(
                "Give {} between 1 and {MAX_CASES} cases with distinct names.",
                suite.operation
            )));
        }
    }
    Ok((suites, runtime::shape_id(&text)))
}

fn compare_grants(old: &Snapshot, new: &Snapshot) -> Result<(), Diagnostic> {
    if old.inputs != new.inputs {
        return Err(Diagnostic::project(
            "K005",
            "The infra/ contracts differ from the approved project. Review that change separately.",
        ));
    }
    let (before, after) = (web::readers(&old.app), web::readers(&new.app));
    let mut witnesses = Vec::new();
    for field in before.keys().chain(after.keys()).collect::<BTreeSet<_>>() {
        let role = |rows: &BTreeMap<String, String>| rows.get(field).cloned();
        let (old, new) = (role(&before), role(&after));
        comparison::readers(&mut witnesses, field, old.as_deref(), new.as_deref());
    }
    let plain = |app: &project::Checked| {
        let fields = app.gate.iter().flat_map(|gate| gate.exposed.clone());
        fields.collect::<BTreeSet<_>>()
    };
    let (before, after) = (plain(&old.app), plain(&new.app));
    for field in before.union(&after) {
        let sql = [before.contains(field), after.contains(field)];
        comparison::probe(&mut witnesses, "sql_plaintext", field, "sql", sql);
    }
    let Some(first) = witnesses
        .iter()
        .find(|w| w["after"] == true)
        .or(witnesses.first())
    else {
        return Ok(());
    };
    let change = if first["after"] == true {
        "New disclosure outside the approved projection"
    } else {
        "Lost read grant"
    };
    let mut error = Diagnostic::project(
        "K005",
        format!(
            "{change} · {} can{} read {}.",
            first["input"].as_str().unwrap(),
            if first["after"] == true {
                " now"
            } else {
                " no longer"
            },
            first["field"].as_str().unwrap()
        ),
    );
    error.details = Some(Box::new(
        json!({"baseline_base":old.base,"current_base":new.base,"witnesses":witnesses}),
    ));
    Err(error)
}

/// What the Kit needs to place a case into the arguments of an operation.
struct Rule {
    operation: String,
    parameters: Vec<String>,
    shapes: Vec<String>,
    result: String,
    /// The host supplies the author on creation, so a case omits it.
    creates: bool,
    actor: Option<Place>,
    author: Option<Place>,
}

fn rule(
    app: &project::Checked,
    operation: &str,
    actor: Option<&str>,
    author: Option<&str>,
) -> Result<Rule, Diagnostic> {
    let unsupported = || {
        Diagnostic::project(
            "K002",
            format!(
                "Choose a record operation from [web.records] or an exported pure Bool function instead of {operation}."
            ),
        )
    };
    let (module, name) = operation.split_once('.').ok_or_else(unsupported)?;
    let fun = web::exported(app, module, name)
        .filter(|_| app.effects.get(operation).is_some_and(|row| row.is_empty()))
        .ok_or_else(unsupported)?;
    let ty = |t: &aiv_core::type_::Type| Ty::of(t, &mut BTreeMap::new());
    let types: Vec<_> = fun.arguments.iter().map(|arg| ty(&arg.type_)).collect();
    let record = record_operations(app).find(|(_, target)| *target == operation);
    let (parameters, actor, author) = if record.is_some() {
        if actor.is_some() || author.is_some() {
            return Err(invalid(format!(
                "Omit the actor and author paths of {operation}. The host binds both in its context."
            )));
        }
        let context = web::fields(app, &types[0]);
        let place = |field: &str| {
            context
                .contains_key(field)
                .then(|| vec!["context".to_string(), field.to_string()])
        };
        let names: &[&str] = if types.len() == 3 {
            &["context", "parent", "input"]
        } else {
            &["context", "parent", "old", "input"]
        };
        let names = names.iter().map(|n| n.to_string()).collect();
        (names, place("actor"), place("author"))
    } else if fun.return_type.is_bool() {
        let names: Vec<String> = fun
            .arguments
            .iter()
            .map(|arg| arg.names.get_variable_name().map(ToString::to_string))
            .collect::<Option<_>>()
            .ok_or_else(unsupported)?;
        let place = |path: Option<&str>| {
            path.map(|p| p.split('.').map(str::to_string).collect::<Place>())
                .filter(|p| names.contains(&p[0]))
                .ok_or_else(|| {
                    invalid(format!(
                        "Name the parameter or field that holds the actor and the author of {operation}, such as who.name."
                    ))
                })
        };
        let (actor, author) = (place(actor)?, place(author)?);
        (names, Some(actor), Some(author))
    } else {
        return Err(unsupported());
    };
    let shape = |t: &Ty| typed_vote::case_value(t, &app.modules);
    Ok(Rule {
        operation: operation.to_string(),
        parameters,
        shapes: types.iter().map(shape).collect::<Result<_, _>>()?,
        result: shape(&ty(&fun.return_type))?,
        creates: record.is_some_and(|(name, _)| name == "create"),
        actor,
        author,
    })
}

fn record_operations(app: &project::Checked) -> impl Iterator<Item = (&str, &str)> {
    web::record_families(app).flat_map(|(_, family)| {
        let operations = family["operations"].as_object().unwrap();
        operations
            .iter()
            .map(|(name, row)| (name.as_str(), row["operation"].as_str().unwrap()))
    })
}

impl Rule {
    fn arguments(&self, case: &Case) -> Result<Vec<Value>, Diagnostic> {
        let wrong =
            |reason: &str| invalid(format!("{} · {} · {reason}", self.operation, case.name));
        let author = match (&case.author, self.creates) {
            (None, true) => &case.actor,
            (Some(author), false) => author,
            (Some(_), true) => return Err(wrong("Omit the author. The actor creates the record.")),
            (None, false) => return Err(wrong("Name the author of the stored state.")),
        };
        let mut given = case.given.clone();
        for (place, value) in [(&self.actor, &case.actor), (&self.author, author)] {
            let Some(place) = place else { continue };
            let (last, parents) = place.split_last().unwrap();
            let mut at = &mut given;
            for key in parents {
                let next = at.entry(key).or_insert_with(|| json!({}));
                at = next
                    .as_object_mut()
                    .ok_or_else(|| wrong(&format!("Give {key} as an object.")))?;
            }
            if at.insert(last.clone(), value.clone()).is_some() {
                return Err(wrong(&format!(
                    "Leave {} out of given. The case already names it.",
                    place.join(".")
                )));
            }
        }
        let values = self.parameters.iter().map(|name| given.remove(name));
        values
            .collect::<Option<Vec<_>>>()
            .filter(|_| given.is_empty())
            .ok_or_else(|| wrong(&format!("Give exactly {}.", self.parameters.join(", "))))
    }

    // The same action under another actor. Only the actor changes, so a
    // difference between two variants comes from the identity comparison.
    fn neighbors(&self, cases: &[Case]) -> Vec<Case> {
        let stranger = json!("someone-else");
        let known: Vec<_> = cases
            .iter()
            .flat_map(|c| [Some(&c.actor), c.author.as_ref()])
            .flatten()
            .chain([&stranger])
            .collect();
        let mut result = Vec::new();
        for case in cases {
            let other = known.iter().copied().find(|v| {
                v.is_string() == case.actor.is_string()
                    && **v != case.actor
                    && Some(*v) != case.author.as_ref()
            });
            for actor in [case.author.as_ref(), other].into_iter().flatten() {
                if *actor != case.actor {
                    let actor = actor.clone();
                    result.push(Case {
                        actor,
                        ..case.clone()
                    });
                }
            }
        }
        result
    }
}

struct Variant {
    name: &'static str,
    meaning: &'static str,
    source: String,
}

const REMOVED_TRUE: (&str, &str) = ("removed_as_true", "always holds");
const REMOVED_FALSE: (&str, &str) = ("removed_as_false", "never holds");
const INVERTED: (&str, &str) = ("inverted", "is inverted");

/// Edit only the span of a comparison found in the checked tree. Comparing the
/// actor with itself removes the condition and still has the original types.
fn variants(source: &str, c: &Comparison) -> Option<(String, Vec<Variant>)> {
    let text = |start: u32, end: u32| source.get(start as usize..end as usize);
    let (left, right) = (
        text(c.left.start, c.left.end)?,
        text(c.right.start, c.right.end)?,
    );
    let actor = text(c.actor.start, c.actor.end)?;
    let (same, opposite) = if c.equal { ("==", "!=") } else { ("!=", "==") };
    if text(c.left.end, c.right.start)?.trim() != same {
        return None;
    }
    let make = |(name, meaning), condition: String| {
        let head = &source[..c.left.start as usize];
        let tail = &source[c.right.end as usize..];
        Variant {
            name,
            meaning,
            source: format!("{head}{condition}{tail}"),
        }
    };
    Some((
        source[c.left.start as usize..c.right.end as usize].to_string(),
        vec![
            make(REMOVED_TRUE, format!("{actor} == {actor}")),
            make(REMOVED_FALSE, format!("{actor} != {actor}")),
            // Swapped operands keep an inverted row distinct from an existing one.
            make(INVERTED, format!("{right} {opposite} {left}")),
        ],
    ))
}

fn comparisons(app: &project::Checked, rule: &Rule) -> Result<Vec<Comparison>, Diagnostic> {
    let Some(actor) = &rule.actor else {
        return Ok(Vec::new());
    };
    let walk = identity::walk(app, &rule.operation, &rule.parameters, actor);
    if let Some((module, offset)) = walk.lost {
        return Err(Diagnostic::at(
            "K003",
            &module,
            offset,
            "The check cannot follow the acting identity here. Compare it directly with == or !=, through a let name or in a named function.",
        ));
    }
    if walk.found.is_empty() && rule.author.is_some() && !rule.creates {
        return Err(Diagnostic::project(
            "K003",
            format!(
                "{} receives the actor and the author and never compares the actor. Add the check or stop passing both.",
                rule.operation
            ),
        ));
    }
    Ok(walk.found)
}

fn incomplete() -> Diagnostic {
    Diagnostic::project(
        "K006",
        "Incomplete observation. Check Erlang/OTP and ensure the rule terminates on every case within the time and heap limits.",
    )
}

// The host's own decoder and encoder, without its transaction entry.
fn observer() -> String {
    let typed = include_str!("../../../packages/server/typed.hrl");
    // Its calls are indented. Only the definition starts a line.
    let start = typed.find("\ndecode_record(").expect("record decoder");
    [
        aiv_runtime::CASES,
        &typed[start..],
        include_str!("../../../packages/http/web_codec.hrl"),
    ]
    .join("\n")
}

struct Target {
    comparison: Comparison,
    text: String,
    variants: Vec<Variant>,
}

pub(crate) fn run(args: &Args, sources: &mut Sources) -> Result<(), Diagnostic> {
    *sources = project::load(&args.path)?;
    let new = snapshot(&args.path)?;
    let (suites, digest) = read(&args.cases)?;
    let old = args.against.as_deref().map(snapshot).transpose();
    let old = old.map_err(|e| {
        Diagnostic::project(
            "K005",
            format!("Cannot check the approved project · {}", e.message),
        )
    })?;
    match &old {
        Some(old) => compare_grants(old, &new)?,
        None if new.app.gate.is_some() || !new.inputs.is_empty() => {
            return Err(Diagnostic::project(
                "K005",
                "This project declares read access or infrastructure. Name the approved project with --against.",
            ));
        }
        None => {}
    }
    // Generated transition offsets do not belong to the original file.
    if !new.app.transitions.is_empty() {
        return Err(Diagnostic::project(
            "K002",
            "Projects with generated transitions are not supported. Move the rule to an ordinary module.",
        ));
    }
    for (_, operation) in record_operations(&new.app) {
        if !suites.iter().any(|s| s.operation == operation)
            && !comparisons(&new.app, &rule(&new.app, operation, None, None)?)?.is_empty()
        {
            return Err(invalid(format!(
                "{operation} compares the acting identity and has no cases."
            )));
        }
    }

    let mut modules = Vec::new();
    let mut plans = Vec::new();
    let mut requests = Vec::new();
    for suite in &suites {
        let rule = rule(
            &new.app,
            &suite.operation,
            suite.actor.as_deref(),
            suite.author.as_deref(),
        )?;
        let neighbors = rule.neighbors(&suite.cases);
        let inputs = suite.cases.iter().chain(&neighbors);
        let inputs = inputs
            .map(|c| rule.arguments(c))
            .collect::<Result<Vec<_>, _>>()?;
        let mut targets = Vec::new();
        let mut files = Vec::new();
        for comparison in comparisons(&new.app, &rule)? {
            let module = &comparison.module;
            let unwritten =
                |reason: String| Diagnostic::at("K003", module, comparison.left.start, reason);
            let (text, variants) =
                variants(&new.sources[module], &comparison).ok_or_else(|| {
                    unwritten(
                        "Write this comparison without parentheses around either operand.".into(),
                    )
                })?;
            for variant in &variants {
                let mut changed = new.sources.clone();
                changed.insert(module.clone(), variant.source.clone());
                let app = project::check_config(&new.manifest, &mut changed).map_err(|e| {
                    unwritten(format!(
                        "The Kit cannot build the variant where this comparison {} · {}",
                        variant.meaning, e.message
                    ))
                })?;
                let file = format!("variant{}_{}", requests.len(), files.len());
                modules.push((
                    format!("{file}.erl"),
                    backend::generate(&app.modules[module]),
                ));
                files.push(file);
            }
            targets.push(Target {
                comparison,
                text,
                variants,
            });
        }
        let (module, name) = suite.operation.split_once('.').unwrap();
        requests.push(json!({
            "module":backend::beam_name(module),
            "function":aiv_core::erlang::escape_erlang_existing_name(name),
            "arguments":rule.shapes, "result":rule.result, "inputs":inputs, "variants":files
        }));
        plans.push((suite, rule, neighbors, targets));
    }

    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    runtime::compile(&new.app, dir)?;
    for (file, source) in modules {
        fs::write(dir.join(file), source)?;
    }
    let request = Value::Array(requests).to_string();
    witness::observe_in(
        dir,
        &observer(),
        request.as_bytes(),
        Duration::from_secs(60),
    )
    .ok_or_else(incomplete)?;
    let results: Vec<Vec<Vec<Value>>> =
        serde_json::from_slice(&fs::read(dir.join("results.json"))?).map_err(|_| incomplete())?;

    let mut mismatches = Vec::new();
    let mut total = 0;
    for ((suite, rule, ..), runs) in plans.iter().zip(&results) {
        total += suite.cases.len();
        for (case, answer) in suite.cases.iter().zip(&runs[0]) {
            if let Some(i) = answer["malformed"].as_u64() {
                return Err(invalid(format!(
                    "{} · {} · {} does not match its Aiv type.",
                    rule.operation, case.name, rule.parameters[i as usize]
                )));
            }
            if answer.get("value") != Some(&case.expect) {
                mismatches.push(json!({"operation":rule.operation,"case":case,"actual":answer}));
            }
        }
    }
    let fail = |mut error: Diagnostic, key: &str, rows: Vec<Value>| {
        error.details = Some(Box::new(
            json!({"cases_sha256":digest,"current_base":new.base,key:rows,"limit":LIMIT}),
        ));
        Err(error)
    };
    if let Some(first) = mismatches.first() {
        let error = Diagnostic::project(
            "K004",
            format!(
                "The rule disagrees with {} of {total} cases. First · {} · {} · expected {}, got {}.",
                mismatches.len(),
                first["operation"].as_str().unwrap(),
                first["case"]["name"].as_str().unwrap(),
                first["case"]["expect"],
                first["actual"].get("value").unwrap_or(&json!("a failure")),
            ),
        );
        return fail(error, "mismatches", mismatches);
    }

    let mut survivors = Vec::new();
    let mut reports = Vec::new();
    let mut first = None;
    for ((suite, rule, neighbors, targets), runs) in plans.iter().zip(&results) {
        let count = suite.cases.len();
        let mut changed = runs[1..].iter();
        let mut rows = Vec::new();
        for target in targets {
            let c = &target.comparison;
            let line = new.sources[&c.module][..c.left.start as usize]
                .matches('\n')
                .count()
                + 1;
            let file = format!("src/{}.{EXT}", c.module);
            let mut caught = json!({});
            for variant in &target.variants {
                let answers = changed.next().ok_or_else(incomplete)?;
                let differs = |i: &usize| answers[*i] != runs[0][*i];
                if let Some(i) = (0..count).find(differs) {
                    caught[variant.name] = json!(suite.cases[i].name);
                    continue;
                }
                let missing = (count..answers.len()).find(differs).map(|i| {
                    let case = &neighbors[i - count];
                    json!({"like":case.name,"actor":case.actor,"author":case.author,
                        "given":case.given,"rule_returns":runs[0][i]["value"]})
                });
                let advice = match &missing {
                    Some(case) => format!(
                        "Add the action of \"{}\" under actor {} and decide its outcome from the request.",
                        case["like"].as_str().unwrap(),
                        case["actor"]
                    ),
                    None => "No supplied case changes its answer under a different actor. Add a case where only this comparison decides, or delete the comparison if none exists.".into(),
                };
                first.get_or_insert_with(|| {
                    Diagnostic::at(
                        "K007",
                        &c.module,
                        c.left.start,
                        format!(
                            "No case of {} notices when {} {}. {advice}",
                            rule.operation, target.text, variant.meaning
                        ),
                    )
                });
                survivors.push(json!({"operation":rule.operation,"file":file,"line":line,
                    "comparison":target.text,"variant":variant.name,"missing_case":missing}));
            }
            rows.push(json!({"file":file,"line":line,"comparison":target.text,"caught_by":caught}));
        }
        reports.push(json!({"operation":rule.operation,"cases":count,"comparisons":rows}));
    }
    if let Some(error) = first {
        return fail(error, "surviving", survivors);
    }
    println!(
        "{}",
        json!({"ok":true,"scope":"supplied_cases","cases_sha256":digest,"current_base":new.base,
            "baseline_base":old.as_ref().map(|o| &o.base),
            "grants":if old.is_some() {"same_as_baseline"} else {"none_declared"},
            "operations":reports,"limit":LIMIT})
    );
    Ok(())
}
