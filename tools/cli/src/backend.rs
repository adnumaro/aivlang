//! Aiv core integration. Separate analysis from code emission
//! so Aiv can verify the typed tree before generating code.
use crate::{
    Diagnostic,
    effects::is_constructor,
    equations::{annotations, names, owned},
};
use aiv_core::{
    Error,
    analyse::{ModuleAnalyzerConstructor, TargetSupport},
    ast::{Statement, TypedExpr, TypedFunction, TypedModule, UntypedModule},
    build::{Origin, Outcome, Target},
    config::PackageConfig,
    error::FailedModule,
    type_::{Conversion, Conversions, PRELUDE_MODULE_NAME, build_prelude, error::Error as TypeError, printer::Names},
    uid::UniqueIdGenerator,
    warning::{TypeWarningEmitter, WarningEmitter},
};
use aiv_transition::show::Message;
use camino::{Utf8Path, Utf8PathBuf};
use erlang_generation::{ErlangModuleName, ErlangSourceBuilder};
use src_span::LineNumbers;
use std::collections::{BTreeMap, HashMap, HashSet};

fn path(name: &str) -> Utf8PathBuf {
    format!("src/{name}.{}", crate::EXT).into()
}

fn report(name: &str, source: &str, names: &Names, error: TypeError) -> Diagnostic {
    let failed = FailedModule {
        names: Box::new(names.clone()),
        path: path(name),
        src: source.into(),
        errors: vec![error].try_into().expect("one error"),
    };
    diagnostic(
        "T001",
        name,
        Error::Type {
            skipped_modules: Vec::new(),
            failed_modules: HashMap::from([(name.into(), failed)]),
        },
    )
}

// Preserve Gleam's diagnostic text and byte offset.
// The CLI computes the line and column in the original source.
fn diagnostic(code: &'static str, name: &str, error: Error) -> Diagnostic {
    let Some(detail) = error.to_diagnostics().into_iter().next() else {
        return Diagnostic::at(code, name, 0, Message::compiler(&error.to_string()));
    };
    let mut parts = vec![detail.title];
    let mut offset = 0;
    if let Some(location) = detail.location {
        offset = location.label.span.start;
        parts.extend(location.label.text);
    }
    if !detail.text.is_empty() {
        parts.push(detail.text);
    }
    parts.extend(detail.hint);
    Diagnostic::at(code, name, offset, Message::compiler(&parts.join("\n")))
}

pub fn parse(name: &str, source: &str) -> Result<UntypedModule, Diagnostic> {
    let result = aiv_core::parse::parse_module(path(name), source, &WarningEmitter::null());
    finish_parse(name, source, result)
}

pub fn parse_aiv(name: &str, source: &str) -> Result<UntypedModule, Diagnostic> {
    let result = aiv_core::parse::parse_aiv_module(path(name), source, &WarningEmitter::null());
    finish_parse(name, source, result)
}

pub(crate) fn finish_parse(
    name: &str,
    source: &str,
    result: Result<aiv_core::parse::Parsed, aiv_core::parse::error::ParseError>,
) -> Result<UntypedModule, Diagnostic> {
    let mut parsed = result.map_err(|error| {
        use aiv_core::parse::error::ParseErrorType;
        let tokens = match &error.error {
            ParseErrorType::UnexpectedToken { expected, .. } if !expected.is_empty() => {
                Some(serde_json::json!({"tokens":expected}))
            }
            _ => None,
        };
        let report = diagnostic(
            "P001",
            name,
            Error::Parse {
                path: path(name),
                src: source.into(),
                error: Box::new(error),
            },
        );
        match tokens {
            Some(tokens) => report.expects(tokens),
            None => report,
        }
    })?;
    parsed.module.name = name.into();
    Ok(parsed.module)
}

/// The typed modules, and the annotations that their equations do without.
pub(crate) type Inferred = (BTreeMap<String, TypedModule>, Vec<annotations::Needless>);

/// An atom of Erlang has at most 255 characters. The compiler writes `_` before each capital
/// letter of an alternative, and a number after the name of a variable.
const LONGEST: usize = 240;

fn size(word: &str) -> usize {
    word.len() + word.bytes().skip(1).filter(u8::is_ascii_uppercase).count()
}

