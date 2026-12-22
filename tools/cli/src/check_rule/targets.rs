//! Run the cases of a pure rule on OTP and on freestanding Linux ARM64 and
//! report every case that the two targets answer differently. The Kit writes
//! one standalone program for each case. It holds the case as Aiv literals and
//! prints the answer. The same source is compiled for both targets. Nothing
//! here widens what the native emitter accepts. Its refusal is the report.
//!
//! A verdict depends on its own case only, because no two cases share a
//! process. The program marks the moment when the rule has answered. Whatever
//! ends it later is a fault of this check and is never charged to the rule.
//!
//! Two different values of one type never print alike. A String is written with
//! its UTF-8 byte count, so its content is never read as structure. Everything
//! else uses fixed words and delimiters that the type decides.
use aiv_transition::show;
use super::{Case, Rule, Suite, invalid, read, rule};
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
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// The pinned image of bench/arm64/check.sh. It is never pulled here.
const IMAGE: &str = "rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819";
/// The program prints this before it calls the rule. Output that starts
/// otherwise comes from a runner that never started the program.
const START: &[u8] = b"aiv_targets\n";
/// The program prints this once the rule has returned its answer.
const ANSWERED: &[u8] = b"answered\n";
/// The module that writes an answer piece by piece, so a long answer needs no
/// more memory than its longest number. A line that starts with a dot is
/// structure. Any other line is the byte count of the text that follows it.
/// Negative numbers keep their sign in every step, so the smallest 64-bit Int
/// never has to become positive.
const WRITER: &str = r#"line s:String!Print = ~p(s)

bool v:Bool!Print =
  v -> line(".true")
  _ -> line(".false")

int v:Int!Print = line("." <> number(v))

string s:String!Print =
  let _ = line(number(text.bytes(s)))
  line(s)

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
/// Cases that run at once. Each one compiles and starts two programs.
const WORKERS: usize = 4;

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

/// The generated entry for one case. Helpers are named by the type they write.
struct Harness<'a> {
    app: &'a project::Checked,
    entry: String,
    writer: String,
    helpers: BTreeMap<String, String>,
    code: String,
    imports: BTreeSet<String>,
}

