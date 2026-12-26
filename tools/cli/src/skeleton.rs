//! Write what a project already determines about an equation and leave a hole for each
//! decision: the parameters come from its header, its contract or its calls, and the rows
//! from the alternatives of a type.
use crate::{
    Diagnostic,
    equations::{self, names},
    operation::Sources,
    project::{self, Checked},
    repair,
};
use aiv_core::{
    ast::{
        Statement, TypedExpr, TypedFunction, TypedModule,
        visit::{self, Visit},
    },
    type_::{Type, printer::Printer},
};
use aiv_transition::show::{self, Message};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};

fn error(message: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("C010", message)
}

/// The arguments of every direct call to one equation.
struct Calls<'a> {
    key: &'a str,
    /// What a chain hands from one stage to the next.
    handed: BTreeMap<String, String>,
    found: Vec<Vec<(Option<String>, Arc<Type>)>>,
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

/// What the caller calls this value.
fn called(expr: &TypedExpr) -> Option<String> {
    let name = match expr {
        TypedExpr::Block { statements, .. } => match statements.as_slice() {
            [Statement::Expression(only)] => return called(only),
            _ => return None,
        },
        TypedExpr::Var { name, .. } => name.to_string(),
        TypedExpr::RecordAccess { label, .. } => label.to_string(),
        _ => return None,
    };
    let plain = name.starts_with(|c: char| c.is_ascii_lowercase());
    (plain && !name.contains("aiv_input")).then_some(name)
}

impl<'ast> Visit<'ast> for Calls<'_> {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        if let TypedExpr::Pipeline { first_value, .. } = expr
            && let Some(name) = called(&first_value.value)
        {
            self.handed.insert(first_value.name.to_string(), name);
        }
        if let TypedExpr::Call { fun, arguments, .. } = expr
            && crate::effects::function_name(fun).as_deref() == Some(self.key)
        {
            let handed = |expr: &TypedExpr| match expr {
                TypedExpr::Var { name, .. } => self.handed.get(name.as_str()).cloned(),
                _ => None,
            };
            let arguments = arguments.iter().map(|arg| {
                let name = called(&arg.value).or_else(|| handed(&arg.value));
                (name, arg.value.type_())
            });
            self.found.push(arguments.collect());
        }
        visit::visit_typed_expr(self, expr);
    }
}

fn concrete(ty: &Type) -> bool {
    match ty {
        Type::Var { type_ } => match &*type_.borrow() {
            aiv_core::type_::TypeVar::Link { type_ } => concrete(type_),
            _ => false,
        },
        _ => true,
    }
}

struct Writer<'a> {
    app: &'a Checked,
    module: &'a str,
}

/// One way to build a value: its name and the names of its fields.
type Alternative = (String, Vec<(Option<String>, Arc<Type>)>);