/// The first name that would not fit in an atom, and where it is. A field of a JSON value,
/// as in `order@seats`, is a string.
fn too_long(source: &str) -> Option<(usize, &str)> {
    let bytes = source.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let letter = |at: usize| {
            let byte = bytes.get(at);
            byte.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
        };
        if bytes[at] == b'"' {
            at += 1;
            while at < bytes.len() && bytes[at] != b'"' {
                at += if bytes[at] == b'\\' { 2 } else { 1 };
            }
            at += 1;
        } else if letter(at) {
            while letter(at) {
                at += 1;
            }
            let word = &source[start..at];
            let field = start > 0 && bytes[start - 1] == b'@';
            if size(word) > LONGEST && !field && !bytes[start].is_ascii_digit() {
                return Some((start, word));
            }
        } else {
            at += 1;
        }
    }
    None
}

/// `bare` selects Aiv: names without a module and declarations without ().
pub(crate) fn infer(
    order: &[String],
    parsed: BTreeMap<String, UntypedModule>,
    sources: &BTreeMap<String, String>,
    target: Target,
    bare: Option<&names::Bare>,
    conversions: &[Conversion],
) -> Result<Inferred, Diagnostic> {
    if conversions.is_empty() {
        return analyse(order, parsed, sources, target, bare, None);
    }
    let mut own = Conversions {
        all: conversions.to_vec(),
        ..Conversions::default()
    };
    // A parameter that only goes where parts go is a text, until a caller gives it a part.
    // Then everything is inferred again, so the order of the callers decides nothing. A part
    // that goes down through many functions asks for one more analysis and not for one each.
    loop {
        let found = analyse(order, parsed.clone(), sources, target, bare, Some(&own));
        let wanted = own.wanted();
        if wanted.is_subset(&own.listed) {
            return found;
        }
        own = Conversions {
            all: own.all,
            listed: &own.listed | &wanted,
            ..Conversions::default()
        };
    }
}

fn analyse(
    order: &[String],
    mut parsed: BTreeMap<String, UntypedModule>,
    sources: &BTreeMap<String, String>,
    target: Target,
    bare: Option<&names::Bare>,
    conversions: Option<&Conversions>,
) -> Result<Inferred, Diagnostic> {
    // Types across modules must share the same ID space.
    let ids = UniqueIdGenerator::new();
    let mut imports = imbl::HashMap::new();
    let _ = imports.insert(PRELUDE_MODULE_NAME.into(), build_prelude(&ids));
    let config = PackageConfig {
        name: "application".into(),
        ..PackageConfig::default()
    };
    let mut modules = BTreeMap::new();
    let mut needless = Vec::new();
    for name in order {
        let ast = parsed.remove(name).ok_or_else(|| {
            Diagnostic::at(
                "T002",
                name,
                0,
                "Missing or duplicate module in analysis order",
            )
        })?;
        let source = sources
            .get(name)
            .ok_or_else(|| Diagnostic::at("T002", name, 0, "Missing module source"))?;
        let own = name == crate::base::MODULE || !name.starts_with("aiv/");
        let aiv = bare.is_some() && own;
        if let Some((offset, word)) = too_long(source).filter(|_| aiv) {
            let size = size(word);
            let start = &word[..24];
            let why = format!(
                "The name that starts with {start} takes {size} characters in Erlang, and a name can take at most {LONGEST}. Choose a shorter one."
            );
            return Err(Diagnostic::at("T001", name, offset as u32, why));
        }
        let analyse = |ast, probes| {
            let analyzer = ModuleAnalyzerConstructor::<()> {
                target,
                ids: &ids,
                origin: Origin::Src,
                importable_modules: &imports,
                warnings: &TypeWarningEmitter::null(),
                direct_dependencies: &HashMap::new(),
                dev_dependencies: &HashSet::new(),
                target_support: TargetSupport::Enforced,
                package_config: &config,
            };
            let lines = LineNumbers::new(source);
            let conversions = conversions.filter(|_| aiv);
            analyzer.infer_module_with_probes(ast, lines, path(name), aiv, conversions, probes)
        };
        let written = aiv.then(|| ast.clone());
        // What each equation is without one of its annotations is inferred with the module.
        let (probes, places) = written.as_ref().map(annotations::probes).unwrap_or_default();
        let (outcome, probed) = analyse(ast, probes);
        if let (Some(written), Outcome::Ok(module)) = (&written, &outcome) {
            let again = |ast| match analyse(ast, vec![]).0 {
                Outcome::Ok(module) => Some((module, false)),
                Outcome::PartialFailure(module, _) => Some((module, true)),
                Outcome::TotalFailure(_) => None,
            };
            let places = annotations::redundant(written, module, &places, &probed, again);
            needless.extend(annotations::needless(name, source, written, &places));
        }
        let bare = bare.and_then(|bare| bare.get(name));
        let (mut names, errors) = match outcome {
            Outcome::Ok(mut module) => {
                if let Some(bare) = bare {
                    names::print(&mut module.names, bare);
                }
                let _ = imports.insert(module.name.clone(), module.type_info.clone());
                modules.insert(name.clone(), module);
                continue;
            }
            Outcome::PartialFailure(module, errors) => (module.names, errors),
            Outcome::TotalFailure(errors) => (Default::default(), errors),
        };
        if let Some(bare) = bare {
            names::print(&mut names, bare);
        }
        // Report the first error and keep the rest of this module for `aivk repair`.
        let acts = |module: &str, equation: &str| {
            let header = format!("{equation}!");
            let mut lines = sources.get(module).into_iter().flat_map(|s| s.lines());
            lines.any(|line| line.starts_with(&header))
        };
        let mut found = errors.into_iter().map(|mut error| {
            if let Some(bare) = bare {
                names::respell_patterns(&mut error, bare);
            }
            let owned = written
                .as_ref()
                .and_then(|ast| owned::explain(&error, ast, &modules, acts));
            if let Some((code, message)) = owned {
                let at = report(name, source, &names, error).offset;
                return Diagnostic::at(code, name, at, message);
            }
            let cause = crate::repair::Cause {
                evidence: crate::repair::evidence(&error, &names, bare),
                span: match &error {
                    TypeError::CouldNotUnify { location, .. } => Some(*location),
                    _ => None,
                },
                others: Vec::new(),
            };
            let mut report = report(name, source, &names, error);
            report.cause = Some(Box::new(cause));
            report
        });
        let mut first = found.next().expect("a failed module has an error");
        let others = found.collect();
        if let Some(cause) = &mut first.cause {
            cause.others = others;
        }
        return Err(first);
    }
    if let Some(name) = parsed.keys().next() {
        return Err(Diagnostic::at("T002", name, 0, "Module was not analyzed"));
    }
    Ok((modules, needless))
}

