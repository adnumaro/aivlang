//! Aiv has one spelling for each form. Check spellings before lowering,
//! and resolve overloaded names (notably Result.Error) after inference.
use super::{
    names,
    words::{Change, respelled},
};
use crate::{Diagnostic, Policy, backend, inputs, project::Held};
use aiv_core::{
    ast::{
        AssignmentKind, Definition, PIPE_VARIABLE, Statement, TypedAssignment, TypedExpr,
        TypedModule, TypedPattern, UntypedModule,
        visit::{self, Visit},
    },
    parse::{
        Token,
        lexer::{Spanned, make_equation_tokenizer, string_to_keyword},
        parse_aiv_tokens,
    },
};

pub(super) fn error(module: &str, at: u32, message: &'static str) -> Diagnostic {
    Diagnostic::at("P007", module, at, message)
}

const FIELD: &str = "Read a literal JSON field with row@field. Use json.get for dynamic keys.";

/// A body, or the rows below an arrow, that end with a binding.
pub(super) const NO_RESULT: &str = "A body ends with its result, and this row only names a value. Write the result below it, or == to compare.";

fn layout(module: &str, source: &str, tokens: &[Spanned]) -> Result<(), Diagnostic> {
    let mut limit = 0;
    let mut after_case = false;
    let mut after_equal = false;
    let mut after_arrow = false;
    let mut arrow_at = 0;
    let mut body_complete = false;
    let mut bound_at = 0;
    // The column of each open block below an arrow, and whether its value has come.
    let mut blocks: Vec<(usize, bool)> = Vec::new();
    for line in tokens.split(|t| t.1 == Token::NewLine) {
        let Some((at, _, _)) = line.first() else {
            continue;
        };
        let prefix = source[..*at as usize]
            .rsplit(['\r', '\n'])
            .next()
            .unwrap_or("")
            .trim_start_matches('\u{feff}');
        let width = prefix.len();
        let binding = line[0].1 == Token::Let;
        if after_arrow && !(binding && width == limit) {
            let (at, message) = match binding {
                true => (*at, "Indent the bindings of a row by two spaces."),
                false if width < limit => (arrow_at, "This row ends too soon."),
                false => (*at, "Write the result after its arrow, on the same row."),
            };
            return Err(error(module, at, message));
        }
        if width > limit
            || !width.is_multiple_of(2)
            || !prefix.bytes().all(|b| b == b' ')
            || (after_case && width != limit)
        {
            return Err(error(
                module,
                *at,
                "Start declarations at column one. Indent each body, continuation or case arm by two spaces.",
            ));
        }
        let arrows = line.iter().any(|t| t.1 == Token::RArrow);
        if after_arrow {
            blocks.push((width, false));
        }
        while let Some((_, done)) = blocks.pop_if(|(inside, _)| width < *inside) {
            if !done {
                return Err(error(module, bound_at, NO_RESULT));
            }
        }
        if binding {
            bound_at = *at;
        }
        let block = blocks.last_mut().filter(|(inside, _)| width == *inside);
        let inside = block.is_some();
        if let Some((_, done)) = block {
            if *done {
                return Err(error(
                    module,
                    *at,
                    "The first row without = is the value, so nothing follows it.",
                ));
            }
            if arrows && !binding {
                return Err(error(
                    module,
                    *at,
                    "The bindings of a row end with one value. Choose with case, as in case y > 3.",
                ));
            }
            *done = !binding;
        }
        if after_equal && width > 0 && !binding && !arrows {
            return Err(error(
                module,
                *at,
                "Put the expression or case header on the same line as '='.",
            ));
        }
        if width == 0 {
            if let Some(i) = line.iter().position(|t| t.1 == Token::Equal)
                && (matches!(line.get(i + 1), Some((_, Token::Let, _)))
                    || line[i + 1..].iter().any(|t| t.1 == Token::RArrow))
            {
                return Err(error(
                    module,
                    line[i].0,
                    "Put leading bindings and condition rows below '='.",
                ));
            }
        } else if body_complete {
            return Err(error(
                module,
                *at,
                "Keep one complete expression on a line.",
            ));
        }
        after_equal = width == 0 && line.last().unwrap().1 == Token::Equal;
        after_case = line.iter().any(|t| t.1 == Token::Case);
        after_arrow = line.len() > 1 && line[line.len() - 1].1 == Token::RArrow;
        arrow_at = line[line.len() - 1].0;
        body_complete = !after_equal && !after_case && !arrows && !binding && !inside;
        limit = width
            + if after_case || after_equal || after_arrow {
                2
            } else {
                0
            };
    }
    if after_arrow {
        return Err(error(module, arrow_at, "This row ends too soon."));
    }
    if let Some((_, false)) = blocks.last() {
        return Err(error(module, bound_at, NO_RESULT));
    }
    Ok(())
}

