//! A hole is a `?` in an equation. It type-checks as whatever its place
//! needs. A project with a hole is unfinished, so only the commands that help to fill
//! one accept it.
use crate::{
    Diagnostic, EXT,
    equations::html,
    project::{Checked, Corrections},
    repair::Evidence,
};
use aiv_core::{
    ast::{
        Statement, TodoKind, TypedAssignment, TypedClause, TypedExpr, TypedFunction,
        TypedStatement,
        visit::{self, Visit},
    },
    type_::{Type, TypeVar, printer::Printer},
};
use aiv_transition::show::Message;
use serde_json::json;
use src_span::SrcSpan;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug)]
pub struct Hole {
    pub module: String,
    pub at: u32,
    /// The type that the place needs, or nothing if any type fits.
    pub ty: Option<String>,
    /// The names that the expression can use, in the order of their binding.
    pub scope: Vec<(String, String)>,
}

/// The names in scope at the current expression.
type Names = Vec<(String, Arc<Type>)>;

struct Walk {
    scope: Names,
    found: Vec<(u32, Arc<Type>, Names)>,
}

impl Walk {
    fn bind(&mut self, name: &str, ty: &Arc<Type>) {
        // Underscored names belong to the compiler or mean nothing.
        if !name.starts_with('_') {
            self.scope.retain(|(old, _)| old != name);
            self.scope.push((name.to_owned(), ty.clone()));
        }
    }
}

impl<'ast> Visit<'ast> for Walk {
    fn visit_typed_expr_block(&mut self, _: &'ast SrcSpan, statements: &'ast [TypedStatement]) {
        let outer = self.scope.clone();
        for statement in statements {
            self.visit_typed_statement(statement);
            if let Statement::Assignment(assignment) = statement {
                let TypedAssignment { pattern, .. } = assignment.as_ref();
                for bound in pattern.bound_variables() {
                    self.bind(&bound.name(), &bound.type_);
                }
            }
        }
        self.scope = outer;
    }

    fn visit_typed_clause(&mut self, clause: &'ast TypedClause) {
        let outer = self.scope.clone();
        for bound in clause.pattern.iter().flat_map(|p| p.bound_variables()) {
            self.bind(&bound.name(), &bound.type_);
        }
        visit::visit_typed_clause(self, clause);
        self.scope = outer;
    }

    fn visit_typed_expr_todo(
        &mut self,
        location: &'ast SrcSpan,
        _: &'ast Option<Box<TypedExpr>>,
        _: &'ast TodoKind,
        ty: &'ast Arc<Type>,
    ) {
        self.found
            .push((location.start, ty.clone(), self.scope.clone()));
    }
}

/// Whether this equation has a hole. Its types can still change.
pub fn open(fun: &TypedFunction) -> bool {
    let mut walk = Walk {
        scope: vec![],
        found: vec![],
    };
    walk.visit_typed_function(fun);
    !walk.found.is_empty()
}

/// What each caller expects from an equation that does not say it yet.
struct Expected<'a>(BTreeMap<String, &'a Arc<Type>>);

impl<'ast> Visit<'ast> for Expected<'ast> {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        if let TypedExpr::Call { fun, type_, .. } = expr
            && let Some(name) = crate::effects::function_name(fun)
            && !unknown(type_)
        {
            self.0.entry(name).or_insert(type_);
        }
        visit::visit_typed_expr(self, expr);
    }
}

fn unknown(ty: &Type) -> bool {
    match ty {
        Type::Var { type_ } => match &*type_.borrow() {
            TypeVar::Link { type_ } => unknown(type_),
            _ => true,
        },
        _ => false,
    }
}

