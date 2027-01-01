//! Run the cases of a pure rule on OTP and on freestanding Linux ARM64 and
//! report every case that the two targets answer differently. The Kit writes
//! one standalone program for each case. It holds the case as Aiv literals and
//! prints the answer. The same source is compiled for both targets. Nothing
//! here widens what the native emitter accepts. Its refusal is the report.
//!
//! A verdict depends on its own case only. Each case is generated, checked and
//! run by itself, and whatever happens to it is written in its own row. One
//! container and one Erlang VM serve all cases, with a process for each.
//!
//! The program marks the moment when the rule has answered. Whatever ends it
//! later is a fault of this check and is never charged to the rule.
//!
//! A generated module imports at most one module of the project, and every name
//! it adds starts with a prefix that no project module has. So the check never
//! puts two names of the project into a scope where the project did not.
//!
//! Two different values of one type never print alike. A String is written with
//! its UTF-8 byte count, so its content is never read as structure. Everything
//! else uses fixed words and delimiters that the type decides.
use aiv_transition::show;
use super::{Case, Rule, Suite, invalid, read, rule};
use crate::{
    Diagnostic, arm64, backend, equations::names, operation::InterfaceType as Ty,
    operation::Sources, project, web,
};
use aiv_core::type_::PRELUDE_MODULE_NAME;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    fs,
    io::Write as _,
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
/// Writes an answer piece by piece. A line that starts with a dot is structure.
/// Any other line is the byte count of the text that follows it. Texts cost no
/// memory. A number is built digit by digit, 16 to 32 bytes for each, and an
/// ARM64 program frees nothing. So 900,000 numbers of seven digits fit in its
/// arena and 300,000 of nineteen do not. That ends as an unfinished case. Negative numbers keep their sign in
/// every step, so the smallest 64-bit Int never has to become positive.
const WRITER: &str = r#"line!Print s = print(s)

bool!Print v =
  v -> line(".true")
  _ -> line(".false")

int!Print v = line("." <> number(v))

string!Print s =
  _ = s |> text.bytes number line
  line(s)

number v =
  v < 0 -> "-" <> digits(0 - v / 10, digit(0 - v % 10))
  _ -> digits(v / 10, digit(v % 10))

digits n suffix =
  n == 0 -> suffix
  _ -> digits(n / 10, digit(n % 10) <> suffix)

digit n = case n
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
/// Start the wanted programs of a directory, four at once, each in a process of
/// its own. One that uses its 60 seconds of CPU gets status 152, which nothing
/// outside it can cause. The shell only starts them and records how each one
/// ended. A status file appears last, so a missing one means that the runner
/// ended first. Standard input is the Kit's hold on all of it. When it closes,
/// because the Kit let go or died, the whole process group is killed. Docker
/// can lose the close of a container that is just starting. So the Kit also
/// sends a line every second, and ten seconds without one end it too.
const INSIDE: &str = r#"export cases="$1" out="$2" work="$3"; shift 3
exec 3<&0
{ while timeout 10 sh -c "read -r line" <&3; do :; done; kill -KILL 0; } &
: > "$out/started"
{ printf '%s\n' "$@" | xargs -P 4 -I @ sh -c '
exec 3<&-
ulimit -S -t 60 && ulimit -H -t 65
"$cases/@" > "$work/@" 2> "$out/@.err"
status=$?
cp "$work/@" "$out/@.out" && echo "$status" > "$out/@.part" && mv "$out/@.part" "$out/@.status"
rm -f "$work/@"'; } < /dev/null &
wait $!
"#;
const OBSERVER: &str = include_str!("targets.escript");
/// Programs that are built at once. The two runners above also take four.
const WORKERS: usize = 4;
/// The bound of a whole run, building included. Each target has one half, so
/// cases that never end on the first leave time for the others on the second.
/// Each program has its own bound of CPU time or work, which the load of the
/// machine does not change.
const BOUND: Duration = Duration::from_secs(600);
/// How long a runner may take to end after the Kit lets go of it.
const GRACE: Duration = Duration::from_secs(10);
/// Linux ARM64 runs the programs itself. Every other system asks Docker.
const DIRECT: bool = cfg!(all(target_os = "linux", target_arch = "aarch64"));
/// The label of every container. Its value is the directory of the run that
/// made it.
const LABEL: &str = "aiv.check-targets";
/// A file in that directory, locked for as long as the Kit of the run lives.
const ALIVE: &str = "alive";
/// Items of one list that one generated function holds. The ARM64 frame ends
/// near 500 and a case may have more.
const ITEMS: usize = 64;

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

/// Every generated module of one case.
struct Harness<'a> {
    app: &'a project::Checked,
    /// Starts every name that the check adds.
    prefix: String,
    /// The modules that write an answer. They are the same for every case of an
    /// operation, so their names and text are too.
    writes: String,
    /// The modules of this case alone. One VM loads the modules of all cases.
    builds: String,
    /// The generated module for one purpose and one project module.
    homes: BTreeMap<(String, Option<String>), String>,
    modules: BTreeMap<String, Module>,
    /// The function that writes a type, by the full name of the type.
    writers: BTreeMap<String, (String, String)>,
    functions: usize,
}

#[derive(Default)]
struct Module {
    /// The one project module that it may name.
    project: Option<String>,
    uses: BTreeSet<String>,
    exports: BTreeSet<String>,
    code: String,
}

/// Values of a type are written and built beside the module that declares it.
/// None for a type of the prelude alone.
fn declared(ty: &Ty) -> Result<Option<&String>> {
    match ty {
        Ty::Named(_, module, _, args) if module == PRELUDE_MODULE_NAME => match args.first() {
            Some(item) => declared(item),
            None => Ok(None),
        },
        Ty::Named(_, module, ..) => Ok(Some(module)),
        _ => Err(unprintable(ty)),
    }
}

/// The type as Aiv spells it. With `full` each module keeps its whole path.
fn spelled(ty: &Ty, full: bool) -> Result<String> {
    let Ty::Named(_, module, name, args) = ty else {
        return Err(unprintable(ty));
    };
    if module != PRELUDE_MODULE_NAME {
        let module = if full { module } else { alias(module) };
        return Ok(format!("{module}.{name}"));
    }
    if args.is_empty() {
        return Ok(name.clone());
    }
    let args: Result<Vec<_>> = args.iter().map(|arg| spelled(arg, full)).collect();
    Ok(format!("{name}({})", args?.join(", ")))
}

impl<'a> Harness<'a> {
    fn new(app: &'a project::Checked, operation: usize, case: usize) -> Self {
        let taken = |prefix: &String| {
            let mut names = app.policies.keys();
            names.any(|module| alias(module).starts_with(prefix.as_str()))
        };
        let mut prefixes = (0..).map(|n| format!("aiv{n}_"));
        Self {
            app,
            prefix: prefixes.find(|prefix| !taken(prefix)).unwrap(),
            writes: format!("w{operation}"),
            builds: format!("c{case}"),
            homes: BTreeMap::new(),
            modules: BTreeMap::new(),
            writers: BTreeMap::new(),
            functions: 0,
        }
    }