impl Writer<'_> {
    fn ast(&self, path: &str) -> Option<&TypedModule> {
        self.app
            .modules
            .get(path)
            .or_else(|| self.app.builtins.get(path))
    }

    fn alternatives(&self, ty: &Type) -> Vec<Alternative> {
        let Some((path, name, arguments)) = ty.named_type_information() else {
            return vec![];
        };
        if let Some((ok, failure)) = ty.result_types() {
            let unnamed = |ty: Arc<Type>| vec![(None, ty)];
            return vec![
                ("Ok".into(), unnamed(ok)),
                ("Error".into(), unnamed(failure)),
            ];
        }
        let _ = arguments;
        let Some(ast) = self.ast(&path) else {
            return vec![];
        };
        let types = ast.definitions.custom_types.iter();
        let mut types =
            types.filter(|t| !t.opaque && (t.publicity.is_public() || path == self.module));
        let Some(found) = types.find(|t| t.name == name) else {
            return vec![];
        };
        let written = |name: &str| names::written(&self.app.bare, self.module, &path, name);
        let constructors = found.constructors.iter().map(|c| {
            let fields = c.arguments.iter().map(|field| {
                let label = field.label.as_ref().map(|(_, label)| label.to_string());
                (label, field.type_.clone())
            });
            (written(&c.name), fields.collect())
        });
        constructors.collect()
    }

    /// Reading a field is what needs a type in the header.
    fn record(&self, ty: &Type) -> bool {
        if let Some(item) = ty.list_type() {
            return self.record(&item);
        }
        let alternatives = self.alternatives(ty);
        matches!(alternatives.as_slice(), [(_, fields)] if fields.iter().any(|(label, _)| label.is_some()))
    }

    fn value(&self, ty: &Type) -> String {
        if !concrete(ty) {
            return "value".into();
        }
        if ty.is_list() {
            return "items".into();
        }
        match ty.named_type_information() {
            Some((_, name, _)) => match name.as_str() {
                "Int" => "n".into(),
                "String" => "text".into(),
                "Bool" => "flag".into(),
                "Value" => "raw".into(),
                name => snake(name),
            },
            None => "value".into(),
        }
    }

    /// `Held(why)`, `Error(Nil)` or `[order, ..rest]`.
    fn pattern(&self, (name, fields): &Alternative) -> String {
        let fields: Vec<_> = fields
            .iter()
            .map(|(label, ty)| match label {
                Some(label) => label.clone(),
                None if ty.is_nil() => "Nil".into(),
                None => match (name.as_str(), self.value(ty)) {
                    ("Error", text) if text == "text" => "reason".into(),
                    (_, value) => value,
                },
            })
            .collect();
        match fields.is_empty() {
            true => name.clone(),
            false => format!("{name}({})", fields.join(", ")),
        }
    }

    fn rows(&self, name: &str, ty: &Type) -> Option<String> {
        if ty.is_bool() {
            return Some(format!("\n  {name} -> ?\n  _ -> ?"));
        }
        if ty.is_list() {
            let first = match name.strip_suffix('s') {
                Some(one) if one.len() > 1 => one,
                _ => "first",
            };
            return Some(format!(" case {name}\n  [] -> ?\n  [{first}, ..rest] -> ?"));
        }
        let alternatives = self.alternatives(ty);
        (alternatives.len() > 1).then(|| {
            let rows = alternatives
                .iter()
                .map(|a| format!("\n  {} -> ?", self.pattern(a)));
            format!(" case {name}{}", rows.collect::<String>())
        })
    }

    fn write(
        &self,
        fun: &TypedFunction,
        name: &str,
        known: bool,
        effects: &str,
        case: Option<&str>,
    ) -> Result<String, Diagnostic> {
        let key = format!("{}.{name}", self.module);
        let mut calls = Calls {
            key: &key,
            handed: BTreeMap::new(),
            found: vec![],
        };
        for ast in self.app.modules.values() {
            calls.visit_typed_module(ast);
        }
        let mut taken = BTreeSet::new();
        let mut parameters: Vec<(String, Arc<Type>, bool)> = Vec::new();
        for (i, arg) in fun.arguments.iter().enumerate() {
            let sites = calls.found.iter().filter_map(|call| call.get(i));
            let site = sites.clone().find(|(_, ty)| concrete(ty));
            let ty = match (concrete(&arg.type_), site) {
                (false, Some((_, ty))) => ty.clone(),
                _ => arg.type_.clone(),
            };
            let own = arg.get_variable_name().filter(|_| known);
            let mut label = match (own, sites.clone().find_map(|(name, _)| name.clone())) {
                (Some(own), _) => own.to_string(),
                (None, Some(name)) => name,
                (None, None) if known => "_".into(),
                (None, None) => self.value(&ty),
            };
            if !known {
                let base = label.clone();
                let mut n = 2;
                while !taken.insert(label.clone()) {
                    label = format!("{base}{n}");
                    n += 1;
                }
            }
            // [inputs] gives a type that the header must not repeat.
            let contract = arg
                .annotation
                .as_ref()
                .is_some_and(|ty| ty.location() == arg.location);
            parameters.push((label, ty, contract));
        }
        let mut printer = Printer::new(&self.app.modules[self.module].names);
        let mut text = name.to_owned();
        for (label, ty, contract) in &parameters {
            text += &format!(" {label}");
            if !contract && concrete(ty) && self.record(ty) {
                text += &format!(" {}", printer.print_type(ty));
            }
        }
        text += &format!("{effects} =");
        let body = match case {
            Some(case) => {
                let found = parameters.iter().find(|(label, ..)| label == case);
                let (_, ty, _) =
                    found.ok_or_else(|| error(format!("{key} has no parameter {case}.")))?;
                self.rows(case, ty).ok_or_else(|| {
                    let ty = printer.print_type(&crate::equations::html::plain(ty));
                    error(format!(
                        "{case} is {ty}, which has no alternatives to list."
                    ))
                })?
            }
            None => {
                let mut rows = parameters.iter().map(|(label, ty, _)| self.rows(label, ty));
                rows.find_map(|rows| rows).unwrap_or_else(|| " ?".into())
            }
        };
        Ok(text + &body)
    }
}

