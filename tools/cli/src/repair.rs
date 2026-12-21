//! Preview prechecked repairs for a failing project and apply exactly one.
//! Edits come from checker evidence, never from message text. The Kit applies
//! each one in memory and checks the project again before giving it an identifier.
//! A repair spells a name, groups an expression or lists a module's own import or
//! export. Comparisons, connectives, negations, literals, calls and grants stay
//! with the author.
use crate::{
    Diagnostic, compose, infra,
    operation::Sources,
    project, runtime,
    suggestions::{self, Edit},
    teach,
};
use aiv_core::{
    error::misspells,
    parse::{Token, lexer::make_equation_tokenizer},
    type_::{
        error::{Error, UnknownTypeHint},
        printer::{Names, Printer},
    },
};
use serde::Deserialize;
use serde_json::{Value, json};
use src_span::SrcSpan;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
};

// shortcut: names are tried one by one. Batch them if a check stops taking milliseconds.
const MAX_OPTIONS: usize = 128;
const MAX_NAMES: usize = 8;

/// `aivk check` reports the first type error. Keep the evidence behind all of them.
#[derive(Debug)]
pub struct Typing {
    pub evidence: Option<Evidence>,
    pub others: Vec<Diagnostic>,
}

/// What the type checker knew at a failing location.
#[derive(Debug)]
pub enum Evidence {
    Contract(Value),
    Unknown {
        name: String,
        span: SrcSpan,
        /// Module that should provide the name.
        module: Option<String>,
        /// The name qualifies another one, as in `name.field`.
        qualifier: bool,
        options: Vec<String>,
    },
}

pub fn evidence(error: &Error, names: &Names) -> Option<Evidence> {
    let unknown = |name: &str, span: &SrcSpan, module: Option<&str>, options: Vec<String>| {
        Evidence::Unknown {
            name: name.into(),
            span: *span,
            module: module.map(Into::into),
            qualifier: false,
            options,
        }
    };
    let list = |names: &[_]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    Some(match error {
        Error::CouldNotUnify {
            expected, given, ..
        } => {
            let mut printer = Printer::new(names);
            Evidence::Contract(json!({
                "type":printer.print_type(expected), "given":printer.print_type(given)
            }))
        }
        Error::IncorrectArity {
            expected, given, ..
        } => Evidence::Contract(json!({"arguments":expected, "given":given})),
        Error::InexhaustiveCaseExpression { missing, .. } => {
            Evidence::Contract(json!({"missing":list(missing)}))
        }
        Error::UnknownVariable {
            location,
            name,
            variables,
            possible_modules,
            ..
        } => {
            let mut options = list(variables);
            options.extend(
                possible_modules
                    .iter()
                    .map(|path| format!("{}.{name}", last(path))),
            );
            unknown(name, location, None, options)
        }
        Error::UnknownModule { location, name, .. } => Evidence::Unknown {
            name: name.to_string(),
            span: *location,
            module: None,
            qualifier: true,
            options: Vec::new(),
        },
        Error::UnknownModuleValue {
            location,
            name,
            module_name,
            value_constructors: options,
            ..
        }
        | Error::UnknownModuleType {
            location,
            name,
            module_name,
            type_constructors: options,
            ..
        } => unknown(name, location, Some(module_name), list(options)),
        Error::PrivateValueUse {
            location,
            name,
            module_name,
        } => unknown(name, location, Some(module_name), Vec::new()),
        Error::UnknownType {
            location,
            name,
            hint: UnknownTypeHint::AlternativeTypes(options),
            ..
        } => unknown(name, location, None, list(options)),
        Error::UnknownRecordField {
            location,
            label,
            fields,
            ..
        } => unknown(label, location, None, list(fields)),
        Error::UnknownLabels {
            unknown: labels,
            valid,
            supplied,
        } if labels.len() == 1 => {
            let free: Vec<_> = valid
                .iter()
                .filter(|label| !supplied.contains(label))
                .cloned()
                .collect();
            unknown(&labels[0].0, &labels[0].1, None, list(&free))
        }
        _ => return None,
    })
}