pub(crate) fn surface(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    data: bool,
    // Whether this module can have objects.
    json: bool,
) -> Result<(), Diagnostic> {
    use Token::*;
    let code: Vec<_> = tokens.iter().filter(|t| t.1 != NewLine).collect();
    if data {
        // An import line hides the equations below it from the module check.
        let mut depth = 0;
        let imports = matches!(code.first(), Some((_, Import, _)));
        for (at, token, _) in code.iter().filter(|_| imports) {
            match token {
                LeftBrace | LeftParen | LeftSquare => depth += 1,
                RightBrace | RightParen | RightSquare => depth -= 1,
                Name { .. } if depth == 0 && source[..*at as usize].ends_with('\n') => {
                    return Err(error(
                        module,
                        code[0].0,
                        "Omit import lines before equations. A qualified name selects an approved import.",
                    ));
                }
                _ => {}
            }
        }
        return match code.as_slice() {
            [] | [(_, Pub, _), (_, Type, _), ..] | [(_, Import, _), ..] => Ok(()),
            [(_, UpName { .. }, _), ..] => Ok(()),
            [(at, _, _), ..] => Err(error(
                module,
                *at,
                "Write functions as equations. Put public domain types in a data module.",
            )),
        };
    }
    // Types have their own pass, on one line or more.
    let (_, tokens) = super::types::split(source, tokens);
    let code: Vec<_> = tokens.iter().filter(|t| t.1 != NewLine).collect();
    layout(module, source, &tokens)?;
    Held::all(|held| {
        for (i, &(at, ref token, end)) in code.iter().copied().enumerate() {
            let prev = i.checked_sub(1).map(|p| &code[p].1);
            let rest = &code[i + 1..];
            let own = at as usize..end as usize;
            let (message, change) = match token {
                Comma if matches!(rest, [(_, RightParen | RightSquare | RightBrace, _), ..]) => {
                    ("Omit the trailing comma.", None)
                }
                String { value }
                    if field(value)
                        && matches!(prev, Some(LeftBrace | Comma))
                        && matches!(rest, [(_, Colon, _), ..]) =>
                {
                    let why = "Use a bare identifier for this object key.";
                    (why, Some((own, value.to_string())))
                }
                // An object of another language, if this module can have one.
                LeftBrace
                    if json
                        && !matches!(prev, Some(Hash | UpName { .. }))
                        && matches!(
                            rest,
                            [(_, Name { .. } | String { .. }, _), (_, Colon, _), ..]
                        ) =>
                {
                    let why = "An object starts with #, as in #{id: x}.";
                    (why, Some((own.start..own.start, "#".into())))
                }
                LeftBrace if prev != Some(&Hash) => (
                    "Use indented case arms or leading bindings. Braces in equations are for #{...} only.",
                    None,
                ),
                Name { name }
                    if matches!(name.as_str(), "true" | "false")
                        && !matches!(prev, Some(At | Dot))
                        && !matches!(rest, [(_, Colon, _), ..]) =>
                {
                    let right = if name == "true" { "True" } else { "False" };
                    let why = "Write Boolean values and patterns as True or False.";
                    (why, Some((own, right.into())))
                }
                Name { name } if name == "f" => match rest {
                    [(start, String { value }, _), ..] if *start == end && !value.contains('$') => {
                        // In another language {name} is the value of a name.
                        let plain = !value.contains('{');
                        let change = plain.then(|| (own, std::string::String::new()));
                        ("Omit f on a plain string.", change)
                    }
                    _ => continue,
                },
                _ => continue,
            };
            match change {
                Some(change) => {
                    let changes = vec![change];
                    let refused = respelled("P007", module, source, at as usize, message, changes);
                    held.hold(refused.known());
                }
                None => return Err(error(module, at, message)),
            }
        }
        Ok(())
    })
}