/// Application modules occupy a namespace distinct from OTP and compiler-owned
/// aiv@ modules. Double separators cannot occur in a valid source path.
pub fn beam_name(logical: &str) -> String {
    let path = logical.replace('/', "@");
    if logical.starts_with("aiv/") {
        path
    } else if path.len() + "aivapp@@.beam".len() > 255 {
        format!("aivapp@@@{}", crate::runtime::shape_id(logical))
    } else {
        format!("aivapp@@{path}")
    }
}

pub fn generate(module: &TypedModule, effects: &crate::Effects) -> String {
    generate_with_features(module, effects, false).0
}

/// The same program, whose pages say where the source builds each part. The names go to
/// those who ask for a value of the program, also if no other module can.
pub(crate) fn generate_placed(
    module: &TypedModule,
    effects: &crate::Effects,
    values: &[String],
) -> String {
    let code = generate_with_features(module, effects, true).0;
    let names = values.iter().map(|name| format!("{name}/0")).collect::<Vec<_>>();
    let (head, body) = code.split_once(".\n").expect("the name of the module");
    format!("{head}.\n-export([{}]).\n{body}", names.join(", "))
}

/// The definitions without parameters and without effects, which a program computes at
/// most once. Aiv's own modules have no entry in the effects.
fn pure<'a>(
    module: &'a TypedModule,
    effects: &crate::Effects,
) -> impl Iterator<Item = (&'a str, &'a TypedFunction)> {
    module.definitions.functions.iter().filter_map(|f| {
        let (_, name) = f.name.as_ref()?;
        let row = effects.get(&format!("{}.{name}", module.name))?;
        (row.is_empty() && f.arguments.is_empty()).then_some((name.as_str(), f))
    })
}

/// Those that the other targets have to keep. They build a list or a record again at each
/// use, also one that is written out. Only a single number or string is ready there.
#[cfg(any(feature = "javascript", feature = "native"))]
pub(crate) fn values(module: &TypedModule, effects: &crate::Effects) -> HashSet<String> {
    use TypedExpr::{Float, Int, String};
    let kept = pure(module, effects).filter(|(_, f)| {
        !matches!(
            f.body.as_slice(),
            [Statement::Expression(
                Int { .. } | Float { .. } | String { .. }
            )]
        )
    });
    kept.map(|(name, _)| name.to_owned()).collect()
}

