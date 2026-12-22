//! Run the cases of a pure rule on OTP and on freestanding Linux ARM64 and
//! report every case that the two targets answer differently. The Kit writes
//! one standalone program that holds the cases as Aiv literals and prints each
//! answer. The same source is compiled for both targets. Nothing here widens
//! what the native emitter accepts. Its refusal is the report.
//!
//! Two different values of one type never print alike. A String is its UTF-8
//! byte count, a colon and its bytes, so its content is never read as
//! structure. Everything else uses fixed words and delimiters that the type
//! decides. Each answer is framed like a String, so no answer can be taken
//! for the boundary between two cases.
use super::{Case, Rule, Suite, incomplete, invalid, read, rule};
use crate::{
    Diagnostic, arm64, operation::InterfaceType as Ty, operation::Sources, project, runtime, web,
};
use aiv_core::type_::PRELUDE_MODULE_NAME;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// The pinned image of bench/arm64/check.sh. It is never pulled here.
const IMAGE: &str = "rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819";
const ENTRY: &str = "aiv_targets";
/// The module that writes the answers. The entry imports neither aiv/text nor
/// aiv/console, so the project may have its own module named text or console.
const WRITER: &str = "aiv_targets_writer";
/// The program prints its name before any case. Output that starts otherwise
/// comes from a runner that never started it.
const START: &[u8] = b"aiv_targets\n";
/// A frame is the byte count of a text, a colon and the text. Negative
/// numbers keep their sign in every step, so the smallest 64-bit Int never has
/// to become positive.
const WRITERS: &str = r#"start!Print = ~p"aiv_targets"

say s:String!Print = ~p(frame(s))

frame s:String = number(text.bytes(s)) <> ":" <> s

number v:Int =
  v < 0 -> "-" <> digits(0 - v / 10, digit(0 - v % 10))
  _ -> digits(v / 10, digit(v % 10))

digits n:Int suffix:String =
  n == 0 -> suffix
  _ -> digits(n / 10, digit(n % 10) <> suffix)

digit n:Int = case n
  0 -> "0"
  1 -> "1"
  2 -> "2"
  3 -> "3"
  4 -> "4"
  5 -> "5"
  6 -> "6"
  7 -> "7"
  8 -> "8"
  _ -> "9"

"#;
const LIMIT: Duration = Duration::from_secs(120);

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(default_value = ".")]
    path: PathBuf,
    /// The JSON cases that check-rule reads.
    #[arg(long, value_name = "FILE")]
    cases: PathBuf,
}

type Result<T> = std::result::Result<T, Diagnostic>;

fn unprintable(ty: &Ty) -> Diagnostic {
    let name = match ty {
        Ty::Named(_, module, name, _) => format!("{module}.{name}"),
        _ => "a function, tuple or generic value".into(),
    };
    Diagnostic::project(
        "K002",
        format!(
            "check-targets writes Int, String, Bool, List, Result(T, Nil), public records and fieldless enums. It cannot write {name}."
        ),
    )
}

/// The generated module. Helpers are named by the type they print.
struct Harness<'a> {
    app: &'a project::Checked,
    helpers: BTreeMap<String, String>,
    code: String,
    imports: BTreeSet<String>,
    cases: usize,
}