/// A name that no module of the project ends with. Aiv qualifies a module by
/// its last part, so any fixed name could be the project's own.
fn fresh(app: &project::Checked, base: &str) -> String {
    let taken = |name: &String| app.policies.keys().any(|module| alias(module) == name);
    let mut names = (0..).map(|n| format!("{base}{n}"));
    names.find(|name| !taken(name)).unwrap()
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

    /// An Aiv call that writes `value` of this type.
    fn write(&mut self, ty: &Ty, value: &str) -> Result<String> {
        let spelled = self.spelled(ty)?;
        let writer = &self.writer;
        match spelled.as_str() {
            "String" => return Ok(format!("{writer}.string({value})")),
            "Int" => return Ok(format!("{writer}.int({value})")),
            "Bool" => return Ok(format!("{writer}.bool({value})")),
            _ => {}
        }
        if let Some(helper) = self.helpers.get(&spelled) {
            return Ok(format!("{helper}({value})"));
        }
        // Registered before its body, so a recursive record ends here.
        let helper = format!("write{}", self.helpers.len());
        self.helpers.insert(spelled.clone(), helper.clone());
        self.helper(ty, &helper, &spelled)?;
        Ok(format!("{helper}({value})"))
    }

    fn line(&self, structure: &str) -> String {
        format!("{}.line(\".{structure}\")", self.writer)
    }

    /// A function that takes these steps in order. Edition 4 allows eight
    /// leading bindings, so a long one goes on in the next function.
    fn steps(&mut self, name: &str, parameters: &str, given: &str, steps: &[String]) {
        // One step alone belongs on the line of its equals sign.
        if let [only] = steps {
            writeln!(self.code, "{name} {parameters}!Print = {only}\n").unwrap();
            return;
        }
        let (now, later) = steps.split_at(steps.len().min(7));
        let (last, first) = now.split_last().unwrap();
        writeln!(self.code, "{name} {parameters}!Print =").unwrap();
        for step in first {
            writeln!(self.code, "  let _ = {step}").unwrap();
        }
        if later.is_empty() {
            writeln!(self.code, "  {last}\n").unwrap();
            return;
        }
        let next = format!("{name}_");
        writeln!(self.code, "  let _ = {last}\n  {next}({given})\n").unwrap();
        self.steps(&next, parameters, given, later);
    }

    fn helper(&mut self, ty: &Ty, helper: &str, spelled: &str) -> Result<()> {
        let Ty::Named(_, module, name, args) = ty else {
            return Err(unprintable(ty));
        };
        let whole = format!("v:{spelled}");
        if module != PRELUDE_MODULE_NAME {
            let Some((_, fields)) = self.fields(ty)? else {
                let def = self.custom(module, name).ok_or_else(|| unprintable(ty))?;
                let module = alias(module);
                let rows = def.constructors.iter().map(|c| {
                    let name = &c.name;
                    format!("\n  {module}.{name} -> {}", self.line(name))
                });
                let rows: String = rows.collect();
                write!(self.code, "{helper} {whole}!Print = case v{rows}\n\n").unwrap();
                return Ok(());
            };
            let mut steps = Vec::new();
            for (i, (label, field)) in fields.iter().enumerate() {
                let open = if i == 0 { "{" } else { "," };
                steps.push(self.line(&format!("{open}{label}:")));
                steps.push(self.write(field, &format!("v.{label}"))?);
            }
            steps.push(self.line("}"));
            self.steps(helper, &whole, "v", &steps);
            return Ok(());
        }
        match (name.as_str(), args.as_slice()) {
            ("Result", [item, _]) => {
                let steps = [self.line("Ok("), self.write(item, "x")?, self.line(")")];
                let item = self.spelled(item)?;
                self.steps(&format!("{helper}_ok"), &format!("x:{item}"), "x", &steps);
                let error = self.line("Error");
                write!(
                    self.code,
                    "{helper} {whole}!Print = case v\n  Ok(x) -> {helper}_ok(x)\n  Error(_) -> {error}\n\n"
                )
                .unwrap();
            }
            // The rest is a tail call, so a long list needs no stack.
            ("List", [item]) => {
                let steps = [
                    self.write(item, "x")?,
                    self.line(","),
                    format!("{helper}_rest(rest)"),
                ];
                let item = self.spelled(item)?;
                let parameters = format!("x:{item} rest:{spelled}");
                self.steps(&format!("{helper}_item"), &parameters, "x, rest", &steps);
                let close = self.line("]");
                write!(
                    self.code,
                    "{helper}_rest {whole}!Print = case v\n  [] -> {close}\n  [x, ..rest] -> {helper}_item(x, rest)\n\n"
                )
                .unwrap();
                let steps = [self.line("["), format!("{helper}_rest(v)")];
                self.steps(helper, &whole, "v", &steps);
            }
            _ => return Err(unprintable(ty)),
        }
        Ok(())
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

    /// The entry that calls the rule with one case and writes its answer.
    fn program(&mut self, rule: &Rule, case: &Case) -> Result<String> {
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
        let written = self.write(&ty(&fun.return_type), "answer")?;
        let (writer, module, arguments) = (&self.writer, alias(module), arguments.join(", "));
        Ok(format!(
            "main!Print =\n  let _ = {writer}.line(\"aiv_targets\")\n  let answer = {module}.{name}({arguments})\n  let _ = {writer}.line(\"answered\")\n  let _ = {written}\n  {writer}.line(\"end\")\n\n{}",
            self.code
        ))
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

/// The rule's modules and what they import, under the generated entry.
fn manifest(
    harness: &Harness,
    original: &str,
    program: String,
    sources: &Sources,
) -> Result<(String, Sources)> {
    let Harness {
        app,
        entry,
        writer,
        imports,
        ..
    } = harness;
    let table: Value = toml::from_str(original).map_err(|e| invalid(show::Message::framed("".into(), &e.to_string())))?;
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
    uses.insert(writer.clone());
    let mut text = format!(
        "edition = {}\nentry = \"{entry}\"\n[modules.{entry}]\nexports = [\"main\"]\nimports = {}\ngrants = [\"Print\"]\n[modules.{writer}]\nexports = [\"line\", \"bool\", \"int\", \"string\"]\nimports = [\"aiv/console\", \"aiv/text\"]\ngrants = [\"Print\"]\n",
        table["edition"],
        list(&uses)
    );
    let mut modules = Sources::from([
        (entry.clone(), program),
        (writer.clone(), WRITER.to_string()),
    ]);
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

/// What one target did with one case.
#[derive(Debug, PartialEq)]
enum Outcome {
    /// The bytes it printed.
    Answer(Vec<u8>),
    /// The rule ended the program before it answered.
    Stopped(i32, String),
    /// Something else ended it. This says nothing about the rule.
    Unfinished(String),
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
            Self::Unfinished(reason) => json!({"unfinished":reason}),
        }
    }
}

/// The answer that fills this output. None when it is cut short or when
/// anything else is in it.
fn answer(mut out: &[u8]) -> Option<Vec<u8>> {
    let mut answer = Vec::new();
    loop {
        let end = out.iter().position(|byte| *byte == b'\n')?;
        let (line, rest) = (&out[..end], &out[end + 1..]);
        if line == b"end" {
            return rest.is_empty().then_some(answer);
        }
        if let Some(structure) = line.strip_prefix(b".") {
            answer.extend(structure);
            out = rest;
            continue;
        }
        if !line.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let size: usize = std::str::from_utf8(line).ok()?.parse().ok()?;
        // The newline that the console adds ends the text.
        if rest.get(size) != Some(&b'\n') {
            return None;
        }
        answer.extend(line);
        answer.push(b':');
        answer.extend(&rest[..size]);
        out = &rest[size + 1..];
    }
}

/// What a run says about the rule. None when the program never started.
fn outcome(target: Target, out: &[u8], status: Option<i32>, said: String) -> Option<Outcome> {
    let out = out.strip_prefix(START)?;
    let ended = match status {
        Some(status) => format!("exit {status}"),
        None => format!("stopped by the check after {} seconds", LIMIT.as_secs()),
    };
    let Some(out) = out.strip_prefix(ANSWERED) else {
        // Only these come from the program itself: an Erlang exception, or a
        // halt or fault of the ARM64 code. Halt 121 is a failed write.
        let own = match target {
            Target::Otp => matches!(status, Some(127)),
            Target::Arm64 => matches!(
                status,
                Some(118..=120 | 122 | 123 | 132 | 133 | 135 | 136 | 139)
            ),
        };
        return Some(match status {
            Some(status) if own => Outcome::Stopped(status, said),
            _ => Outcome::Unfinished(format!("{ended} before the rule answered. {said}")),
        });
    };
    Some(match answer(out) {
        Some(answer) if status == Some(0) => Outcome::Answer(answer),
        _ => Outcome::Unfinished(format!(
            "{ended} after the rule answered, without its whole answer. {said}"
        )),
    })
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

/// Build the program of one case for one target in a fresh directory and run it.
fn once(
    target: Target,
    manifest: &str,
    modules: &Sources,
    beside: &project::Beside,
) -> Result<Outcome> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let app = project::check_config(manifest, &mut modules.clone(), beside)?;
    let command = if target == Target::Otp {
        let program = runtime::compile(&app, dir)?;
        let mut command = aivlang::beam_command("escript", &[]);
        command.env_remove("ERL_LIBS").arg(program);
        command
    } else {
        runner(&arm64::build(dir, &app)?)
    };
    let (out, status, said) = execute(command, dir)?;
    outcome(target, &out, status, said.clone()).ok_or_else(|| {
        let status = status.map_or("no exit".into(), |status| format!("exit {status}"));
        match target {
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
        }
    })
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

/// Run every job, a few at once, and keep their order. A failure ends the rest.
fn each<T: Sync, R: Send>(jobs: &[T], run: impl Fn(&T) -> Result<R> + Sync) -> Result<Vec<R>> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(BTreeMap::new());
    thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { break };
                    let result = run(job);
                    if result.is_err() {
                        next.store(jobs.len(), Ordering::Relaxed);
                    }
                    done.lock().unwrap().insert(i, result);
                }
            });
        }
    });
    done.into_inner().unwrap().into_values().collect()
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Agree,
    Differ,
    Unfinished,
}