/// Those that a program for the Erlang virtual machine has to keep. The others are literals.
fn kept(module: &TypedModule, effects: &crate::Effects) -> HashSet<String> {
    let kept = pure(module, effects).filter(
        |(_, f)| !matches!(f.body.as_slice(), [Statement::Expression(e)] if written_out(e)),
    );
    kept.map(|(name, _)| name.to_owned()).collect()
}

/// Whether a value names no definition and calls nothing. The Erlang compiler makes a
/// literal of each of these forms.
fn written_out(e: &TypedExpr) -> bool {
    match e {
        TypedExpr::Int { .. } | TypedExpr::Float { .. } | TypedExpr::String { .. } => true,
        TypedExpr::Var { .. } | TypedExpr::ModuleSelect { .. } => is_constructor(e),
        TypedExpr::Call { fun, arguments, .. } => {
            is_constructor(fun) && arguments.iter().all(|a| written_out(&a.value))
        }
        TypedExpr::Tuple { elements, .. } => elements.iter().all(written_out),
        TypedExpr::List { elements, tail, .. } => {
            elements.iter().chain(tail.as_deref()).all(written_out)
        }
        TypedExpr::BinOp { left, right, .. } => written_out(left) && written_out(right),
        TypedExpr::NegateInt { value, .. } | TypedExpr::NegateBool { value, .. } => {
            written_out(value)
        }
        TypedExpr::Block { statements, .. } => {
            matches!(statements.as_slice(), [Statement::Expression(e)] if written_out(e))
        }
        _ => false,
    }
}

pub fn generate_with_features(
    module: &TypedModule,
    effects: &crate::Effects,
    placed: bool,
) -> (String, aiv_core::erlang::EmissionFeatures) {
    let own = |name: &str| ErlangModuleName::new(&beam_name(name));
    generate_as(module, effects, placed, own)
}