    /// The generated module for this purpose that may name `project`.
    fn home(&mut self, purpose: &str, project: Option<&String>) -> String {
        let key = (purpose.to_string(), project.cloned());
        if let Some(name) = self.homes.get(&key) {
            return name.clone();
        }
        let mut name = format!("{}{purpose}_{}", self.prefix, self.homes.len());
        if purpose == self.builds {
            // The native layout sorts functions by the length of their module
            // name, as text, and 100 comes first. Arithmetic must stay within
            // 1 MiB of the end. The code that builds a large input is longer
            // than that and does none.
            name = format!("{name:_<100}");
        }
        let module = Module {
            project: project.cloned(),
            ..Module::default()
        };
        self.homes.insert(key, name.clone());
        self.modules.insert(name.clone(), module);
        name
    }

    /// The module that every other one writes with.
    fn writer(&mut self) -> String {
        let name = self.home(&self.writes.clone(), None);
        let module = self.modules.get_mut(&name).unwrap();
        if module.code.is_empty() {
            module.code = format!("{WRITER}\n");
            module.uses = ["aiv/console".into(), "aiv/text".into()].into();
            module.exports = ["line", "bool", "int", "string"].map(String::from).into();
        }
        name
    }

    /// Add a function to a module. `rest` starts after its name.
    fn define(&mut self, home: &str, name: &str, rest: &str) {
        let module = self.modules.get_mut(home).unwrap();
        writeln!(module.code, "{name}{rest}\n").unwrap();
        module.exports.insert(name.to_string());
    }

    fn function(&mut self) -> String {
        self.functions += 1;
        format!("{}f{}", self.prefix, self.functions)
    }

    /// A call from one generated module to a function of another or its own.
    fn call(&mut self, from: &str, to: &str, function: &str, given: &str) -> String {
        // A value is named without ().
        let given = match given.is_empty() {
            true => String::new(),
            false => format!("({given})"),
        };
        if from == to {
            return format!("{function}{given}");
        }
        let module = self.modules.get_mut(from).unwrap();
        module.uses.insert(to.to_string());
        format!("{to}.{function}{given}")
    }

    /// A parameter with its type where the body reads a field. P010 refuses any other.
    fn parameter(&self, name: &str, ty: &Ty) -> Result<String> {
        let custom = matches!(ty, Ty::Named(_, module, ..) if module != PRELUDE_MODULE_NAME);
        Ok(match custom && self.fields(ty)?.is_some() {
            true => format!("{name} {}", self.named(ty)?),
            false => name.to_string(),
        })
    }

    /// A type or constructor of the one project module that a generated module names.
    fn qualified(&self, module: &str, name: &str) -> String {
        match !names::prelude(name) {
            true => name.to_string(),
            false => format!("{}.{name}", alias(module)),
        }
    }

    fn named(&self, ty: &Ty) -> Result<String> {
        match ty {
            Ty::Named(_, module, name, _) => Ok(self.qualified(module, name)),
            _ => Err(unprintable(ty)),
        }
    }

    /// The expression as a value of its own. Calls inside calls are written as a
    /// chain, so the generated text never holds any.
    fn value(&mut self, home: &str, expression: String) -> String {
        let function = self.function();
        self.define(home, &function, &format!(" = {expression}"));
        function
    }

    fn custom(&self, module: &str, name: &str) -> Option<&aiv_core::ast::TypedCustomType> {
        let types = &self.app.modules.get(module)?.definitions.custom_types;
        types.iter().find(|t| t.name == name)
    }