/// Every hole of the application, from the first module and row to the last.
pub fn find(modules: &BTreeMap<String, aiv_core::ast::TypedModule>) -> Vec<Hole> {
    let mut holes = Vec::new();
    let mut expected = Expected(BTreeMap::new());
    for ast in modules.values() {
        expected.visit_typed_module(ast);
    }
    for (module, ast) in modules {
        for fun in &ast.definitions.functions {
            let mut walk = Walk {
                scope: vec![],
                found: vec![],
            };
            for arg in &fun.arguments {
                if let Some(name) = arg.get_variable_name() {
                    walk.bind(name, &arg.type_);
                }
            }
            walk.visit_typed_expr_block(&fun.location, &fun.body);
            let name = fun.name.as_ref().map_or("", |(_, name)| name.as_str());
            let caller = expected.0.get(&format!("{module}.{name}"));
            for (at, ty, scope) in walk.found {
                // The result of the equation is what its callers expect.
                let result = unknown(&ty) && ty.same_as(&fun.return_type);
                let ty = match caller.filter(|_| result) {
                    Some(expected) => (*expected).clone(),
                    None => ty,
                };
                let mut printer = Printer::new(&ast.names);
                let mut print = |ty: &Type| printer.print_type(ty).to_string();
                let written = print(&ty);
                // A form needs a function here, and its last value is only there for a #.
                let written = match ty.fn_types() {
                    Some((arguments, result)) => {
                        let given = arguments.iter().take(arguments.len().saturating_sub(1));
                        let given: Vec<_> = given.map(|ty| print(ty)).collect();
                        format!("f({}) -> {}", given.join(", "), print(&result))
                    }
                    None => written,
                };
                let any = written.bytes().all(|b| b.is_ascii_lowercase());
                holes.push(Hole {
                    module: module.clone(),
                    at,
                    ty: (!any).then_some(written),
                    scope: scope.iter().map(|(n, ty)| (n.clone(), print(ty))).collect(),
                });
            }
        }
    }
    holes.sort_by(|a, b| (&a.module, a.at).cmp(&(&b.module, b.at)));
    holes
}

impl Hole {
    fn text(&self) -> String {
        // The type of a part says less to its author than the names of what fits.
        let part = self.ty.as_deref().and_then(html::hole);
        let need = part.as_deref().or(self.ty.as_deref()).unwrap_or("any type");
        let scope =
            self.scope.iter().map(
                |(name, ty)| match ty.bytes().all(|b| b.is_ascii_lowercase()) {
                    true => name.clone(),
                    false => format!("{name} {}", html::plainly(ty)),
                },
            );
        let scope = scope.collect::<Vec<_>>().join(", ");
        match scope.is_empty() {
            true => format!("? {need}"),
            false => format!("? {need} from {scope}"),
        }
    }
}

/// The holes that a report names.
pub fn reported(error: &Diagnostic) -> Option<&[Hole]> {
    match error.cause.as_ref()?.evidence.as_ref()? {
        Evidence::Holes(holes) => Some(holes),
        _ => None,
    }
}

/// One report for all of them. Every other rule has passed.
pub fn report(
    holes: &[Hole],
    sources: &BTreeMap<String, String>,
    corrections: &Corrections,
) -> Diagnostic {
    let row = |hole: &Hole| corrections.position(sources, &hole.module, hole.at as usize);
    let list: Vec<_> = holes
        .iter()
        .map(|hole| {
            let (line, column) = row(hole);
            json!({"file":format!("src/{}.{EXT}", hole.module), "line":line, "column":column,
                "type":hole.ty.as_deref().map(html::plainly), "scope":hole.scope.iter().map(|(name, ty)| json!({"name":name,"type":html::plainly(ty)})).collect::<Vec<_>>()})
        })
        .collect();
    let first = &holes[0];
    let message = match holes {
        [only] => format!("One hole is left. {}", only.text()).into(),
        several => {
            let first_line = Message::from(format!("{} holes are left.", several.len()));
            several.iter().fold(first_line, |message, hole| {
                let file = match hole.module == first.module {
                    true => String::new(),
                    false => format!("src/{}.{EXT} ", hole.module),
                };
                message.and(format!("  {file}{}: {}", row(hole).0, hole.text()))
            })
        }
    };
    let mut report = Diagnostic::at("P011", &first.module, first.at, message)
        .because(Evidence::Holes(holes.to_vec()));
    report.details = Some(Box::new(json!({"holes":list})));
    report
}

impl Checked {
    /// Leaves the sources as they are in the files if a hole is left.
    pub fn finished(self, sources: &mut BTreeMap<String, String>) -> Result<Self, Diagnostic> {
        match self.holes.is_empty() {
            true => Ok(self),
            false => {
                let error = report(&self.holes, sources, &self.corrections);
                self.corrections.undo(sources);
                Err(self.corrections.on_disk(error))
            }
        }
    }
}