/// Targets agree when both gave the same answer. A stop is no answer, so two
/// stops differ. A case that the check could not finish has no verdict.
fn verdict(otp: &Outcome, arm64: &Outcome) -> Verdict {
    match (otp, arm64) {
        (Outcome::Unfinished(_), _) | (_, Outcome::Unfinished(_)) => Verdict::Unfinished,
        (Outcome::Answer(a), Outcome::Answer(b)) if a == b => Verdict::Agree,
        _ => Verdict::Differ,
    }
}

pub(crate) fn run(args: &Args, sources: &mut Sources) -> Result<()> {
    *sources = project::load(&args.path)?;
    let original = project::config(&args.path)?;
    let beside = project::Beside::read(&args.path)?;
    let app = project::check_config(&original, &mut sources.clone(), &beside)?;
    let (suites, digest) = read(&args.cases)?;
    let mut names: Vec<(&Suite, &Case)> = Vec::new();
    let mut jobs = Vec::new();
    for suite in &suites {
        let rule = rule(
            &app,
            &suite.operation,
            suite.actor.as_deref(),
            suite.author.as_deref(),
        )?;
        for case in &suite.cases {
            let mut harness = Harness {
                app: &app,
                entry: fresh(&app, "aiv_targets"),
                writer: fresh(&app, "aiv_writer"),
                helpers: BTreeMap::new(),
                code: String::new(),
                imports: BTreeSet::new(),
            };
            let program = harness.program(&rule, case)?;
            jobs.push(manifest(&harness, &original, program, sources)?);
            names.push((suite, case));
        }
    }
    // ARM64 first. A construct that the native emitter refuses ends the check.
    let outcomes = each(&jobs, |(manifest, modules)| {
        let arm64 = once(Target::Arm64, manifest, modules, &beside)?;
        Ok((once(Target::Otp, manifest, modules, &beside)?, arm64))
    })?;
    let rows = |wanted: Verdict| -> Vec<Value> {
        let rows = names.iter().zip(&outcomes);
        rows.filter(|(_, (otp, arm64))| verdict(otp, arm64) == wanted)
            .map(|((suite, case), (otp, arm64))| {
                json!({"operation":suite.operation,"case":case,"otp":otp.report(),"arm64":arm64.report()})
            })
            .collect()
    };
    let (differences, unfinished) = (rows(Verdict::Differ), rows(Verdict::Unfinished));
    let stop = |outcome: &Outcome| matches!(outcome, Outcome::Stopped(..));
    let report = json!({"ok":differences.is_empty() && unfinished.is_empty(),
        "targets":["otp","aarch64-linux"],
        "cases":names.len(),"cases_sha256":digest,
        "stopped":{"otp":outcomes.iter().filter(|(otp, _)| stop(otp)).count(),
            "arm64":outcomes.iter().filter(|(_, arm64)| stop(arm64)).count()},
        "differences":differences,"unfinished":unfinished,
        "limit":"Agreement covers these cases only."});
    let (code, said, found) = if !differences.is_empty() {
        (
            "N006",
            "OTP and Linux ARM64 do not give the same answer on",
            &differences,
        )
    } else if !unfinished.is_empty() {
        ("N008", "The check itself did not finish", &unfinished)
    } else {
        show::json(&report);
        return Ok(());
    };
    let first = &found[0];
    let mut error = Diagnostic::project(
        code,
        format!(
            "{said} {} of {} cases. First · {} · {} · OTP {}, ARM64 {}.",
            found.len(),
            names.len(),
            first["operation"].as_str().unwrap(),
            first["case"]["name"].as_str().unwrap(),
            first["otp"],
            first["arm64"]
        ),
    );
    error.details = Some(Box::new(report));
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ran(target: Target, out: &str, status: Option<i32>) -> Outcome {
        outcome(target, out.as_bytes(), status, String::new()).unwrap()
    }

    fn text(answer: &str) -> Outcome {
        Outcome::Answer(answer.into())
    }

    #[test]
    fn only_the_rule_is_charged_with_a_stop() {
        let stopped = |status| Outcome::Stopped(status, String::new());
        let before = "aiv_targets\n";
        for status in [118, 119, 120, 122, 123, 139] {
            assert_eq!(ran(Target::Arm64, before, Some(status)), stopped(status));
        }
        assert_eq!(ran(Target::Otp, before, Some(127)), stopped(127));
        // A kill, a time limit, a runner's own status, or an end without an answer.
        for status in [Some(137), Some(125), Some(255), Some(121), Some(0), None] {
            for target in [Target::Otp, Target::Arm64] {
                let found = ran(target, before, status);
                assert!(matches!(found, Outcome::Unfinished(_)), "{found:?}");
            }
        }
        // The rule had answered. The full arena is then a fault of the writer.
        for out in ["", ".[\n5\nhel", ".[\n5\nhello\n.,\n", ".[\n.]\n"] {
            let out = format!("aiv_targets\nanswered\n{out}");
            let found = ran(Target::Arm64, &out, Some(120));
            assert!(matches!(found, Outcome::Unfinished(_)), "{found:?}");
        }
    }

    #[test]
    fn a_program_that_never_started_has_no_outcome() {
        for (out, status) in [("", 255), ("", 0), ("", 137), ("aiv_tar", 137)] {
            let found = outcome(Target::Arm64, out.as_bytes(), Some(status), String::new());
            assert_eq!(found, None);
        }
    }

    #[test]
    fn only_the_same_answer_on_both_targets_agrees() {
        let stop = || Outcome::Stopped(123, String::new());
        let cut = || Outcome::Unfinished(String::new());
        assert_eq!(verdict(&text("x"), &text("x")), Verdict::Agree);
        assert_eq!(verdict(&text("x"), &text("y")), Verdict::Differ);
        assert_eq!(verdict(&text("x"), &stop()), Verdict::Differ);
        assert_eq!(verdict(&stop(), &stop()), Verdict::Differ);
        assert_eq!(verdict(&text("x"), &cut()), Verdict::Unfinished);
        assert_eq!(verdict(&cut(), &stop()), Verdict::Unfinished);
        assert_eq!(verdict(&cut(), &cut()), Verdict::Unfinished);
    }

    #[test]
    fn a_text_is_never_taken_for_structure() {
        // The text holds every line that the program can print.
        let inside = "aiv_targets\nanswered\n.]\n1\na\nend";
        let out = format!(".[\n{}\n{inside}\n.,\n.]\nend\n", inside.len());
        let found = answer(out.as_bytes()).unwrap();
        assert_eq!(found, format!("[{}:{inside},]", inside.len()).as_bytes());
        assert_eq!(answer(b"0\n\nend\n").unwrap(), b"0:");
    }

    #[test]
    fn output_that_is_not_one_whole_answer_is_refused() {
        for out in [
            "",
            ".x",
            ".x\n",
            "1\nab\nend\n",
            "2\na\nend\n",
            "1\na",
            "x\na\nend\n",
            "-1\na\nend\n",
            "\n\nend\n",
            ".x\nend\n.y\nend\n",
            "end",
        ] {
            assert_eq!(answer(out.as_bytes()), None, "{out:?}");
        }
    }

    #[test]
    fn two_different_invalid_bytes_are_two_answers() {
        let dir = tempfile::tempdir().unwrap();
        let printed = |octal: &str| {
            let mut command = Command::new("printf");
            command.arg(format!("aiv_targets\\nanswered\\n1\\n\\{octal}\\nend\\n"));
            let (out, status, said) = execute(command, dir.path()).unwrap();
            outcome(Target::Otp, &out, status, said).unwrap()
        };
        let (high, low) = (printed("377"), printed("376"));
        assert_eq!(verdict(&high, &low), Verdict::Differ);
        assert_eq!(verdict(&high, &high), Verdict::Agree);
        assert_eq!(high.report(), json!({"answer_hex":"313aff"}));
    }

    #[test]
    fn jobs_keep_their_order_and_a_failure_ends_them() {
        let jobs: Vec<usize> = (0..50).collect();
        assert_eq!(each(&jobs, |job| Ok(*job)).unwrap(), jobs);
        let failed = each(&jobs, |job| match job {
            3 => Err(invalid("three")),
            _ => Ok(*job),
        });
        assert_eq!(&*failed.unwrap_err().message, "three");
    }

    #[test]
    fn text_survives_as_an_aiv_literal() {
        assert_eq!(quoted("a\"b\\c\n\u{1e}é"), "\"a\\\"b\\\\c\\n\\u{1e}é\"");
    }
}