    fn tags(&self, ty: &Ty) -> Result<Vec<String>> {
        let Ty::Named(_, module, name, _) = ty else {
            return Err(unprintable(ty));
        };
        let def = self.custom(module, name).ok_or_else(|| unprintable(ty))?;
        Ok(def
            .constructors
            .iter()
            .map(|c| c.name.to_string())
            .collect())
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

    /// A call, for the module `from`, that writes `value` of this type.
    fn write(&mut self, ty: &Ty, value: &str, from: &str) -> Result<String> {
        let base = self.writer();
        let key = spelled(ty, true)?;
        match key.as_str() {
            "String" => return Ok(self.call(from, &base, "string", value)),
            "Int" => return Ok(self.call(from, &base, "int", value)),
            "Bool" => return Ok(self.call(from, &base, "bool", value)),
            _ => {}
        }
        if let Some((home, function)) = self.writers.get(&key).cloned() {
            return Ok(self.call(from, &home, &function, value));
        }
        let home = self.home(&self.writes.clone(), declared(ty)?);
        let function = self.function();
        // Registered before its body, so a recursive record ends here.
        self.writers.insert(key, (home.clone(), function.clone()));
        self.written(ty, &home, &function)?;
        Ok(self.call(from, &home, &function, value))
    }

    fn line(&mut self, from: &str, structure: &str) -> String {
        let base = self.writer();
        self.call(from, &base, "line", &format!("\".{structure}\""))
    }

    /// A function that takes these steps in order. A long one goes on in the
    /// next function.
    fn steps(&mut self, home: &str, name: &str, parameters: &str, given: &str, steps: &[String]) {
        // One step alone belongs on the line of its equals sign.
        if let [only] = steps {
            self.define(home, name, &format!("!Print {parameters} = {only}"));
            return;
        }
        let (now, later) = steps.split_at(steps.len().min(7));
        let mut now: Vec<String> = now.iter().map(|step| format!("_ = {step}")).collect();
        let next = self.function();
        if later.is_empty() {
            let last = now.pop().unwrap();
            now.push(last.trim_start_matches("_ = ").to_string());
        } else {
            now.push(format!("{next}({given})"));
        }
        let body = now.join("\n  ");
        self.define(home, name, &format!("!Print {parameters} =\n  {body}"));
        if !later.is_empty() {
            self.steps(home, &next, parameters, given, later);
        }
    }

    fn written(&mut self, ty: &Ty, home: &str, function: &str) -> Result<()> {
        let Ty::Named(_, module, name, args) = ty else {
            return Err(unprintable(ty));
        };
        let (v, x, rest) = (
            format!("{}v", self.prefix),
            format!("{}x", self.prefix),
            format!("{}rest", self.prefix),
        );
        let whole = self.parameter(&v, ty)?;
        if module != PRELUDE_MODULE_NAME {
            let Some((_, fields)) = self.fields(ty)? else {
                let mut rows = format!("!Print {whole} = case {v}");
                for tag in self.tags(ty)? {
                    let line = self.line(home, &tag);
                    let tag = self.qualified(module, &tag);
                    write!(rows, "\n  {tag} -> {line}").unwrap();
                }
                self.define(home, function, &rows);
                return Ok(());
            };
            let mut steps = Vec::new();
            for (i, (label, field)) in fields.iter().enumerate() {
                let open = if i == 0 { "{" } else { "," };
                steps.push(self.line(home, &format!("{open}{label}:")));
                steps.push(self.write(field, &format!("{v}.{label}"), home)?);
            }
            steps.push(self.line(home, "}"));
            self.steps(home, function, &whole, &v, &steps);
            return Ok(());
        }
        let (each, item) = (
            self.function(),
            args.first().ok_or_else(|| unprintable(ty))?,
        );
        // Only a function that writes a record reads its fields.
        let one = x.clone();
        match name.as_str() {
            "Result" => {
                let steps = [
                    self.line(home, "Ok("),
                    self.write(item, &x, home)?,
                    self.line(home, ")"),
                ];
                self.steps(home, &each, &one, &x, &steps);
                let error = self.line(home, "Error");
                let rows = format!(
                    "!Print {whole} = case {v}\n  Ok({x}) -> {each}({x})\n  Error(_) -> {error}"
                );
                self.define(home, function, &rows);
            }
            // The rest is a tail call, so a long list needs no stack.
            "List" => {
                let all = self.function();
                let steps = [
                    self.write(item, &x, home)?,
                    self.line(home, ","),
                    format!("{all}({rest})"),
                ];
                let parameters = format!("{one} {}", self.parameter(&rest, ty)?);
                self.steps(home, &each, &parameters, &format!("{x}, {rest}"), &steps);
                let close = self.line(home, "]");
                let rows = format!(
                    "!Print {whole} = case {v}\n  [] -> {close}\n  [{x}, ..{rest}] -> {each}({x}, {rest})"
                );
                self.define(home, &all, &rows);
                let steps = [self.line(home, "["), format!("{all}({v})")];
                self.steps(home, function, &whole, &v, &steps);
            }
            _ => return Err(unprintable(ty)),
        }
        Ok(())
    }

    /// The case value as an Aiv expression for the module `from`. None when it
    /// does not fit the type. Each record and each part of a list is built by a
    /// function of its own, so an input has no size that the check adds.
    fn literal(&mut self, ty: &Ty, value: &Value, from: &str) -> Result<Option<String>> {
        let Ty::Named(_, module, name, args) = ty else {
            return Err(unprintable(ty));
        };
        if module != PRELUDE_MODULE_NAME {
            let home = self.home(&self.builds.clone(), Some(module));
            let body = if let Some((constructor, fields)) = self.fields(ty)? {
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
                    let Some(part) = self.literal(field, part, &home)? else {
                        return Ok(None);
                    };
                    parts.push(match fields.len() > 1 {
                        true => format!("{label}: {part}"),
                        false => part,
                    });
                }
                let constructor = self.qualified(module, &constructor);
                format!("{constructor}({})", parts.join(", "))
            } else {
                let tags = self.tags(ty)?;
                match tags.into_iter().find(|tag| value.as_str() == Some(tag)) {
                    Some(tag) => self.qualified(module, &tag),
                    None => return Ok(None),
                }
            };
            let function = self.function();
            self.define(&home, &function, &format!(" = {body}"));
            return Ok(Some(self.call(from, &home, &function, "")));
        }
        Ok(match (name.as_str(), args.as_slice(), value) {
            ("Bool", [], Value::Bool(b)) => Some(if *b { "True" } else { "False" }.into()),
            // Larger numbers than 64 bits keep their digits. Each compiler decides.
            ("Int", [], Value::Number(n)) if n.is_i64() || n.is_u64() => Some(n.to_string()),
            ("String", [], Value::String(s)) => Some(quoted(s)),
            ("Result", [_, _], Value::Null) => Some("Error(Nil)".into()),
            ("Result", [item, _], _) => {
                let item = self.literal(item, value, from)?;
                item.map(|item| self.value(from, format!("Ok({item})")))
            }
            ("List", [_], Value::Array(items)) if items.is_empty() => Some("[]".into()),
            ("List", [item], Value::Array(items)) => {
                let home = self.home(&self.builds.clone(), declared(item)?);
                let rest = format!("{}rest", self.prefix);
                let mut before: Option<String> = None;
                for part in items.chunks(ITEMS) {
                    let mut parts = Vec::new();
                    for value in part {
                        let Some(value) = self.literal(item, value, &home)? else {
                            return Ok(None);
                        };
                        parts.push(value);
                    }
                    // The part before takes this one as its rest in a tail call.
                    let list = format!("[{}, ..{rest}]", parts.join(", "));
                    let body = match &before {
                        Some(before) => format!("{before}({list})"),
                        None => list,
                    };
                    let function = self.function();
                    let head = format!(" {} = {body}", self.parameter(&rest, ty)?);
                    self.define(&home, &function, &head);
                    before = Some(function);
                }
                let before = before.unwrap();
                let whole = self.value(&home, format!("{before}([])"));
                Some(self.call(from, &home, &whole, ""))
            }
            ("Bool" | "Int" | "String" | "List", _, _) => None,
            _ => return Err(unprintable(ty)),
        })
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

/// One case as a project of its own.
struct Program {
    manifest: String,
    entry: String,
    modules: Sources,
}

/// The modules that call the rule with one case and write its answer, beside
/// the rule's own modules and what they import.
fn program(
    app: &project::Checked,
    sources: &Sources,
    (at, suite): (usize, &Suite),
    (i, case): (usize, &Case),
) -> Result<Program> {
    let rule: Rule = rule(
        app,
        &suite.operation,
        suite.actor.as_deref(),
        suite.author.as_deref(),
    )?;
    let (module, name) = rule.operation.split_once('.').unwrap();
    let fun = web::exported(app, module, name).unwrap();
    let ty = |t: &aiv_core::type_::Type| Ty::of(t, &mut BTreeMap::new());
    let mut harness = Harness::new(app, at, i);
    let writer = harness.writer();
    let entry = harness.home(&harness.builds.clone(), Some(&module.to_string()));
    let answer = format!("{}answer", harness.prefix);
    // The writers come first, so nothing about the case is in their names.
    let written = harness.write(&ty(&fun.return_type), &answer, &entry)?;
    let mut arguments = Vec::new();
    for (n, value) in rule.arguments(case)?.iter().enumerate() {
        let literal = harness.literal(&ty(&fun.arguments[n].type_), value, &entry)?;
        arguments.push(literal.ok_or_else(|| {
            invalid(format!(
                "{} · {} · {} does not match its Aiv type.",
                rule.operation, case.name, rule.parameters[n]
            ))
        })?);
    }
    let [start, answered, end] = ["aiv_targets", "answered", "end"]
        .map(|text| harness.call(&entry, &writer, "line", &format!("\"{text}\"")));
    let body = format!(
        "!Print =\n  _ = {start}\n  {answer} = {}.{name}({})\n  _ = {answered}\n  _ = {written}\n  {end}",
        alias(module),
        arguments.join(", ")
    );
    harness.define(&entry, "main", &body);

    let list = |names: &BTreeSet<String>| format!("{:?}", names.iter().collect::<Vec<_>>());
    let mut manifest = format!("entry = {entry:?}\n");
    let mut needed: Vec<String> = Vec::new();
    let mut modules = Sources::new();
    for (name, module) in harness.modules {
        let mut uses = module.uses;
        uses.extend(module.project.clone());
        needed.extend(module.project);
        let prints = module.code.contains("!Print");
        write!(
            manifest,
            "[modules.{name:?}]\nexports = {}\nimports = {}\ngrants = {}\n",
            list(&module.exports),
            list(&uses),
            if prints { "[\"Print\"]" } else { "[]" }
        )
        .unwrap();
        modules.insert(name, module.code);
    }
    while let Some(name) = needed.pop() {
        let Some(policy) = app.policies.get(&name) else {
            continue;
        };
        if modules.contains_key(&name) {
            continue;
        }
        needed.extend(policy.imports.iter().cloned());
        modules.insert(name.clone(), sources[&name].clone());
        write!(
            manifest,
            "[modules.{name:?}]\nexports = {}\nimports = {}\ngrants = {}\n",
            list(&policy.exports),
            list(&policy.imports),
            list(&policy.grants)
        )
        .unwrap();
        if let Some(calls) = &policy.calls {
            writeln!(manifest, "calls = {}", list(calls)).unwrap();
        }
    }
    Ok(Program {
        manifest,
        entry,
        modules,
    })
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
    /// The rule ended the program before it answered. An exit status on ARM64
    /// and the reason of the exception on OTP.
    Stopped(Value, String),
    /// Something else ended it. This says nothing about the rule.
    Unfinished(String),
    /// What two runs printed when neither is the beginning of the other. A pure
    /// rule has one answer, so the target is wrong.
    Unstable(Vec<u8>, Vec<u8>),
}

fn shown(key: &str, bytes: &[u8]) -> Value {
    match std::str::from_utf8(bytes) {
        Ok(text) => json!({key:text}),
        Err(_) => {
            let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            json!({format!("{key}_hex"):hex})
        }
    }
}

/// The answer in the output of a program, or the part of it that is there.
fn printed(out: &[u8]) -> Value {
    let rest = out.strip_prefix(START);
    let rest = rest.and_then(|out| out.strip_prefix(ANSWERED));
    let rest = rest.unwrap_or(out);
    match answer(rest) {
        Some(answer) => shown("answer", &answer),
        None => shown("cut", rest),
    }
}

impl Outcome {
    fn report(&self) -> Value {
        match self {
            Self::Answer(answer) => shown("answer", answer),
            Self::Stopped(status, said) => json!({"stopped":status,"stderr":said}),
            Self::Unfinished(reason) => json!({"unfinished":reason}),
            Self::Unstable(first, second) => json!({"two_runs":[printed(first),printed(second)]}),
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

/// How a program ended.
enum End {
    Clean,
    /// In a way that only the program itself can cause.
    Own(Value),
    /// At a limit that counts the program alone.
    Limit(String),
    /// By anything else, perhaps by what another case used up.
    Outside(String),
}

/// Read the status file of a runner. None when it holds no whole status.
fn ended(target: Target, status: &str) -> Option<End> {
    let status = status.trim_end();
    if status.is_empty() {
        return None;
    }
    if status == "0" {
        return Some(End::Clean);
    }
    if target == Target::Otp {
        return Some(match status.strip_prefix("error ") {
            Some(reason) => End::Own(json!(reason)),
            None if status.starts_with("limit ") => End::Limit(status.to_string()),
            None => End::Outside(status.to_string()),
        });
    }
    Some(match status.parse::<i32>().ok()? {
        // A halt or a fault of the ARM64 code. Halt 121 is a failed write, and
        // the programs write to one area.
        own @ (117..=120 | 122 | 123 | 132 | 133 | 135 | 136 | 139) => End::Own(json!(own)),
        152 => End::Limit("limit of 60 seconds of CPU".into()),
        other => End::Outside(format!("exit {other}")),
    })
}

/// What a run says about the rule. None when the program never started.
fn outcome(out: &[u8], end: End, said: &str) -> Option<Outcome> {
    let out = out.strip_prefix(START)?;
    let how = match &end {
        End::Clean => "a clean exit".to_string(),
        End::Own(status) => format!("a stop with {status}"),
        End::Limit(reason) | End::Outside(reason) => reason.clone(),
    };
    let unfinished = |what: &str| {
        let reason = format!("{how} {what} {said}");
        Outcome::Unfinished(reason.trim().to_string())
    };
    let Some(out) = out.strip_prefix(ANSWERED) else {
        return Some(match end {
            End::Own(status) => Outcome::Stopped(status, said.to_string()),
            _ => unfinished("before the rule answered."),
        });
    };
    Some(match (answer(out), end) {
        (Some(answer), End::Clean) => Outcome::Answer(answer),
        (Some(_), _) => unfinished("after the whole answer. Only a clean exit is missing."),
        (None, _) => unfinished("while the answer was printed. Its end is missing."),
    })
}

/// Run a command until the deadline. Its exit status, without one after that,
/// and the first line of its standard error. The Kit holds the standard input
/// open and sends a line every second while it waits. Every runner ends itself
/// when that closes, so it ends with the Kit too, even if a signal kills it.
fn execute(mut command: Command, dir: &Path, deadline: Instant) -> Result<(Option<i32>, String)> {
    let err = dir.join("stderr");
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(fs::File::create(dir.join("stdout"))?)
        .stderr(fs::File::create(&err)?)
        .spawn()
        .map_err(|e| Diagnostic::project("B001", format!("Could not start {command:?} · {e}")))?;
    let mut hold = child.stdin.take();
    let mut sent = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status.code().filter(|_| hold.is_some());
        }
        if Instant::now() >= deadline {
            hold = None;
        }
        if sent.elapsed() >= Duration::from_secs(1) {
            sent = Instant::now();
            // A runner that has ended reads nothing. The next turn sees that.
            let _ = hold.as_mut().map(|hold| hold.write_all(b"\n"));
        }
        if Instant::now() >= deadline + GRACE {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        thread::sleep(Duration::from_millis(10));
    };
    Ok((status, first_line(&err)))
}

fn first_line(path: &Path) -> String {
    let said = fs::read(path).unwrap_or_default();
    let said = String::from_utf8_lossy(&said);
    said.lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(200)
        .collect()
}

/// What the check knows about one case on one target, or why its program could
/// not be built or started.
type Judged = Result<Outcome>;

/// What one run of a case left behind.
struct Run {
    judged: Judged,
    printed: Vec<u8>,
    /// The case answered or ended by itself, or it ran alone.
    last: bool,
}

/// Start one runner for these programs and read what each one left behind. An
/// error means that the runner did not start, so no program did.
fn batch(
    target: Target,
    stage: &Path,
    deadline: Instant,
    wanted: &[usize],
) -> Result<BTreeMap<usize, Run>> {
    let temp = tempfile::tempdir_in(stage)?;
    let (out, work) = (temp.path().join("out"), temp.path().join("work"));
    fs::create_dir(&out)?;
    fs::create_dir(&work)?;
    let mut command = match target {
        Target::Otp => {
            let mut command = aivlang::beam_command("escript", &[]);
            command.env_remove("ERL_LIBS").current_dir(&out);
            let modules = stage.join("modules");
            command.arg(modules.join("targets.escript")).arg(modules);
            command
        }
        Target::Arm64 => runner(stage, &out, &work)?,
    };
    command.args(wanted.iter().map(usize::to_string));
    let (status, said) = execute(command, temp.path(), deadline)?;
    let code = match target {
        Target::Otp => "B001",
        Target::Arm64 => "N007",
    };
    if !out.join("started").exists() {
        let status = status.map_or(
            "still not started at the bound of the check".into(),
            |status| format!("exit {status}"),
        );
        let what = match target {
            Target::Otp => format!("OTP did not start · {status} · {said}"),
            Target::Arm64 => format!(
                "The runner for Linux ARM64 did not start · {status} · {said} · It needs Docker with {IMAGE} already cached, or Linux ARM64 itself."
            ),
        };
        return Err(Diagnostic::project(code, what));
    }
    let mut found = BTreeMap::new();
    for i in wanted {
        let file = |kind: &str| out.join(format!("{i}.{kind}"));
        let status = fs::read_to_string(file("status")).unwrap_or_default();
        let (printed, said) = (
            fs::read(file("out")).unwrap_or_default(),
            first_line(&file("err")),
        );
        let (judged, own) = match ended(target, &status) {
            None => {
                let why = "The runner ended before this case did.".into();
                (Ok(Outcome::Unfinished(why)), false)
            }
            Some(end) => {
                let own = matches!(end, End::Own(_) | End::Limit(_));
                let judged = outcome(&printed, end, &said).ok_or_else(|| {
                    let status = status.trim_end();
                    let what = "The program of this case did not print its first line";
                    Diagnostic::project(code, format!("{what} · {status} · {said}"))
                });
                (judged, own || wanted.len() == 1)
            }
        };
        let run = Run {
            last: own || matches!(judged, Ok(Outcome::Answer(_))),
            judged,
            printed,
        };
        found.insert(*i, run);
    }
    Ok(found)
}

/// Run all cases together. Each one that something else may have ended runs
/// again alone, so no case gets its row from what another did or used up. A
/// start that failed says nothing about any case, so it gets a second try.
/// Nothing starts after the deadline. Beside the rows this gives every case
/// that ran twice, with the end of its first run.
fn settle(
    wanted: &[usize],
    deadline: Instant,
    mut batch: impl FnMut(&[usize]) -> Result<BTreeMap<usize, Run>>,
) -> (BTreeMap<usize, Judged>, BTreeMap<usize, String>) {
    let late = || Instant::now() >= deadline;
    let mut start = |wanted: &[usize]| match batch(wanted) {
        Err(_) if !late() => batch(wanted),
        done => done,
    };
    let (mut found, mut twice) = (BTreeMap::new(), BTreeMap::new());
    if wanted.is_empty() {
        return (found, twice);
    }
    let runs = match start(wanted) {
        Ok(runs) => runs,
        Err(d) => {
            let none = || Diagnostic::project(&d.code, format!("No program ran. {}", d.message));
            found.extend(wanted.iter().map(|i| (*i, Err(none()))));
            return (found, twice);
        }
    };
    for (i, run) in runs {
        if run.last {
            found.insert(i, run.judged);
            continue;
        }
        let first = match &run.judged {
            Ok(Outcome::Unfinished(why)) => why.clone(),
            Ok(other) => other.report().to_string(),
            Err(d) => d.message.to_string(),
        };
        let unfinished = |why: String| Ok(Outcome::Unfinished(format!("{first} · {why}")));
        let judged = if late() {
            unfinished(format!(
                "It did not run again alone, because the check has {} seconds for this target.",
                BOUND.as_secs() / 2
            ))
        } else {
            match start(&[i]) {
                Err(d) => unfinished(format!("It could not run again alone. {}", d.message)),
                Ok(mut second) => {
                    let second = second.remove(&i).unwrap();
                    twice.insert(i, first);
                    let (a, b) = (run.printed, second.printed);
                    match a.starts_with(&b) || b.starts_with(&a) {
                        true => second.judged,
                        false => Ok(Outcome::Unstable(a, b)),
                    }
                }
            }
        };
        found.insert(i, judged);
    }
    (found, twice)
}

/// The programs run directly on Linux ARM64. Elsewhere one container runs them,
/// with the flags of bench/arm64/portable.sh. It writes to memory first, since
/// a shared directory is slow for many short lines.
fn runner(stage: &Path, out: &Path, work: &Path) -> Result<Command> {
    let cases = &stage.join("cases");
    let mut command;
    if DIRECT {
        command = Command::new("sh");
        command.args(["-c", INSIDE, "sh"]).args([cases, out, work]);
    } else {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(out, fs::Permissions::from_mode(0o777))?;
        }
        command = Command::new("docker");
        command.args(["run", "--rm", "-i", "--pull=never"]);
        command.args(["--label", &format!("{LABEL}={}", stage.display())]);
        command.args(["--platform", "linux/arm64"]);
        command.args(["--network", "none", "--read-only", "--user", "10002:10002"]);
        command.args(["--cap-drop", "ALL", "--security-opt", "no-new-privileges"]);
        command.args(["--tmpfs", "/work:mode=1777", "--mount"]);
        command.arg(format!(
            "type=bind,src={},dst=/cases,readonly",
            cases.display()
        ));
        command.args([
            "--mount",
            &format!("type=bind,src={},dst=/out", out.display()),
        ]);
        command.args(["--entrypoint", "/bin/sh", IMAGE, "-c", INSIDE, "sh"]);
        command.args(["/cases", "/out", "/work"]);
    }
    // A terminal sends Ctrl-C to the whole group of the Kit. The shell kills
    // its own group. Docker's client must not die between creating a container
    // and starting it, so it learns that the Kit is gone from its input alone.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    Ok(command)
}

/// Whether the Kit of another run is gone. It locks a file in the directory of
/// its run until it ends. A directory that this user may not read is no proof.
fn gone(run: &Path) -> bool {
    match fs::File::open(run.join(ALIVE)) {
        Ok(file) => file.try_lock().is_ok(),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Remove the containers that this run or a dead one left. Docker creates a
/// container before it starts it and `--rm` waits for its end, so a client that
/// is killed in between leaves one that never starts. One of another run that
/// is running is never touched. It ends when its own input closes.
fn sweep(stage: &Path) {
    if DIRECT {
        return;
    }
    let ask = |args: &[&str]| {
        let mut command = Command::new("docker");
        command.args(args);
        // The grace period is all that Docker has to reply.
        let _ = execute(command, stage, Instant::now());
        fs::read_to_string(stage.join("stdout")).unwrap_or_default()
    };
    let (filter, format) = (
        format!("label={LABEL}"),
        format!("{{{{.ID}}}} {{{{.Label \"{LABEL}\"}}}}"),
    );
    let listed = ask(&["ps", "-a", "--filter", &filter, "--format", &format]);
    let (mut own, mut dead) = (vec!["rm", "-f"], vec!["rm"]);
    for (id, run) in listed.lines().filter_map(|row| row.split_once(' ')) {
        let run = Path::new(run);
        if run == stage {
            own.push(id);
        } else if gone(run) {
            dead.push(id);
        }
    }
    if own.len() > 2 {
        ask(&own);
    }
    if dead.len() > 1 {
        ask(&dead);
    }
}

/// The modules of one case as Erlang loads them.
struct Built {
    modules: Vec<(String, String)>,
    entry: String,
}

/// Check one case as a project of its own and build it for both targets.
fn build(program: &Program, stage: &Path, i: usize) -> Result<Built> {
    let app = project::check_config(&program.manifest, &mut program.modules.clone(), &Default::default())?;
    let temp = tempfile::tempdir_in(stage)?;
    fs::rename(
        arm64::build(temp.path(), &app)?,
        stage.join("cases").join(i.to_string()),
    )?;
    let modules = app.modules.values().chain(app.builtins.values());
    let mut modules: Vec<_> = modules
        .map(|module| (backend::beam_name(&module.name), backend::generate(module, &app.effects)))
        .collect();
    modules.push(("aiv_rt".into(), aiv_runtime::RUNTIME.into()));
    modules.push(("aiv_value".into(), aiv_runtime::VALUE.into()));
    modules.push(("aiv_json".into(), aiv_json::BEAM.into()));
    modules.push(("aiv_search".into(), aiv_json::SEARCH.into()));
    Ok(Built {
        modules,
        entry: backend::beam_name(&program.entry),
    })
}

/// Do every job, a few at once, and keep their order.
fn each<T: Sync, R: Send>(jobs: &[T], run: impl Fn(usize, &T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(BTreeMap::new());
    thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { break };
                    let result = run(i, job);
                    done.lock().unwrap().insert(i, result);
                }
            });
        }
    });
    done.into_inner().unwrap().into_values().collect()
}