fn known(d: &Diagnostic) -> Option<&Evidence> {
    d.typing.as_ref()?.evidence.as_ref()
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[derive(Clone)]
struct Project {
    config: String,
    sources: Sources,
    inputs: infra::Inputs,
    base: String,
}

impl Project {
    fn load(root: &Path) -> Result<Self, Diagnostic> {
        let (config, sources, inputs, base) = compose::read(root, false)?;
        Ok(Self {
            config,
            sources,
            inputs,
            base,
        })
    }

    /// Every failure `aivk check` can see. It stops at the first failing module.
    fn failures(&self) -> Vec<Diagnostic> {
        let checked = project::check_config(&self.config, &mut self.sources.clone())
            .and_then(|app| infra::compile(&self.inputs, &app));
        let Err(mut first) = checked else {
            return Vec::new();
        };
        let mut rest = first
            .typing
            .as_mut()
            .map_or_else(Vec::new, |typing| std::mem::take(&mut typing.others));
        rest.insert(0, first);
        rest
    }

    fn text(&mut self, edit: &Edit) -> &mut String {
        match &edit.module {
            Some(name) => self.sources.get_mut(name).expect("diagnosed module"),
            None => &mut self.config,
        }
    }

    fn edited(&self, edits: &[Edit]) -> Self {
        let mut next = self.clone();
        for edit in edits {
            edit.apply(next.text(edit));
        }
        next
    }

    /// Modules this project could import, without the ones that need an owner's choice.
    fn importable(&self) -> BTreeSet<String> {
        let own = aiv_transition::manifest(&self.config)
            .map(|m| m.modules.into_keys().collect::<Vec<_>>())
            .unwrap_or_default();
        runtime::BUILTINS
            .iter()
            .map(|(name, _)| *name)
            .chain(["aiv/dict", "aiv/flow"])
            .filter(|name| !name.starts_with("aiv/external/"))
            .map(String::from)
            .chain(own)
            .collect()
    }

    /// Lowercase names in one module, enough to cover every local binding.
    fn names(&self, module: &str) -> BTreeSet<String> {
        let Some(source) = self.sources.get(module) else {
            return BTreeSet::new();
        };
        make_equation_tokenizer(source)
            .filter_map(|token| match token {
                Ok((_, Token::Name { name }, _)) => Some(name.to_string()),
                _ => None,
            })
            .collect()
    }
}

#[derive(Deserialize)]
struct Lists {
    imports: Option<toml::Spanned<Vec<toml::Spanned<String>>>>,
    exports: Option<toml::Spanned<Vec<toml::Spanned<String>>>>,
}

#[derive(Deserialize)]
struct Spans {
    modules: BTreeMap<String, toml::Spanned<Lists>>,
}

/// Add one string to `modules.MODULE.LIST`. Reparse to prove that nothing else changed.
fn declare(config: &str, module: &str, list: &str, value: &str) -> Option<Edit> {
    let spans: Spans = toml::from_str(config).ok()?;
    let table = spans.modules.get(module)?;
    let array = match list {
        "imports" => &table.get_ref().imports,
        _ => &table.get_ref().exports,
    };
    let listed = |item: &toml::Spanned<String>| item.get_ref() == value;
    if array
        .as_ref()
        .is_some_and(|array| array.get_ref().iter().any(listed))
    {
        return None;
    }
    let (start, to) = match array {
        Some(array) => match array.get_ref().last() {
            Some(item) => (item.span().end, format!(", \"{value}\"")),
            None => (array.span().start + 1, format!("\"{value}\"")),
        },
        None => {
            let end = table.span().end;
            match config.get(end..)?.find('\n') {
                Some(line) => (end + line + 1, format!("{list} = [\"{value}\"]\n")),
                None => (config.len(), format!("\n{list} = [\"{value}\"]\n")),
            }
        }
    };
    let edit = Edit {
        module: None,
        start,
        from: String::new(),
        to,
    };
    let mut expected: toml::Table = config.parse().ok()?;
    expected
        .get_mut("modules")?
        .get_mut(module)?
        .as_table_mut()?
        .entry(list)
        .or_insert_with(|| toml::Value::Array(Vec::new()))
        .as_array_mut()?
        .push(value.into());
    let mut next = config.to_owned();
    edit.apply(&mut next);
    (next.parse::<toml::Table>().ok()? == expected).then_some(edit)
}

/// The outcome of one edit that resolved its own diagnostic.
struct Trial {
    edits: Vec<Edit>,
    /// New failures in the diagnosed or edited module, or in the project itself.
    exposed: Vec<Diagnostic>,
    /// No new type error anywhere, including modules hidden by the first failure.
    typed: bool,
    remaining: Vec<String>,
}

fn place(d: &Diagnostic, project: &Project) -> String {
    match project.sources.get(&d.module) {
        Some(source) => {
            let (line, column) = d.position(source);
            format!("{} src/{}.{}:{line}:{column}", d.code, d.module, crate::EXT)
        }
        None => d.code.clone(),
    }
}

fn attempt(
    project: &Project,
    before: &[Diagnostic],
    own: usize,
    target: &str,
    edits: Vec<Edit>,
) -> Option<Trial> {
    let next = project.edited(&edits);
    let moved = |d: &Diagnostic| {
        let mut at = d.offset as usize;
        for edit in &edits {
            if edit.module.as_ref() == Some(&d.module) && edit.start < at {
                at = (at + edit.to.len()).saturating_sub(edit.from.len());
            }
        }
        (d.code.clone(), d.module.clone(), at)
    };
    let key = |d: &Diagnostic| (d.code.clone(), d.module.clone(), d.offset as usize);
    let after = next.failures();
    let resolved = moved(&before[own]);
    if after.iter().any(|d| key(d) == resolved) {
        return None;
    }
    let known: BTreeSet<_> = before.iter().map(moved).collect();
    let remaining = after.iter().map(|d| place(d, &next)).collect();
    let fresh: Vec<_> = after
        .into_iter()
        .filter(|d| !known.contains(&key(d)))
        .collect();
    let typed = fresh.iter().all(|d| d.code != "T001");
    let exposed = fresh
        .into_iter()
        .filter(|d| [before[own].module.as_str(), target, ""].contains(&d.module.as_str()))
        .collect();
    Some(Trial {
        edits,
        exposed,
        typed,
        remaining,
    })
}

enum Action {
    Repair { class: &'static str, trial: Trial },
    Decide(String),
}

fn exposes(edit: &str, d: &Diagnostic) -> Action {
    Action::Decide(format!(
        "{edit} would then fail with {} · {}",
        d.code,
        d.message.lines().next().unwrap_or_default()
    ))
}

/// Module lists that could resolve this diagnostic by naming one more entry.
fn declarations(project: &Project, d: &Diagnostic) -> Vec<(String, &'static str, String)> {
    let importable = project.importable();
    let imports = |module: &str, accept: &dyn Fn(&str) -> bool| {
        importable
            .iter()
            .filter(|path| path.as_str() != module && accept(path))
            .map(|path| (module.to_owned(), "imports", path.clone()))
            .collect::<Vec<_>>()
    };
    match (d.code.as_str(), known(d)) {
        // Input contracts report the project instead of a module.
        ("A002", _) if d.module.is_empty() => project
            .sources
            .keys()
            .flat_map(|module| imports(module, &|_| true))
            .collect(),
        ("A002", _) => imports(&d.module, &|_| true),
        ("A009", _) => vec![(d.module.clone(), "exports", "main".into())],
        ("A006", _) => project
            .sources
            .get(&d.module)
            .map_or_else(Vec::new, |source| {
                let at = d.offset as usize;
                let name: String = source[source.floor_char_boundary(at)..]
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                vec![(d.module.clone(), "exports", name)]
            }),
        (
            _,
            Some(Evidence::Unknown {
                name,
                module: Some(owner),
                ..
            }),
        ) => vec![(owner.clone(), "exports", name.clone())],
        (
            _,
            Some(Evidence::Unknown {
                name,
                qualifier: true,
                ..
            }),
        ) => imports(&d.module, &|path| last(path) == name),
        _ => Vec::new(),
    }
}

/// Decide the contract and the next action for one reported failure.
fn plan(project: &Project, before: &[Diagnostic], own: usize) -> (Value, Action) {
    let d = &before[own];
    let rule = || {
        let card = teach::repair(&d.code).unwrap_or_default();
        json!({"rule":card.split_once('\n').map_or("", |(_, rule)| rule.trim())})
    };
    if d.grouping {
        let (mut next, mut edits, mut error) = (project.clone(), Vec::new(), None);
        while edits.len() < 2 * suggestions::MAX_GROUPS {
            let current = error.as_ref().unwrap_or(d);
            let Some(pair) = next
                .sources
                .get(&d.module)
                .filter(|_| current.module == d.module)
                .and_then(|source| suggestions::group(current, source))
            else {
                break;
            };
            next = next.edited(&pair);
            edits.extend(pair);
            let Some(found) = next.failures().into_iter().next() else {
                break;
            };
            error = Some(found);
        }
        if !edits.is_empty()
            && let Some(trial) = attempt(project, before, own, &d.module, edits)
        {
            return (
                rule(),
                match trial.exposed.first() {
                    Some(next) => exposes("Grouping with braces", next),
                    None => Action::Repair {
                        class: "grouping",
                        trial,
                    },
                },
            );
        }
        return (rule(), decide(d));
    }

    let mut listed: Vec<_> = declarations(project, d)
        .into_iter()
        .filter_map(|(module, list, value)| {
            let edit = declare(&project.config, &module, list, &value)?;
            let trial = attempt(project, before, own, &module, vec![edit])?;
            Some((module, list, value, trial))
        })
        .collect();
    if listed.len() == 1 {
        let (module, list, value, trial) = listed.remove(0);
        let contract = json!({"manifest":format!("modules.{module}.{list}"), "value":value});
        let action = match trial.exposed.first() {
            Some(next) => exposes(&format!("Listing {value}"), next),
            None => Action::Repair {
                class: if list == "imports" {
                    "import"
                } else {
                    "export"
                },
                trial,
            },
        };
        return (contract, action);
    }

    match known(d) {
        Some(Evidence::Contract(value)) => (value.clone(), decide(d)),
        Some(Evidence::Unknown {
            name,
            span,
            qualifier,
            options,
            ..
        }) => spell(project, before, own, name, *span, *qualifier, options),
        None => (rule(), decide(d)),
    }
}

fn decide(d: &Diagnostic) -> Action {
    Action::Decide(match d.code.as_str() {
        "E301" | "A010" | "A008" => "Grants and call restrictions are the owner's decision.".into(),
        _ => {
            "No mechanical repair. Edit the source against this contract and preview again.".into()
        }
    })
}

/// Replace an unknown name only when the types leave a single choice.
fn spell(
    project: &Project,
    before: &[Diagnostic],
    own: usize,
    name: &str,
    span: SrcSpan,
    qualifier: bool,
    options: &[String],
) -> (Value, Action) {
    let d = &before[own];
    let mut options: BTreeSet<_> = options.iter().cloned().collect();
    if qualifier {
        options.extend(project.names(&d.module));
        options.extend(
            project
                .importable()
                .iter()
                .map(|path| last(path).to_owned()),
        );
    }
    // A lowercase name in a pattern would bind instead of matching a constructor.
    let upper = |text: &str| text.starts_with(|c: char| c.is_uppercase());
    let member = |option: &str| option.rsplit('.').next().unwrap_or(option).to_owned();
    options.retain(|option| option != name && upper(&member(option)) == upper(name));
    // The span can also cover an access dot or the value of a labelled argument.
    let start = project
        .sources
        .get(&d.module)
        .and_then(|source| source.get(span.start as usize..span.end as usize))
        .and_then(|text| match () {
            _ if text.ends_with(name) => Some(span.end as usize - name.len()),
            _ if text.starts_with(name) => Some(span.start as usize),
            _ => None,
        });
    let Some(start) = start.filter(|_| options.len() <= MAX_OPTIONS) else {
        return (json!({"names":[]}), decide(d));
    };
    let mut typed: Vec<_> = options
        .into_iter()
        .filter_map(|option| {
            let edit = Edit {
                module: Some(d.module.clone()),
                start,
                from: name.into(),
                to: option.clone(),
            };
            let trial = attempt(project, before, own, &d.module, vec![edit])?;
            let fits = trial
                .exposed
                .iter()
                .all(|e| e.code != "T001" || e.module != d.module);
            fits.then_some((option, trial))
        })
        .collect();
    // A dependent module can settle what this module leaves open.
    if typed.len() > 1 && typed.iter().filter(|(_, trial)| trial.typed).count() == 1 {
        typed.retain(|(_, trial)| trial.typed);
    }
    typed.sort_by_key(|(option, _)| !misspells(name, &member(option)));
    let names: Vec<_> = typed.iter().take(MAX_NAMES).map(|(name, _)| name).collect();
    let contract = json!({"names":names});
    let count = typed.len();
    let Some((option, trial)) = typed.into_iter().next() else {
        return (
            contract,
            Action::Decide(format!("No known name has the type required of {name}.")),
        );
    };
    let action = if count > 1 {
        Action::Decide(format!(
            "{count} names have the required type. The types cannot choose."
        ))
    } else if matches!(option.as_str(), "True" | "False") {
        Action::Decide("A Boolean literal is a product decision.".into())
    } else if !misspells(name, &member(&option)) {
        Action::Decide(format!(
            "Only {option} has the required type, but {name} is not a misspelling of it. Define {name} or confirm the intent."
        ))
    } else if let Some(next) = trial.exposed.first() {
        exposes(&option, next)
    } else {
        Action::Repair {
            class: "name",
            trial,
        }
    };
    (contract, action)
}

type Repairs = BTreeMap<String, Vec<Edit>>;

fn preview(project: &Project) -> (Vec<Value>, Repairs) {
    let before = project.failures();
    let mut repairs = Repairs::new();
    let report = (0..before.len())
        .map(|own| {
            let d = &before[own];
            let (contract, action) = plan(project, &before, own);
            let action = match action {
                Action::Decide(reason) => json!({"action":"decide", "reason":reason}),
                Action::Repair { class, trial } => {
                    let edits: Vec<_> = trial.edits.iter().map(Edit::json).collect();
                    let id = runtime::shape_id(&format!("{}{}", project.base, json!(edits)))[..12]
                        .to_owned();
                    repairs.insert(id.clone(), trial.edits);
                    json!({"action":"repair", "id":id, "class":class, "edits":edits,
                        "remaining":trial.remaining})
                }
            };
            let source = project.sources.get(&d.module);
            let at = source.map(|source| d.position(source));
            json!({"code":d.code, "file":source.map(|_| format!("src/{}.{}", d.module, crate::EXT)),
                "line":at.map(|at| at.0), "column":at.map(|at| at.1), "message":d.message,
                "expected":contract, "actions":[action]})
        })
        .collect();
    (report, repairs)
}

/// Replace one file through a sibling of `src`, so an interrupted write leaves the original.
fn write(root: &Path, edit: &Edit, text: &str) -> Result<(), Diagnostic> {
    let path = root.join(edit.file());
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    file.write_all(text.as_bytes())?;
    file.as_file()
        .set_permissions(fs::metadata(&path)?.permissions())?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn stale() -> Diagnostic {
    Diagnostic::project(
        "F001",
        "The source, contract or Kit changed after the preview. Nothing was written. Preview again.",
    )
}

/// Print the current failures. With a base and an identifier, first write that one repair.
pub fn run(root: &Path, selected: Option<(&str, &str)>) -> Result<(), Diagnostic> {
    let mut project = Project::load(root)?;
    if let Some((base, id)) = selected {
        if base != project.base {
            return Err(stale());
        }
        let edits = preview(&project).1.remove(id).ok_or_else(|| {
            Diagnostic::project(
                "F002",
                "Unknown repair for this preview. Nothing was written. Use an id printed with this base.",
            )
        })?;
        // The search takes time. Do not overwrite an edit made meanwhile.
        if Project::load(root)?.base != project.base {
            return Err(stale());
        }
        let mut next = project.edited(&edits);
        write(root, &edits[0], next.text(&edits[0]))?;
        project = Project::load(root)?;
    }
    let (diagnostics, _) = preview(&project);
    let mut report = json!({"ok":true, "checked":diagnostics.is_empty(), "base":project.base,
        "offsets":"utf8_bytes", "diagnostics":diagnostics});
    if let Some((_, id)) = selected {
        report["applied"] = json!(id);
    }
    println!("{report}");
    Ok(())
}