impl Harness<'_> {
    fn custom(&self, module: &str, name: &str) -> Option<&aiv_core::ast::TypedCustomType> {
        let types = &self.app.modules.get(module)?.definitions.custom_types;
        types.iter().find(|t| t.name == name)
    }

    /// The type as the generated module spells it.
    fn spelled(&mut self, ty: &Ty) -> Result<String> {
        let Ty::Named(_, module, name, args) = ty else {
            return Err(unprintable(ty));
        };
        if module != PRELUDE_MODULE_NAME {
            self.imports.insert(module.clone());
            return Ok(format!("{}.{name}", alias(module)));
        }
        if args.is_empty() {
            return Ok(name.clone());
        }
        let args: Result<Vec<_>> = args.iter().map(|arg| self.spelled(arg)).collect();
        Ok(format!("{name}({})", args?.join(", ")))
    }

    /// One labelled record, or None for a fieldless enum.
    fn fields(&self, ty: &Ty) -> Result<Option<(String, Vec<(String, Ty)>)>> {
        let Ty::Named(_, module, name, _) = ty else {
            return Err(unprintable(ty));
        };
        let def = self.custom(module, name).ok_or_else(|| unprintable(ty))?;
        if def.constructors.iter().all(|c| c.arguments.is_empty()) {
            return Ok(None);
        }
        let [constructor] = def.constructors.as_slice() else {
            return Err(unprintable(ty));
        };
        let fields = constructor.arguments.iter().map(|field| {
            let (_, label) = field.label.as_ref()?;
            Some((
                label.to_string(),
                Ty::of(&field.type_, &mut BTreeMap::new()),
            ))
        });
        let fields: Option<Vec<_>> = fields.collect();
        let fields = fields.ok_or_else(|| unprintable(ty))?;
        Ok(Some((constructor.name.to_string(), fields)))
    }

    /// An Aiv expression that turns `value` of this type into text.
    fn show(&mut self, ty: &Ty, value: &str) -> Result<String> {
        let spelled = self.spelled(ty)?;
        match spelled.as_str() {
            "String" => return Ok(format!("{WRITER}.frame({value})")),
            "Int" => return Ok(format!("{WRITER}.number({value})")),
            _ => {}
        }
        // The helper of a list closes it and calls itself for the rest.
        let open = if spelled.starts_with("List(") {
            "\"[\" <> "
        } else {
            ""
        };
        if let Some(helper) = self.helpers.get(&spelled) {
            return Ok(format!("{open}{helper}({value})"));
        }
        // Registered before its body, so a recursive record ends here.
        let helper = format!("show{}", self.helpers.len());
        self.helpers.insert(spelled.clone(), helper.clone());
        let body = self.body(ty, &helper)?;
        write!(self.code, "{helper} v:{spelled} ={body}\n\n").unwrap();
        Ok(format!("{open}{helper}({value})"))
    }

    fn body(&mut self, ty: &Ty, helper: &str) -> Result<String> {
        let Ty::Named(_, module, name, args) = ty else {
            return Err(unprintable(ty));
        };
        if module != PRELUDE_MODULE_NAME {
            let Some((_, fields)) = self.fields(ty)? else {
                let def = self.custom(module, name).ok_or_else(|| unprintable(ty))?;
                let module = alias(module);
                let rows = def.constructors.iter().map(|c| {
                    let name = &c.name;
                    format!("\n  {module}.{name} -> \"{name}\"")
                });
                return Ok(format!(" case v{}", rows.collect::<String>()));
            };
            let mut parts = Vec::new();
            for (label, field) in fields {
                let shown = self.show(&field, &format!("v.{label}"))?;
                parts.push(format!("\"{label}:\" <> {shown}"));
            }
            return Ok(format!(
                " \"{{\" <> {} <> \"}}\"",
                parts.join(" <> \",\" <> ")
            ));
        }
        Ok(match (name.as_str(), args.as_slice()) {
            ("Bool", []) => "\n  v -> \"true\"\n  _ -> \"false\"".into(),
            ("Result", [item, _]) => {
                let shown = self.show(item, "x")?;
                format!(" case v\n  Ok(x) -> \"Ok(\" <> {shown} <> \")\"\n  Error(_) -> \"Error\"")
            }
            ("List", [item]) => {
                let shown = self.show(item, "x")?;
                format!(
                    " case v\n  [] -> \"]\"\n  [x, ..rest] -> {shown} <> \",\" <> {helper}(rest)"
                )
            }
            _ => return Err(unprintable(ty)),
        })
    }

    /// The case value as Aiv source. None when it does not fit the type.
    fn literal(&mut self, ty: &Ty, value: &Value) -> Result<Option<String>> {
        let Ty::Named(_, module, name, args) = ty else {
            return Err(unprintable(ty));
        };
        if module != PRELUDE_MODULE_NAME {
            self.imports.insert(module.clone());
            let Some((constructor, fields)) = self.fields(ty)? else {
                let def = self.custom(module, name).ok_or_else(|| unprintable(ty))?;
                let known = |tag: &&str| def.constructors.iter().any(|c| c.name == **tag);
                let module = alias(module);
                return Ok(value
                    .as_str()
                    .filter(known)
                    .map(|tag| format!("{module}.{tag}")));
            };
            let module = alias(module);
            let Some(given) = value
                .as_object()
                .filter(|given| given.len() == fields.len())
            else {
                return Ok(None);
            };
            let mut parts = Vec::new();
            for (label, field) in &fields {
                let Some(part) = given.get(label) else {
                    return Ok(None);
                };
                let Some(part) = self.literal(field, part)? else {
                    return Ok(None);
                };
                parts.push(part);
            }
            return Ok(Some(format!(
                "{module}.{constructor}({})",
                parts.join(", ")
            )));
        }
        Ok(match (name.as_str(), args.as_slice(), value) {
            ("Bool", [], Value::Bool(b)) => Some(if *b { "True" } else { "False" }.into()),
            // Larger numbers than 64 bits keep their digits. Each compiler decides.
            ("Int", [], Value::Number(n)) if n.is_i64() || n.is_u64() => Some(n.to_string()),
            ("String", [], Value::String(s)) => Some(quoted(s)),
            ("Result", [_, _], Value::Null) => Some("Error(Nil)".into()),
            ("Result", [item, _], _) => self.literal(item, value)?.map(|v| format!("Ok({v})")),
            ("List", [item], Value::Array(items)) => {
                let mut parts = Vec::new();
                for item_value in items {
                    let Some(part) = self.literal(item, item_value)? else {
                        return Ok(None);
                    };
                    parts.push(part);
                }
                Some(format!("[{}]", parts.join(", ")))
            }
            ("Bool" | "Int" | "String" | "List", _, _) => None,
            _ => return Err(unprintable(ty)),
        })
    }

    /// One function for each case. It prints its answer in a frame, then
    /// runs the next case. Edition 4 allows eight leading bindings, so the
    /// cases chain and never share one body.
    fn case(&mut self, rule: &Rule, case: &Case, last: bool) -> Result<()> {
        let (module, name) = rule.operation.split_once('.').unwrap();
        let fun = web::exported(self.app, module, name).unwrap();
        self.imports.insert(module.to_string());
        let ty = |t: &aiv_core::type_::Type| Ty::of(t, &mut BTreeMap::new());
        let mut arguments = Vec::new();
        for (i, value) in rule.arguments(case)?.iter().enumerate() {
            let literal = self.literal(&ty(&fun.arguments[i].type_), value)?;
            arguments.push(literal.ok_or_else(|| {
                invalid(format!(
                    "{} · {} · {} does not match its Aiv type.",
                    rule.operation, case.name, rule.parameters[i]
                ))
            })?);
        }
        let shown = self.show(&ty(&fun.return_type), "answer")?;
        let (i, module, arguments) = (self.cases, alias(module), arguments.join(", "));
        let rest = match last {
            true => format!("{WRITER}.say(shown)"),
            false => format!("let _ = {WRITER}.say(shown)\n  c{}()", i + 1),
        };
        let body = format!(
            "c{i}!Print =\n  let answer = {module}.{name}({arguments})\n  let shown = {shown}\n  {rest}\n\n"
        );
        self.code.push_str(&body);
        self.cases += 1;
        Ok(())
    }

    /// The program that starts at one case and runs every later one.
    fn program(&self, first: usize) -> String {
        format!(
            "main!Print =\n  let _ = {WRITER}.start()\n  c{first}()\n\n{}",
            self.code
        )
    }
}