pub(super) fn field(key: &str) -> bool {
    aiv_transition::valid_name(key) && !key.contains('/') && string_to_keyword(key).is_none()
}

/// The public types of a module that holds no equation.
pub(crate) fn declared_types(
    module: &str,
    source: &str,
    index: &names::Index,
    policy: &Policy,
) -> Result<UntypedModule, Diagnostic> {
    let mut tokens = super::scan(module, source)?;
    super::reserved::free(source, &mut tokens);
    let typed = super::types::lower(module, source, &tokens)?;
    if typed.tokens.iter().all(|t| t.1 == Token::NewLine) {
        return Err(error(module, 0, "Declare a type or write an equation."));
    }
    let lowered = names::lower(module, source, &typed.tokens, index, policy, true)?;
    let mut paths = super::imports(module, &lowered.tokens, policy)?;
    for (path, (_, at)) in &lowered.aliases {
        paths.entry(path).or_insert((*at, *at));
    }
    let mut out = Vec::new();
    for (path, span) in paths {
        let alias = lowered.aliases.get(path).map(|(alias, _)| alias.as_str());
        super::import(&mut out, path, span, alias);
    }
    out.extend(lowered.tokens);
    backend::finish_parse(module, source, parse_aiv_tokens(out))
}

pub(crate) fn contract_parameters(
    module: &str,
    source: &str,
    ast: &UntypedModule,
    inputs: &inputs::ModuleInputs,
) -> Result<(), Diagnostic> {
    let why = "The contract of the module gives this parameter its type. Write its name only.";
    Held::all(|held| {
        for item in &ast.definitions {
            let Definition::Function(fun) = &item.definition else {
                continue;
            };
            let name = fun.name.as_ref().map(|(_, name)| name.as_str());
            let Some(inputs) = name.and_then(|name| inputs.get(name)) else {
                continue;
            };
            for (arg, input) in fun.arguments.iter().zip(inputs) {
                let (Some(ty), at) = (&arg.annotation, arg.location.start) else {
                    continue;
                };
                // The same type twice says nothing new. Another one is a question.
                let start = at as usize + arg.get_variable_name().map_or(0, |name| name.len());
                let end = ty.location().end as usize;
                if source[start..end].trim() != input.ty {
                    return Err(error(module, at, why));
                }
                let change = vec![(start..end, "".into())];
                held.hold(respelled("P007", module, source, at as usize, why, change).known());
            }
        }
        Ok(())
    })
}

struct Forms<'a> {
    source: &'a str,
    issue: Option<(u32, &'static str)>,
    /// Reads of fields whose names stand in the source.
    fields: Vec<Change>,
    /// The places of lists that are written out behind a spread.
    spreads: std::collections::BTreeSet<u32>,
}

/// `json.get(json.get(data,"seat"),"row")` is `data@seat@row`. What a stage of a chain
/// receives has no name, so a field of it has no other spelling.
fn path(source: &str, expr: &TypedExpr) -> Option<std::string::String> {
    let TypedExpr::Call { fun, arguments, .. } = ungroup(expr) else {
        return None;
    };
    let [row, key] = arguments.as_slice() else {
        return None;
    };
    let TypedExpr::String { value, .. } = ungroup(&key.value) else {
        return None;
    };
    if crate::effects::function_name(fun).as_deref() != Some("aiv/json.get") || !field(value) {
        return None;
    }
    let row = match ungroup(&row.value) {
        TypedExpr::Var {
            constructor, name, ..
        } if constructor.variant.is_local_variable() && name != PIPE_VARIABLE => name.to_string(),
        inner => path(source, inner)?,
    };
    Some(format!("{row}@{value}"))
}

// Explicit grouping is represented by single-expression blocks.
pub(super) fn ungroup(mut e: &TypedExpr) -> &TypedExpr {
    while let TypedExpr::Block { statements, .. } = e
        && let [Statement::Expression(inner)] = statements.as_slice()
    {
        e = inner;
    }
    e
}
pub(super) fn stage_argument(source: &str, arg: &aiv_core::type_::TypedCallArg) -> bool {
    let span = arg.location;
    let Some(text) = source.get(span.start as usize..span.end as usize) else {
        return false;
    };
    make_equation_tokenizer(text)
        .collect::<Result<Vec<_>, _>>()
        .is_ok_and(|tokens| match arg.value {
            TypedExpr::Fn { .. } => super::loops::simple(&tokens),
            _ => super::chain::simple_arguments(&tokens, true),
        })
}

