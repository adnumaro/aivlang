//! Aiv has one spelling for each form. Check spellings before lowering,
//! and resolve overloaded names (notably Result.Error) after inference.
use super::names;
use crate::{Diagnostic, Policy, backend, inputs};
use aiv_core::{
    ast::{
        AssignmentKind, Definition, Statement, TypedAssignment, TypedExpr, TypedModule,
        TypedPattern, UntypedModule,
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
) -> Result<(), Diagnostic> {
    use Token::*;
    let code: Vec<_> = tokens.iter().filter(|t| t.1 != NewLine).collect();
    if let Some((at, _, _)) = code
        .iter()
        .find(|t| matches!(t.1, CommentNormal | CommentModule | CommentDoc { .. }))
    {
        return Err(error(
            module,
            *at,
            "Keep source free of comments. Use the operation contract for intent.",
        ));
    }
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
    for (i, &(at, ref token, _)) in code.iter().copied().enumerate() {
        let prev = i.checked_sub(1).map(|p| &code[p].1);
        let rest = &code[i + 1..];
        let message = match token {
            Comma if matches!(rest, [(_, RightParen | RightSquare | RightBrace, _), ..]) => {
                "Omit the trailing comma."
            }
            String { value }
                if field(value)
                    && matches!(prev, Some(LeftBrace | Comma))
                    && matches!(rest, [(_, Colon, _), ..]) =>
            {
                "Use a bare identifier for this object key."
            }
            LeftBrace if prev != Some(&Hash) => {
                "Use indented case arms or leading bindings. Braces in equations are for #{...} only."
            }
            Name { name }
                if matches!(name.as_str(), "true" | "false")
                    && !matches!(prev, Some(At | Dot))
                    && !matches!(rest, [(_, Colon, _), ..]) =>
            {
                "Write Boolean values and patterns as True or False."
            }
            Name { name }
                if name == "f"
                    && matches!(rest, [(start,String{value},_),..] if *start == code[i].2 && !value.contains('$')) =>
            {
                "Omit f on a plain string."
            }
            _ => continue,
        };
        return Err(error(module, at, message));
    }
    Ok(())
}

fn field(key: &str) -> bool {
    aiv_transition::valid_name(key) && !key.contains('/') && string_to_keyword(key).is_none()
}

/// A module of the Kit. The types of Aiv UI are Aiv, and the others are core source.
pub(crate) fn library(path: &str, source: &str) -> Result<UntypedModule, Diagnostic> {
    match path {
        "aiv/ui" => declared_types(path, source, &Default::default(), &Policy::default()),
        _ => backend::parse(path, source),
    }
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
    ast: &UntypedModule,
    inputs: &inputs::ModuleInputs,
) -> Result<(), Diagnostic> {
    for item in &ast.definitions {
        if let Definition::Function(fun) = &item.definition
            && let Some((_, name)) = &fun.name
            && inputs.contains_key(name.as_str())
            && let Some(arg) = fun.arguments.iter().find(|a| a.annotation.is_some())
        {
            return Err(error(
                module,
                arg.location.start,
                "This parameter already has a type in [inputs]. Write its name only.",
            ));
        }
    }
    Ok(())
}

struct Forms {
    issue: Option<(u32, &'static str)>,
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
        .is_ok_and(|tokens| super::chain::simple_arguments(&tokens, true))
}

// Only a complete, linear RHS has a chain spelling. Constructors, branches
// and calls with independently computed side inputs retain their own syntax.
impl<'ast> Visit<'ast> for Forms {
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
            TypedExpr::Call { fun, arguments, .. } => {
                let at = fun.location();
                if at.start != at.end {
                    match crate::effects::function_name(fun).as_deref() {
                        Some("aiv/console.println") => {
                            self.issue.get_or_insert((at.start, "Write print(text)."));
                        }
                        Some("aiv/json.get") if matches!(arguments.as_slice(), [row,key] if matches!(ungroup(&row.value),TypedExpr::Var{constructor,..} if constructor.variant.is_local_variable()) && matches!(ungroup(&key.value),TypedExpr::String{value,..} if field(value))) =>
                        {
                            self.issue.get_or_insert((at.start, "Read a literal JSON field with row@field. Use json.get for dynamic keys."));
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
    let mut forms = Forms { issue: None };
    for fun in &ast.definitions.functions {
        forms.visit_typed_function(fun);
        if let Some((at, message)) = forms.issue {
            return Err(error(module, at, message));
        }
    }
    super::patterns::check(module, source, ast)?;
    super::endless::check(module, source, ast)?;
    super::pipes::check_typed(module, source, ast)
}