/// The same code when a host gives its modules other names.
pub(crate) fn generate_as(
    module: &TypedModule,
    effects: &crate::Effects,
    placed: bool,
    name: fn(&str) -> ErlangModuleName,
) -> (String, aiv_core::erlang::EmissionFeatures) {
    let module = &*crate::loops::direct(module);
    aiv_core::erlang::module_with_features(
        ErlangSourceBuilder::default(),
        module,
        &module.type_info.line_numbers,
        Utf8Path::new(""),
        name,
        &kept(module, effects),
        placed,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_types_and_erlang_names_survive_inference() {
        let names = ["domain/item".to_string(), "app".to_string()];
        let sources = BTreeMap::from([
            (names[0].clone(), "pub type Item { Item(Int) }".to_string()),
            (
                names[1].clone(),
                "import domain/item\npub fn main() -> item.Item { item.Item(42) }".to_string(),
            ),
        ]);
        let parsed = sources
            .iter()
            .map(|(name, code)| (name.clone(), parse(name, code).unwrap()))
            .collect();
        let (modules, _) = infer(&names, parsed, &sources, Target::Erlang, None, &[]).unwrap();
        assert!(
            generate(&modules["domain/item"], &Default::default())
                .contains("-module(aivapp@@domain@item).")
        );
        assert!(generate(&modules["app"], &Default::default()).contains("-export([main/0])."));
        assert!(
            generate(&modules["app"], &Default::default()).contains("aivapp@@domain@item:item()")
        );
    }

    /// The Erlang generator finds a variable by its place, so a pass that writes code of its
    /// own must give each one another place.
    #[test]
    #[should_panic(expected = "the variables first and second of app.main have one place")]
    fn two_variables_at_one_place_stop_the_generator() {
        let name = "app".to_string();
        let code = "pub fn main(first, second) { first <> second }".to_string();
        let parsed = BTreeMap::from([(name.clone(), parse(&name, &code).unwrap())]);
        let sources = BTreeMap::from([(name.clone(), code)]);
        let (mut modules, _) = infer(&[name], parsed, &sources, Target::Erlang, None, &[]).unwrap();
        let main = &mut modules.get_mut("app").unwrap().definitions.functions[0];
        for argument in &mut main.arguments {
            if let aiv_core::ast::ArgNames::Named { location, .. } = &mut argument.names {
                *location = Default::default();
            }
        }
        generate(&modules["app"], &Default::default());
    }

    #[test]
    fn type_error_points_to_the_value_in_original_bytes() {
        let name = "app".to_string();
        let code = "// byte offset →\npub fn main() -> String { 27 }";
        let parsed = BTreeMap::from([(name.clone(), parse(&name, code).unwrap())]);
        let sources = BTreeMap::from([(name.clone(), code.to_string())]);
        let err = infer(&[name], parsed, &sources, Target::Erlang, None, &[]).unwrap_err();
        assert_eq!(err.code, "T001");
        assert_eq!(err.offset as usize, code.find("27").unwrap());
        assert!(err.message.contains("String") && err.message.contains("Int"));
    }

    /// The host ends a vote after a second. The computation of a value that the vote was waiting
    /// for goes on, and the next vote finds the value.
    #[cfg(feature = "server")]
    #[test]
    fn a_value_survives_the_request_that_needed_it_first() {
        let mut sources = BTreeMap::from([(
            "main".to_owned(),
        "main intent state =\n  intent@quantity(0) > limit || state@available(0) < 0 -> Reject(\"short\")\n  _ -> Commit\nlimit = climb(100000000, 0)\nclimb n sum = case n\n  0 -> sum\n  _ -> climb(n - 1, sum + 1)\n".to_owned(),
        )]);
        let app = crate::project::check_config(
            include_str!("../tests/projects/reservation.toml"),
            &mut sources,
            &Default::default(),
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        crate::runtime::compile(&app, dir.path()).unwrap();
        // The probe holds the computation back until the host has ended the first vote.
        let probe = r#"
            {ok,aiv_entry,Bin} = compile:file("aiv_entry.erl", [binary,export_all]),
            {module,aiv_entry} = code:load_binary(aiv_entry, "aiv_entry.erl", Bin),
            Working = fun Find() ->
                case [Pid || "aiv_value " ++ _ = Name <- [atom_to_list(N) || N <- registered()],
                             Pid <- [whereis(list_to_atom(Name))], is_pid(Pid)] of
                    [Pid] -> Pid;
                    [] -> erlang:yield(), Find()
                end
            end,
            Vote = fun() -> aiv_entry:vote(#{<<"quantity">> => 1}, #{<<"available">> => 2}) end,
            Self = self(),
            spawn_link(fun() -> Self ! {first, Vote()} end),
            Value = Working(),
            true = erlang:suspend_process(Value),
            receive {first, failed} -> ok end,
            End = monitor(process, Value),
            true = erlang:resume_process(Value),
            receive {'DOWN', End, process, Value, normal} -> ok end,
            100000000 = persistent_term:get({aiv_value, 'aivapp@@main', limit}),
            commit = Vote(),
            halt().
        "#;
        let args = ["-noshell".into(), "-eval".into(), probe.into()];
        crate::runtime::tool(&app, "erl", dir.path(), &args).unwrap();
    }

    /// The vote fails as with any other failure, and the next one that needs no such value
    /// still counts.
    #[cfg(feature = "server")]
    #[test]
    fn a_service_goes_on_after_a_value_that_needs_itself() {
        let source = "main intent state =\n  intent@quantity(0) > 5 && limit < state@available(0) -> Reject(\"short\")\n  _ -> Commit\nlimit = pick(9)\npick n =\n  n > 5 -> other\n  _ -> 1\nother = limit + 1\n";
        let mut sources = BTreeMap::from([("main".to_owned(), source.to_owned())]);
        let app = crate::project::check_config(
            include_str!("../tests/projects/reservation.toml"),
            &mut sources,
            &Default::default(),
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        crate::runtime::compile(&app, dir.path()).unwrap();
        let probe = r#"
            {ok,aiv_entry,Bin} = compile:file("aiv_entry.erl", [binary,export_all]),
            {module,aiv_entry} = code:load_binary(aiv_entry, "aiv_entry.erl", Bin),
            Vote = fun(N) -> aiv_entry:vote(#{<<"quantity">> => N}, #{<<"available">> => 2}) end,
            [failed, commit, failed] = [Vote(9), Vote(1), Vote(9)],
            halt().
        "#;
        let run = std::process::Command::new("erl")
            .args(["-noshell", "-eval", probe])
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(run.status.success(), "{run:?}");
        let said = "limit needs other, and other needs limit, so neither can be computed. Remove one of these uses.\n";
        assert_eq!(String::from_utf8_lossy(&run.stderr), said.repeat(2));
    }
}