/// `target` is one equation, or a module whose missing equations are all wanted.
pub fn run(
    root: &Path,
    target: &str,
    case: Option<&str>,
    sources: &mut Sources,
) -> Result<(), Diagnostic> {
    let config = project::config(root)?;
    let mut done = project::Corrections::default();
    write(root, &config, target, case, sources, &mut done)
        .map_err(|error| done.refused(error, sources))
}

fn write(
    root: &Path,
    config: &str,
    target: &str,
    case: Option<&str>,
    sources: &mut Sources,
    done: &mut project::Corrections,
) -> Result<(), Diagnostic> {
    let manifest = aiv_transition::manifest(config).map_err(|_| error("Check aiv.toml first."))?;
    // A missing equation is the only fault that this command looks past.
    let beside = project::Beside::read(root)?;
    crate::samples::check(&beside.samples, &manifest.outbound)?;
    *sources = project::load(root)?;
    *done = project::corrections(config, sources);
    done.apply_to(sources);
    let (module, name) = match target.split_once('.') {
        Some((module, name)) => (module, Some(name)),
        None => (target, None),
    };
    if !sources.contains_key(module) {
        return Err(crate::operation::no_module(module));
    }
    let mut operations = manifest.transitions.keys();
    if operations.any(|op| op.split_once('.').is_some_and(|(own, _)| own == module)) {
        return Err(error(format!(
            "{module} holds the clauses of a transition. aivk teach MODULE.FUNCTION shows them."
        )));
    }
    let mut effects = String::new();
    let mut known = false;
    let mut wanted: Vec<String> = name.map(str::to_owned).into_iter().collect();
    if let Some(name) = name {
        if let Some(header) =
            equations::open_body(module, sources.get_mut(module).expect("a module"), name)?
        {
            // The host gives these three types, so the rows need no other source.
            if name == "main" && module == manifest.entry && manifest.postgres.is_some() {
                show::page(&format!(
                    "{header} case prior\n  Ok(old) -> ?\n  Error(Nil) -> ?\n"
                ));
                return Ok(());
            }
            known = true;
            effects = header.find('!').map_or(String::new(), |at| {
                header[at..].trim_end_matches(['=', ' ']).to_owned()
            });
        } else if let Some(inputs) = manifest.inputs.get(&format!("{module}.{name}")) {
            let names = inputs.iter().filter_map(|input| input.split(':').next());
            let names: Vec<_> = names.collect();
            stub(sources, module, &format!("{name} {} = ?", names.join(" ")));
            known = true;
        }
    }
    let app = complete(config, &beside, sources, module, name, &mut wanted)?;
    let writer = Writer { app: &app, module };
    let mut written = Vec::new();
    for name in &wanted {
        let functions = &app.modules[module].definitions.functions;
        let fun = functions
            .iter()
            .find(|fun| fun.name.as_ref().is_some_and(|(_, own)| own == name));
        let fun = fun.ok_or_else(|| {
            error(format!(
                "Nothing determines {module}.{name} yet. Write a call to it, or give its parameters types in contracts/modules/{module}.aivl."
            ))
        })?;
        written.push(writer.write(fun, name, known, &effects, case)?);
    }
    if written.is_empty() {
        return Err(error(format!("Every equation that {module} calls exists.")));
    }
    show::page(&(written.join("\n") + "\n"));
    Ok(())
}

fn stub(sources: &mut Sources, module: &str, equation: &str) {
    let source = sources.get_mut(module).expect("a module");
    if !source.ends_with('\n') {
        source.push('\n');
    }
    source.push_str(equation);
    source.push('\n');
}

/// Give every missing equation a hole, until the rest of the project checks.
fn complete(
    config: &str,
    beside: &project::Beside,
    sources: &mut Sources,
    module: &str,
    name: Option<&str>,
    wanted: &mut Vec<String>,
) -> Result<Checked, Diagnostic> {
    // Each round adds one equation, so this ends.
    for _ in 0..256 {
        let error = match project::check_open(config, &mut sources.clone(), beside) {
            Ok(app) => return Ok(app),
            Err(error) => error,
        };
        let missing = repair::unknown_value(&error).filter(|_| sources.contains_key(&error.module));
        let Some(missing) = missing.map(str::to_owned) else {
            return Err(error);
        };
        let Some(arity) = equations::arity(&error.module, &sources[&error.module], &missing) else {
            return Err(error);
        };
        let names: String = (0..arity).map(|i| format!(" p{i}")).collect();
        stub(sources, &error.module, &format!("{missing}{names} = ?"));
        if name.is_none() && error.module == module {
            wanted.push(missing);
        }
    }
    Err(error("Too many missing equations."))
}