/// What OTP and then ARM64 did with one case, or why it never ran.
type Pair = Result<(Outcome, Outcome)>;
/// A case that ran twice, on which target and how its first run ended.
type Twice = (usize, &'static str, String);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    Agree,
    Differ,
    Unfinished,
}

/// Targets agree when both gave the same answer. A stop is no answer, so two
/// stops differ. A target that gave two answers differs from any other. A case
/// that the check could not finish has no verdict.
fn verdict(judged: &Pair) -> Verdict {
    match judged {
        Ok((Outcome::Unstable(..), _) | (_, Outcome::Unstable(..))) => Verdict::Differ,
        Err(_) | Ok((Outcome::Unfinished(_), _) | (_, Outcome::Unfinished(_))) => {
            Verdict::Unfinished
        }
        Ok((Outcome::Answer(a), Outcome::Answer(b))) if a == b => Verdict::Agree,
        Ok(_) => Verdict::Differ,
    }
}

/// Both targets for every program, and the cases that ran twice. ARM64 goes
/// first, so a case that it refuses costs no run on OTP.
fn judge(programs: Vec<Result<Program>>) -> Result<(Vec<Pair>, Vec<Twice>)> {
    let start = Instant::now();
    let temp = tempfile::tempdir()?;
    let stage = temp.path();
    let alive = fs::File::create(stage.join(ALIVE))?;
    alive.lock()?;
    let modules = stage.join("modules");
    fs::create_dir(stage.join("cases"))?;
    fs::create_dir(&modules)?;
    let built = each(&programs, |i, program| match program {
        Ok(program) => build(program, stage, i).map(Some),
        Err(_) => Ok(None),
    });
    let mut cases = String::new();
    for (i, built) in built.iter().enumerate() {
        let Ok(Some(built)) = built else { continue };
        let names: Vec<_> = built
            .modules
            .iter()
            .map(|(n, _)| format!("'{n}'"))
            .collect();
        let (entry, names) = (&built.entry, names.join(","));
        writeln!(cases, "{{{i},'{entry}',[{names}]}}.").unwrap();
        for (name, source) in &built.modules {
            fs::write(modules.join(format!("{name}.erl")), source)?;
        }
    }
    fs::write(modules.join("cases"), cases)?;
    fs::write(modules.join("targets.escript"), OBSERVER)?;
    let ready: Vec<usize> = (0..built.len())
        .filter(|i| matches!(built[*i], Ok(Some(_))))
        .collect();
    let deadline = start + BOUND / 2;
    let (mut arm64, twice) = settle(&ready, deadline, |wanted| {
        batch(Target::Arm64, stage, deadline, wanted)
    });
    let mut again: Vec<_> = twice
        .into_iter()
        .map(|(i, why)| (i, "arm64", why))
        .collect();
    if !ready.is_empty() {
        sweep(stage);
    }
    let ran: Vec<usize> = ready.into_iter().filter(|i| arm64[i].is_ok()).collect();
    let deadline = start + BOUND;
    let (mut otp, twice) = settle(&ran, deadline, |wanted| {
        batch(Target::Otp, stage, deadline, wanted)
    });
    again.extend(twice.into_iter().map(|(i, why)| (i, "otp", why)));
    let rows = programs.into_iter().zip(built).enumerate();
    let judged = rows.map(|(i, (program, built))| {
        program?;
        built?;
        let arm64 = arm64.remove(&i).unwrap()?;
        let otp = match otp.remove(&i).unwrap() {
            // Two answers of one target need no other to be a finding.
            Err(d) if matches!(arm64, Outcome::Unstable(..)) => Outcome::Unfinished(d.message.to_string()),
            otp => otp?,
        };
        Ok((otp, arm64))
    });
    Ok((judged.collect(), again))
}