fn alias(module: &str) -> &str {
    module.rsplit('/').next().unwrap()
}

fn quoted(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => write!(out, "\\u{{{:x}}}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out + "\""
}

/// The rule's modules and what they import, under a new console entry.
fn manifest(
    app: &project::Checked,
    original: &str,
    imports: &BTreeSet<String>,
    sources: &Sources,
) -> Result<(String, Sources)> {
    for name in [ENTRY, WRITER] {
        if app.policies.contains_key(name) {
            return Err(invalid(format!(
                "Rename the module {name}. check-targets generates one."
            )));
        }
    }
    let table: Value = toml::from_str(original).map_err(|e| invalid(e.to_string()))?;
    let mut needed: Vec<&String> = imports.iter().collect();
    let mut kept = BTreeSet::new();
    while let Some(name) = needed.pop() {
        if let Some(policy) = app.policies.get(name)
            && kept.insert(name)
        {
            needed.extend(&policy.imports);
        }
    }
    let list = |names: &BTreeSet<String>| format!("{:?}", names.iter().collect::<Vec<_>>());
    let mut uses = imports.clone();
    uses.insert(WRITER.into());
    let mut text = format!(
        "edition = {}\nentry = \"{ENTRY}\"\n[modules.{ENTRY}]\nexports = [\"main\"]\nimports = {}\ngrants = [\"Print\"]\n[modules.{WRITER}]\nexports = [\"start\", \"say\", \"frame\", \"number\"]\nimports = [\"aiv/console\", \"aiv/text\"]\ngrants = [\"Print\"]\n",
        table["edition"],
        list(&uses)
    );
    let mut modules = Sources::from([(WRITER.into(), WRITERS.into())]);
    for name in kept {
        modules.insert(name.clone(), sources[name].clone());
        let policy = &app.policies[name];
        write!(
            text,
            "[modules.{name:?}]\nexports = {}\nimports = {}\ngrants = {}\n",
            list(&policy.exports),
            list(&policy.imports),
            list(&policy.grants)
        )
        .unwrap();
        if let Some(calls) = &policy.calls {
            writeln!(text, "calls = {}", list(calls)).unwrap();
        }
    }
    Ok((text, modules))
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Otp,
    Arm64,
}

/// What one target did with one case. An answer is the bytes it printed.
#[derive(Debug, PartialEq)]
enum Outcome {
    Answer(Vec<u8>),
    /// The process ended on this case. The status is absent after the time limit.
    Stopped(Option<i32>, String),
}

impl Outcome {
    fn report(&self) -> Value {
        match self {
            Self::Answer(bytes) => match std::str::from_utf8(bytes) {
                Ok(text) => json!({"answer":text}),
                Err(_) => {
                    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
                    json!({"answer_hex":hex})
                }
            },
            Self::Stopped(status, said) => json!({"stopped":status,"stderr":said}),
        }
    }
}

/// The whole answers of one run, the exit status and the first line of
/// standard error.
type Ran = (Vec<Vec<u8>>, Option<i32>, String);

/// The frames that fill the output. None when anything else is in it.
fn frames(mut out: &[u8]) -> Option<Vec<Vec<u8>>> {
    let mut found = Vec::new();
    while !out.is_empty() {
        let colon = out.iter().position(|byte| *byte == b':')?;
        let digits = &out[..colon];
        if !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let size: usize = std::str::from_utf8(digits).ok()?.parse().ok()?;
        let rest = &out[colon + 1..];
        // The newline that the console adds ends the frame.
        if rest.get(size) != Some(&b'\n') {
            return None;
        }
        found.push(rest[..size].to_vec());
        out = &rest[size + 1..];
    }
    Some(found)
}

/// Standard output as bytes, the exit status and the first line of standard error.
fn execute(mut command: Command, dir: &Path) -> Result<(Vec<u8>, Option<i32>, String)> {
    let (out, err) = (dir.join("stdout"), dir.join("stderr"));
    let mut child = command
        .stdin(Stdio::null())
        .stdout(fs::File::create(&out)?)
        .stderr(fs::File::create(&err)?)
        .spawn()
        .map_err(|e| Diagnostic::project("B001", format!("Could not start {command:?} · {e}")))?;
    let start = Instant::now();
    let status = loop {
        match child.try_wait()? {
            Some(status) => break exit(status),
            None if start.elapsed() < LIMIT => thread::sleep(Duration::from_millis(10)),
            None => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let said = String::from_utf8_lossy(&fs::read(&err)?).into_owned();
    let said = said
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(200)
        .collect();
    Ok((fs::read(&out)?, status, said))
}

/// A signal counts as 128 plus its number, as the container reports it.
fn exit(status: std::process::ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    #[cfg(not(unix))]
    let signal = None::<i32>;
    status.code().or(signal.map(|signal| 128 + signal))
}

/// Build the program for one target in a fresh directory and run it once.
fn once(
    target: Target,
    manifest: &str,
    modules: &Sources,
    beside: &project::Beside,
    program: String,
) -> Result<Ran> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let mut sources = modules.clone();
    sources.insert(ENTRY.into(), program);
    let app = project::check_config(manifest, &mut sources, beside)?;
    let command = if target == Target::Otp {
        let program = runtime::compile(&app, dir)?;
        let mut command = aivlang::beam_command("escript", &[]);
        command.env_remove("ERL_LIBS").arg(program);
        command
    } else {
        runner(&arm64::build(dir, &app)?)
    };
    let (out, status, said) = execute(command, dir)?;
    let name = match target {
        Target::Otp => "OTP",
        Target::Arm64 => "Linux ARM64",
    };
    // Without the first line the program never ran. No status of the runner
    // is an answer of the rule.
    let Some(out) = out.strip_prefix(START) else {
        let status = status.map_or("no exit".into(), |status| format!("exit {status}"));
        return Err(match target {
            Target::Otp => Diagnostic::project(
                "B001",
                format!("OTP did not start the program · {status} · {said}"),
            ),
            Target::Arm64 => Diagnostic::project(
                "N007",
                format!(
                    "No Linux ARM64 to run the program on · {status} · {said} · Start Docker with {IMAGE} already cached, or run on Linux ARM64."
                ),
            ),
        });
    };
    let found = frames(out).ok_or_else(|| {
        Diagnostic::project(
            "K006",
            format!("{name} printed something that is no whole answer. Nothing was compared."),
        )
    })?;
    Ok((found, status, said))
}

/// The entry itself on Linux ARM64. Elsewhere Docker with the flags of
/// bench/arm64/portable.sh. The CPU limit also ends a rule that never does.
fn runner(elf: &Path) -> Command {
    if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        return Command::new(elf);
    }
    let mut command = Command::new("docker");
    command.args(["run", "--rm", "--pull=never", "--platform", "linux/arm64"]);
    command.args([
        "--network",
        "none",
        "--read-only",
        "--cpus=1",
        "--user",
        "10002:10002",
    ]);
    command.args(["--cap-drop", "ALL", "--security-opt", "no-new-privileges"]);
    command.args(["--ulimit", "cpu=60:60", "--mount"]);
    command.arg(format!(
        "type=bind,src={},dst=/entry,readonly",
        elf.display()
    ));
    command.args(["--entrypoint", "/entry", IMAGE]);
    command
}

/// Every answer of one target. A process that stops has reached one case.
/// That case gets the stop and the next program starts after it.
fn collect(cases: usize, mut run: impl FnMut(usize) -> Result<Ran>) -> Result<Vec<Outcome>> {
    let mut seen = Vec::new();
    while seen.len() < cases {
        let (answers, status, said) = run(seen.len())?;
        if seen.len() + answers.len() > cases {
            return Err(incomplete());
        }
        seen.extend(answers.into_iter().map(Outcome::Answer));
        if seen.len() < cases {
            if status == Some(0) {
                return Err(incomplete());
            }
            seen.push(Outcome::Stopped(status, said));
        }
    }
    Ok(seen)
}

/// The cases without one answer that both targets gave. A stop is no answer,
/// so a case that stops on both targets is listed too.
fn differing(otp: &[Outcome], arm64: &[Outcome]) -> Vec<usize> {
    let same = |pair: &(&Outcome, &Outcome)| matches!(pair, (Outcome::Answer(a), Outcome::Answer(b)) if a == b);
    let pairs = otp.iter().zip(arm64).enumerate();
    pairs
        .filter(|(_, pair)| !same(pair))
        .map(|(i, _)| i)
        .collect()
}

pub(crate) fn run(args: &Args, sources: &mut Sources) -> Result<()> {
    *sources = project::load(&args.path)?;
    let original = project::config(&args.path)?;
    let beside = project::Beside::read(&args.path)?;
    let app = project::check_config(&original, &mut sources.clone(), &beside)?;
    let (suites, digest) = read(&args.cases)?;
    let mut harness = Harness {
        app: &app,
        helpers: BTreeMap::new(),
        code: String::new(),
        imports: BTreeSet::new(),
        cases: 0,
    };
    let total: usize = suites.iter().map(|suite| suite.cases.len()).sum();
    let mut names: Vec<(&Suite, &Case)> = Vec::new();
    for suite in &suites {
        let rule = rule(
            &app,
            &suite.operation,
            suite.actor.as_deref(),
            suite.author.as_deref(),
        )?;
        for case in &suite.cases {
            names.push((suite, case));
            harness.case(&rule, case, names.len() == total)?;
        }
    }
    let (manifest, modules) = manifest(&app, &original, &harness.imports, sources)?;
    let answers = |target| {
        collect(harness.cases, |first| {
            once(target, &manifest, &modules, &beside, harness.program(first))
        })
    };
    // A construct that the native emitter refuses ends the check before anything runs.
    let arm64 = answers(Target::Arm64)?;
    let otp = answers(Target::Otp)?;
    let differences: Vec<Value> = differing(&otp, &arm64)
        .into_iter()
        .map(|i| {
            let (suite, case) = names[i];
            json!({"operation":suite.operation,"case":case,"otp":otp[i].report(),"arm64":arm64[i].report()})
        })
        .collect();
    let stopped = |answers: &[Outcome]| {
        let stops = answers.iter().filter(|a| matches!(a, Outcome::Stopped(..)));
        stops.count()
    };
    let report = json!({"ok":differences.is_empty(),"targets":["otp","aarch64-linux"],
        "cases":harness.cases,"cases_sha256":digest,
        "stopped":{"otp":stopped(&otp),"arm64":stopped(&arm64)},
        "differences":differences,
        "limit":"Agreement covers these cases only."});
    if let Some(first) = report["differences"].get(0) {
        let mut error = Diagnostic::project(
            "N006",
            format!(
                "OTP and Linux ARM64 do not give the same answer on {} of {} cases. First · {} · {} · OTP {}, ARM64 {}.",
                report["differences"].as_array().unwrap().len(),
                harness.cases,
                first["operation"].as_str().unwrap(),
                first["case"]["name"].as_str().unwrap(),
                first["otp"],
                first["arm64"]
            ),
        );
        error.details = Some(Box::new(report));
        return Err(error);
    }
    println!("{report}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(text: &str) -> Outcome {
        Outcome::Answer(text.into())
    }

    fn ran(answers: &[&str], status: i32, said: &str) -> Ran {
        let answers = answers.iter().map(|a| a.as_bytes().to_vec()).collect();
        (answers, Some(status), said.into())
    }

    #[test]
    fn a_stop_takes_one_case_and_the_rest_still_run() {
        let mut starts = Vec::new();
        let outcomes = collect(4, |first| {
            starts.push(first);
            Ok(match first {
                0 => ran(&["a"], 123, "overflow"),
                2 => ran(&["c", "d"], 0, ""),
                _ => unreachable!(),
            })
        });
        let stop = Outcome::Stopped(Some(123), "overflow".into());
        assert_eq!(
            outcomes.unwrap(),
            [answer("a"), stop, answer("c"), answer("d")]
        );
        assert_eq!(starts, [0, 2]);
    }

    #[test]
    fn a_clean_exit_without_every_answer_is_incomplete() {
        let short = collect(2, |_| Ok(ran(&["a"], 0, "")));
        assert_eq!(short.unwrap_err().code, "K006");
        let long = collect(1, |_| Ok(ran(&["a", "b"], 0, "")));
        assert_eq!(long.unwrap_err().code, "K006");
    }

    #[test]
    fn only_the_same_answer_on_both_targets_agrees() {
        let stop = |status| Outcome::Stopped(Some(status), String::new());
        let otp = [answer("true"), answer("true"), stop(127), answer("x")];
        let arm64 = [answer("true"), stop(123), stop(122), answer("y")];
        assert_eq!(differing(&otp, &arm64), [1, 2, 3]);
    }

    #[test]
    fn an_answer_is_never_taken_for_a_boundary() {
        // The first answer holds a whole frame, the first line and the old mark.
        let first = "1:a\naiv_targets\n\u{1e}\n";
        let out = format!("{}:{first}\n1:b\n", first.len());
        let found = frames(out.as_bytes()).unwrap();
        assert_eq!(found, [first.as_bytes().to_vec(), b"b".to_vec()]);
        assert_eq!(frames(b"0:\n").unwrap(), [Vec::<u8>::new()]);
        assert_eq!(frames(b"").unwrap(), Vec::<Vec<u8>>::new());
    }

    #[test]
    fn output_that_is_not_whole_frames_is_refused() {
        for out in [
            "1:ab\n", "2:a\n", "1:a", "x:a\n", "a\n", "1:a\n\n", "-1:a\n", "+1:a\n", ":\n",
        ] {
            assert_eq!(frames(out.as_bytes()), None, "{out:?}");
        }
    }

    #[test]
    fn two_different_invalid_bytes_are_two_answers() {
        let dir = tempfile::tempdir().unwrap();
        let printed = |octal: &str| {
            let mut command = Command::new("printf");
            command.arg(format!("1:\\{octal}\\n"));
            let (out, status, said) = execute(command, dir.path()).unwrap();
            collect(1, |_| Ok((frames(&out).unwrap(), status, said.clone()))).unwrap()
        };
        let (high, low) = (printed("377"), printed("376"));
        assert_eq!(differing(&high, &low), [0]);
        assert_eq!(differing(&high, &high), Vec::<usize>::new());
        assert_eq!(high[0].report(), json!({"answer_hex":"ff"}));
    }

    #[test]
    fn text_survives_as_an_aiv_literal() {
        assert_eq!(quoted("a\"b\\c\n\u{1e}é"), "\"a\\\"b\\\\c\\n\\u{1e}é\"");
    }
}