impl Forms<'_> {
    /// The rest of a list that goes on after a spread has no bracket in the source.
    fn spread(&mut self, list: &TypedExpr) {
        let at = list.location().start;
        let written = match list {
            TypedExpr::List { .. } => true,
            TypedExpr::Call { fun, .. } => {
                crate::effects::function_name(fun).is_some_and(|name| crate::loops::joins(&name))
            }
            _ => false,
        };
        if written && self.source[at as usize..].starts_with('[') {
            self.spreads.insert(at);
        }
    }
}

// Only a complete, linear RHS has a chain spelling. Constructors, branches
// and calls with independently computed side inputs retain their own syntax.
impl<'ast> Visit<'ast> for Forms<'_> {
    fn visit_typed_pattern(&mut self, pattern: &'ast TypedPattern) {
        if let TypedPattern::Constructor { arguments, .. } = pattern
            && arguments.len() == 1
            && let Some(arg) = arguments
                .iter()
                .find(|arg| arg.label.is_some() && arg.implicit.is_none())
        {
            self.issue
                .get_or_insert((arg.location.start, "Match the only field without its name."));
        }
        visit::visit_typed_pattern(self, pattern);
    }
    fn visit_typed_assignment(&mut self, assignment: &'ast TypedAssignment) {
        if let AssignmentKind::Assert {
            message: Some(message),
            ..
        } = &assignment.kind
        {
            self.visit_typed_expr(message);
        }
        visit::visit_typed_assignment(self, assignment);
    }
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        match expr {
            TypedExpr::PositionalAccess { record, .. } => return self.visit_typed_expr(record),
            TypedExpr::List {
                tail: Some(tail), ..
            } => self.spread(tail),
            TypedExpr::Call { fun, arguments, .. } => {
                let at = fun.location();
                let name = crate::effects::function_name(fun);
                if name.is_some_and(|name| crate::loops::joins(&name)) {
                    arguments.iter().for_each(|arg| self.spread(&arg.value));
                }
                if at.start != at.end {
                    match crate::effects::function_name(fun).as_deref() {
                        Some("aiv/console.println") => {
                            self.issue.get_or_insert((at.start, "Write print(text)."));
                        }
                        Some("aiv/json.get") if let Some(path) = path(self.source, expr) => {
                            let span = expr.location();
                            let range = span.start as usize..span.end as usize;
                            // As a stage of a chain it has no call of its own.
                            if self.source[range.clone()].starts_with("json.get(") {
                                return self.fields.push((range, path));
                            }
                            self.issue.get_or_insert((at.start, FIELD));
                        }
                        Some("aiv/observe.tap") => {
                            self.issue.get_or_insert((
                                at.start,
                                "Write trace(value). The compiler supplies the site.",
                            ));
                        }
                        _ => {}
                    }
                }
                let named = arguments.len() > 1 && crate::effects::is_constructor(fun);
                if !named
                    && let Some(arg) = arguments
                        .iter()
                        .find(|a| a.label.is_some() && a.implicit.is_none())
                {
                    let constructor = crate::effects::is_constructor(fun);
                    self.issue.get_or_insert((
                        arg.location.start,
                        if constructor {
                            "Write the only field without its name."
                        } else {
                            "Pass arguments positionally in declaration order."
                        },
                    ));
                }
            }
            _ => {}
        }
        visit::visit_typed_expr(self, expr);
    }
}

pub(crate) fn typed(module: &str, source: &str, ast: &TypedModule) -> Result<(), Diagnostic> {
    let mut forms = Forms {
        source,
        issue: None,
        fields: Vec::new(),
        spreads: Default::default(),
    };
    for fun in &ast.definitions.functions {
        forms.visit_typed_function(fun);
        if let Some((at, message)) = forms.issue {
            return Err(error(module, at, message));
        }
    }
    if let Some((first, _)) = forms.fields.first() {
        let at = first.start;
        return Err(respelled("P007", module, source, at, FIELD, forms.fields).known());
    }
    if let Some(refused) = super::foreign::written_out(module, source, &forms.spreads) {
        return Err(refused);
    }
    super::patterns::check(module, source, ast)?;
    super::pipes::check_typed(module, source, ast)
}