pub(crate) fn run(args: &Args, sources: &mut Sources) -> Result<()> {
    *sources = project::load(&args.path)?;
    let original = project::config(&args.path)?;
    let beside = project::Beside::read(&args.path)?;
    let app = project::check_config(&original, &mut sources.clone(), &beside)?;
    app.corrections.apply_to(sources);
    let (suites, digest) = read(&args.cases)?;
    let mut names: Vec<(&Suite, &Case)> = Vec::new();
    let mut programs = Vec::new();
    for (at, suite) in suites.iter().enumerate() {
        for case in &suite.cases {
            let place = (at, suite);
            programs.push(program(&app, sources, place, (names.len(), case)));
            names.push((suite, case));
        }
    }
    let (mut judged, again) = judge(programs)?;
    let results: Vec<Value> = names
        .iter()
        .zip(&judged)
        .map(|((suite, case), judged)| {
            let verdict = match verdict(judged) {
                Verdict::Agree => "agree",
                Verdict::Differ => "differ",
                Verdict::Unfinished => "unfinished",
            };
            json!({"operation":suite.operation,"case":case.name,"verdict":verdict})
        })
        .collect();
    let rows = |wanted: Verdict| -> Vec<Value> {
        let rows = names.iter().zip(&judged);
        rows.filter(|(_, judged)| verdict(judged) == wanted)
            .map(|((suite, case), judged)| match judged {
                Ok((otp, arm64)) => {
                    json!({"operation":suite.operation,"case":case,"otp":otp.report(),"arm64":arm64.report()})
                }
                Err(d) => {
                    json!({"operation":suite.operation,"case":case,"error":{"code":d.code,"message":d.message}})
                }
            })
            .collect()
    };
    let (differences, unfinished) = (rows(Verdict::Differ), rows(Verdict::Unfinished));
    let stopped = |pick: fn(&(Outcome, Outcome)) -> &Outcome| {
        let ran = judged.iter().flatten().map(pick);
        ran.filter(|outcome| matches!(outcome, Outcome::Stopped(..)))
            .count()
    };
    let ran_twice: Vec<Value> = again
        .into_iter()
        .map(|(i, target, first)| {
            let (suite, case) = names[i];
            json!({"operation":suite.operation,"case":case.name,"target":target,"first_run":first})
        })
        .collect();
    let report = json!({"ok":differences.is_empty() && unfinished.is_empty(),
        "targets":["otp","aarch64-linux"],
        "cases":names.len(),"cases_sha256":digest,
        "stopped":{"otp":stopped(|pair| &pair.0),"arm64":stopped(|pair| &pair.1)},
        "results":results,"differences":differences,"unfinished":unfinished,"ran_twice":ran_twice,
        "limit":"Agreement covers these cases only."});
    let count = names.len();
    let (code, said, found) = if let Some(first) = differences.first() {
        let others = match unfinished.len() {
            0 => String::new(),
            n => format!(" {n} more have no verdict."),
        };
        (
            "N006",
            format!(
                "OTP and Linux ARM64 do not give one and the same answer on {} of {count} cases.{others}",
                differences.len()
            ),
            first,
        )
    } else if let Some(first) = unfinished.first() {
        // When every case fails alike, the first diagnostic keeps its code and
        // the place that it points at. The rows still name each case.
        let same =
            |other: &Pair| matches!((&judged[0], other), (Err(a), Err(b)) if a.code == b.code);
        if judged.iter().all(same) {
            let mut error = judged.swap_remove(0).unwrap_err();
            error.details = Some(Box::new(report));
            return Err(error);
        }
        (
            "N008",
            format!(
                "The check itself did not finish {} of {count} cases.",
                unfinished.len()
            ),
            first,
        )
    } else {
        show::json(&report);
        return Ok(());
    };
    let mut place = found.clone();
    let case = place["case"]["name"].take();
    let what = match place.get("error") {
        Some(error) => format!("{} {}", error["code"], error["message"]),
        None => format!("OTP {}, ARM64 {}", place["otp"], place["arm64"]),
    };
    let mut error = Diagnostic::project(
        code,
        format!(
            "{said} First · {} · {} · {what}.",
            place["operation"].as_str().unwrap(),
            case.as_str().unwrap(),
        ),
    );
    error.details = Some(Box::new(report));
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ran(target: Target, out: &str, status: &str) -> Outcome {
        outcome(out.as_bytes(), ended(target, status).unwrap(), "").unwrap()
    }

    fn text(answer: &str) -> Outcome {
        Outcome::Answer(answer.into())
    }

    #[test]
    fn only_the_rule_is_charged_with_a_stop() {
        let stopped = |status| Outcome::Stopped(status, String::new());
        let before = "aiv_targets\n";
        for status in [117, 118, 119, 120, 122, 123, 139] {
            let found = ran(Target::Arm64, before, &status.to_string());
            assert_eq!(found, stopped(json!(status)));
        }
        let found = ran(Target::Otp, before, "error badarith");
        assert_eq!(found, stopped(json!("badarith")));
        // A kill, a limit, a runner's own status, or an end without an answer.
        for status in ["152", "137", "125", "255", "121", "0"] {
            let found = ran(Target::Arm64, before, status);
            assert!(matches!(found, Outcome::Unfinished(_)), "{found:?}");
        }
        for status in ["limit of 512 MiB of memory", "0"] {
            let found = ran(Target::Otp, before, status);
            assert!(matches!(found, Outcome::Unfinished(_)), "{found:?}");
        }
    }

    #[test]
    fn an_unfinished_case_says_what_is_missing() {
        let said = |out: &str, status| match ran(Target::Arm64, out, status) {
            Outcome::Unfinished(reason) => reason,
            other => panic!("{other:?}"),
        };
        let answered = |rest: &str| format!("aiv_targets\nanswered\n{rest}");
        assert_eq!(
            said(&answered(".[\n5\nhel"), "120"),
            "a stop with 120 while the answer was printed. Its end is missing."
        );
        assert_eq!(
            said(&answered(".[\n.]\nend\n"), "255"),
            "exit 255 after the whole answer. Only a clean exit is missing."
        );
        assert_eq!(
            said("aiv_targets\n", "255"),
            "exit 255 before the rule answered."
        );
    }

    #[test]
    fn a_program_that_never_started_has_no_outcome() {
        for (out, status) in [("", "255"), ("", "0"), ("aiv_tar", "137")] {
            let end = ended(Target::Arm64, status).unwrap();
            assert_eq!(outcome(out.as_bytes(), end, ""), None);
        }
        assert!(ended(Target::Arm64, "").is_none());
        assert!(ended(Target::Otp, "").is_none());
    }

    #[test]
    fn only_the_same_answer_on_both_targets_agrees() {
        let stop = || Outcome::Stopped(json!(123), String::new());
        let cut = || Outcome::Unfinished(String::new());
        let of = |otp, arm64| verdict(&Ok((otp, arm64)));
        assert_eq!(of(text("x"), text("x")), Verdict::Agree);
        assert_eq!(of(text("x"), text("y")), Verdict::Differ);
        assert_eq!(of(text("x"), stop()), Verdict::Differ);
        assert_eq!(of(stop(), stop()), Verdict::Differ);
        assert_eq!(of(text("x"), cut()), Verdict::Unfinished);
        assert_eq!(of(cut(), stop()), Verdict::Unfinished);
        assert_eq!(of(cut(), cut()), Verdict::Unfinished);
        assert_eq!(verdict(&Err(invalid("x"))), Verdict::Unfinished);
        // Two answers of one target are a finding, whatever the other one did.
        let two = || Outcome::Unstable("y".into(), "x".into());
        for other in [text("x"), stop(), cut(), two()] {
            assert_eq!(of(other, two()), Verdict::Differ);
        }
        assert_eq!(of(two(), text("x")), Verdict::Differ);
    }

    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(60)
    }

    fn answers(answer: &str) -> Run {
        Run {
            judged: Ok(text(answer)),
            printed: format!("aiv_targets\nanswered\n.{answer}\nend\n").into(),
            last: true,
        }
    }

    /// Something ended it from outside after it had printed this.
    fn killed(printed: &str) -> Run {
        Run {
            judged: Ok(Outcome::Unfinished("exit 137".into())),
            printed: printed.into(),
            last: false,
        }
    }

    #[test]
    fn a_runner_that_ends_early_loses_no_other_case() {
        // Case 2 ends every runner that it is in. Only 0 had finished by then.
        let mut runs = Vec::new();
        let (found, twice) = settle(&[0, 1, 2, 3], soon(), |wanted| {
            runs.push(wanted.to_vec());
            let run = |i: &usize| match wanted.len() == 1 && *i != 2 || *i == 0 {
                true => (*i, answers(&i.to_string())),
                false => (*i, killed("")),
            };
            Ok(wanted.iter().map(run).collect())
        });
        assert_eq!(runs, [vec![0, 1, 2, 3], vec![1], vec![2], vec![3]]);
        for i in [0, 1, 3] {
            assert_eq!(*found[&i].as_ref().unwrap(), text(&i.to_string()));
        }
        assert!(matches!(found[&2], Ok(Outcome::Unfinished(_))));
        let first = "exit 137".to_string();
        assert_eq!(twice, [1, 2, 3].map(|i| (i, first.clone())).into());
    }

    #[test]
    fn two_runs_that_contradict_each_other_are_no_answer() {
        let twice = |first: &str, second: Run| {
            let mut runs = [killed(first), second].into_iter();
            let (mut found, twice) =
                settle(&[0], soon(), |_| Ok([(0, runs.next().unwrap())].into()));
            assert_eq!(twice.len(), 1);
            found.remove(&0).unwrap().unwrap()
        };
        let before = "aiv_targets\nanswered\n";
        // The same answer, the beginning of it, and nothing.
        for first in [".12\nend\n", ".12\nen", ".1", ""] {
            assert_eq!(
                twice(&format!("{before}{first}"), answers("12")),
                text("12")
            );
        }
        // A shorter number is another number. A part can be wrong already.
        for (first, shown) in [
            (".1\nend\n", json!({"answer":"1"})),
            (".7", json!({"cut":".7"})),
        ] {
            let found = twice(&format!("{before}{first}"), answers("12"));
            let runs = json!({"two_runs":[shown, {"answer":"12"}]});
            assert_eq!(found.report(), runs);
            assert_eq!(verdict(&Ok((text("12"), found))), Verdict::Differ);
        }
        let end = Outcome::Unfinished("exit 137".into());
        assert_eq!(twice(before, killed("aiv_targets\n")), end);
    }

    #[test]
    fn a_refused_second_run_does_not_deny_the_first() {
        let (found, twice) = settle(&[0, 1], soon(), |wanted| match wanted.len() {
            1 => Err(Diagnostic::project("N007", "refused")),
            _ => Ok([(0, answers("x")), (1, killed(""))].into()),
        });
        assert_eq!(*found[&0].as_ref().unwrap(), text("x"));
        let why = "exit 137 · It could not run again alone. refused".to_string();
        assert_eq!(*found[&1].as_ref().unwrap(), Outcome::Unfinished(why));
        assert!(twice.is_empty());
    }

    #[test]
    fn a_failed_start_gets_a_second_try_and_no_third() {
        let none = || Err(Diagnostic::project("N007", "none"));
        for (fails, answered) in [(1, true), (2, false)] {
            let mut starts = 0;
            let (found, _) = settle(&[0, 1], soon(), |wanted| {
                starts += 1;
                if starts <= fails {
                    return none();
                }
                Ok(wanted.iter().map(|i| (*i, answers("x"))).collect())
            });
            assert_eq!(starts, 2);
            for judged in found.values() {
                match judged {
                    Ok(answer) => assert!(answered && *answer == text("x")),
                    Err(d) => assert!(!answered && &*d.message == "No program ran. none"),
                }
            }
        }
    }

    #[test]
    fn nothing_starts_after_the_bound() {
        let mut starts = 0;
        let (found, _) = settle(&[0, 1, 2], Instant::now(), |_| {
            starts += 1;
            Ok([(0, answers("x")), (1, killed("")), (2, killed(""))].into())
        });
        assert_eq!(starts, 1);
        assert_eq!(*found[&0].as_ref().unwrap(), text("x"));
        for i in [1, 2] {
            assert!(
                matches!(&found[&i], Ok(Outcome::Unfinished(why)) if why.contains("300 seconds"))
            );
        }
    }

    /// Fail instead of waiting for ever. A runner that is left behind ends
    /// with the tests, since that closes its input.
    fn within<T: Send + 'static>(limit: Duration, run: impl FnOnce() -> T + Send + 'static) -> T {
        let (done, wait) = std::sync::mpsc::channel();
        thread::spawn(move || done.send(run()));
        wait.recv_timeout(limit)
            .expect("It goes on after its limit")
    }

    #[cfg(unix)]
    #[test]
    fn a_runner_ends_when_the_kit_lets_go() {
        // It waits for its standard input to close, as every runner does.
        let ended = within(GRACE, || {
            let dir = tempfile::tempdir().unwrap();
            let mut command = Command::new("sh");
            command.args(["-c", "cat > /dev/null; echo released >&2"]);
            let deadline = Instant::now() + Duration::from_millis(200);
            execute(command, dir.path(), deadline).unwrap()
        });
        assert_eq!(ended, (None, "released".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn a_runner_hears_from_the_kit_while_it_works() {
        let ended = within(GRACE, || {
            let dir = tempfile::tempdir().unwrap();
            let mut command = Command::new("sh");
            command.args(["-c", "read -r a && read -r b && echo heard >&2"]);
            execute(command, dir.path(), soon()).unwrap()
        });
        assert_eq!(ended, (Some(0), "heard".to_string()));
    }

    /// Prepare one Erlang function as if it were the program of a case.
    fn erlang_case(main: &str) -> tempfile::TempDir {
        let stage = tempfile::tempdir().unwrap();
        let modules = stage.path().join("modules");
        fs::create_dir(&modules).unwrap();
        let write = |file: &str, text: &str| fs::write(modules.join(file), text).unwrap();
        write("targets.escript", OBSERVER);
        write("cases", "{0,'planted',['aiv_rt','aiv_value','planted']}.");
        write("aiv_rt.erl", aiv_runtime::RUNTIME);
        write("aiv_value.erl", aiv_runtime::VALUE);
        let head = "-module(planted).\n-export([main/0]).\nmain() ->";
        write("planted.erl", &format!("{head} {main}.\n"));
        stage
    }

    fn erlang(main: &str, time: Duration) -> Result<BTreeMap<usize, Run>> {
        let stage = erlang_case(main);
        batch(Target::Otp, stage.path(), Instant::now() + time, &[0])
    }

    /// It does no work, so no limit of its own ends it. Without the hold it
    /// would sleep until the Kit kills it, and for ever if the Kit is gone.
    #[test]
    fn otp_ends_when_the_kit_lets_go() {
        // Wait for the case itself. Closing the pipe while OTP is starting
        // would test neither the program nor the runner's response to EOF.
        let stage = erlang_case(r#"ok = file:write_file("waiting", <<>>), timer:sleep(infinity)"#);
        let modules = stage.path().join("modules");
        let mut child = aivlang::beam_command("escript", &[])
            .env_remove("ERL_LIBS")
            .current_dir(stage.path())
            .arg(modules.join("targets.escript"))
            .arg(&modules)
            .arg("0")
            .stdin(Stdio::piped())
            .spawn()
            .expect("OTP must start");
        let mut until = soon();
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(child.stdin.is_none(), "OTP exited before EOF: {status}");
                assert_eq!(status.code(), Some(1), "hold(eof) must stop the runner");
                assert!(!stage.path().join("0.status").exists());
                break;
            }
            if Instant::now() >= until {
                let _ = child.kill();
                let _ = child.wait();
                panic!("OTP did not start the case or stop after EOF");
            }
            if child.stdin.is_some() && stage.path().join("waiting").exists() {
                drop(child.stdin.take());
                until = Instant::now() + GRACE;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// The case waits for a value that never ends, so its own work does not grow.
    #[test]
    fn otp_counts_the_work_of_a_value_that_the_rule_waits_for() {
        let main = "aiv_rt:println(<<\"aiv_targets\">>), aiv_value:kept({aiv_value, planted, v}, fun() -> turn(1) end).\nturn(N) -> erlang:bump_reductions(4000), turn(-N)";
        let mut found = erlang(main, 6 * GRACE).unwrap();
        let judged = found.remove(&0).unwrap().judged.unwrap();
        let why = "limit of 4,000,000,000 reductions before the rule answered.".to_string();
        assert_eq!(judged, Outcome::Unfinished(why));
    }

    #[test]
    fn a_failed_write_on_otp_is_not_a_stop_of_the_rule() {
        let main = "aiv_rt:println(<<\"aiv_targets\">>), file:close(group_leader()), aiv_rt:println(<<\"answered\">>)";
        let mut found = erlang(main, 6 * GRACE).unwrap();
        let why = "failed write before the rule answered.".to_string();
        let judged = found.remove(&0).unwrap().judged.unwrap();
        assert_eq!(judged, Outcome::Unfinished(why));
    }

    #[test]
    fn a_run_is_gone_when_nothing_holds_its_lock() {
        let run = tempfile::tempdir().unwrap();
        let alive = fs::File::create(run.path().join(ALIVE)).unwrap();
        alive.lock().unwrap();
        assert!(!gone(run.path()));
        drop(alive);
        // A process that another test starts just now may hold a copy for a moment.
        let free = || {
            gone(run.path()) || {
                thread::sleep(Duration::from_millis(50));
                false
            }
        };
        assert!((0..100).any(|_| free()));
        assert!(gone(&run.path().join("removed")));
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
        let printed = |byte: u8| {
            let out = [&b"aiv_targets\nanswered\n1\n"[..], &[byte], b"\nend\n"].concat();
            outcome(&out, End::Clean, "").unwrap()
        };
        assert_eq!(printed(0xff).report(), json!({"answer_hex":"313aff"}));
        assert_eq!(
            verdict(&Ok((printed(0xff), printed(0xfe)))),
            Verdict::Differ
        );
        assert_eq!(verdict(&Ok((printed(0xff), printed(0xff)))), Verdict::Agree);
    }

    #[test]
    fn jobs_keep_their_order() {
        let jobs: Vec<usize> = (0..50).collect();
        assert_eq!(
            each(&jobs, |i, job| i + job),
            (0..50).map(|i| 2 * i).collect::<Vec<_>>()
        );
    }

    #[test]
    fn text_survives_as_an_aiv_literal() {
        assert_eq!(quoted("a\"b\\c\n\u{1e}é"), "\"a\\\"b\\\\c\\n\\u{1e}é\"");
    }
}
