//! Each canonical edition has one grammar per project. Check spellings before lowering,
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

const UNFINISHED: &str = "Below its bindings a row needs one more row with the value.";

fn layout(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    edition5: bool,
) -> Result<(), Diagnostic> {
    let mut limit = 0;
    let mut after_case = false;
    let mut after_equal = false;
    let mut after_arrow = false;
    let mut arrow_at = 0;
    let mut body_complete = false;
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
                return Err(error(module, *at, UNFINISHED));
            }
        }
        let block = blocks.last_mut().filter(|(inside, _)| width == *inside);
        let inside = block.is_some();
        if let Some((_, done)) = block {
            if *done {
                return Err(error(
                    module,
                    *at,
                    "The first row without let is the value, so nothing follows it.",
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
        after_arrow = edition5 && line.len() > 1 && line[line.len() - 1].1 == Token::RArrow;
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
        let at = tokens
            .iter()
            .rfind(|t| t.1 == Token::Let)
            .map_or(0, |t| t.0);
        return Err(error(module, at, UNFINISHED));
    }
    Ok(())
}

pub(crate) fn surface(
    module: &str,
    source: &str,
    tokens: &[Spanned],
    data: bool,
    edition5: bool,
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
            [(_, UpName { .. }, _), ..] if edition5 => Ok(()),
            [(at, _, _), ..] => Err(error(
                module,
                *at,
                "Write functions as equations. Put public domain types in a data module.",
            )),
        };
    }
    // Edition 5 reads types in their own pass, on one line or more.
    let equations = edition5.then(|| super::types::split(source, tokens).1);
    let tokens = equations.as_deref().unwrap_or(tokens);
    let code: Vec<_> = tokens.iter().filter(|t| t.1 != NewLine).collect();
    layout(module, source, tokens, edition5)?;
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
            Name { name }
                if !edition5
                    && name == "console"
                    && !matches!(prev, Some(Dot | At))
                    && matches!(rest, [(_,Dot,_),(_,Name{name:member},_),(_,LeftParen,_),..] if member=="println") =>
            {
                "Print with ~p\"text\" or ~p(expression)."
            }
            LeftBrace if prev != Some(&Hash) => {
                "Use indented case arms or leading let bindings. Braces in equations are for #{...} only."
            }
            Name { .. }
                if super::boolean(token).is_some()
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
            // Edition 5 refuses each one with the line that replaces it.
            Tilde if edition5 => continue,
            Tilde => match sigil_argument(rest) {
                Some(message) => message,
                None => continue,
            },
            _ => continue,
        };
        return Err(error(module, at, message));
    }
    Ok(())
}

fn field(key: &str) -> bool {
    aiv_transition::valid_name(key) && !key.contains('/') && string_to_keyword(key).is_none()
}

// A parenthesized literal and a sigil literal are interchangeable only
// when interpolation and error-code validation preserve their meaning.
fn sigil_argument(tokens: &[&Spanned]) -> Option<&'static str> {
    use Token::*;
    let [(_, Name { name }, _), (_, LeftParen, _), rest @ ..] = tokens else {
        return None;
    };
    let nested = rest.iter().take_while(|t| t.1 == LeftParen).count();
    let (value, formatted, tail) = match &rest[nested..] {
        [(_, String { value }, _), tail @ ..] => (value, false, tail),
        [
            (_, Name { name: f }, _),
            (_, String { value }, _),
            tail @ ..,
        ] if f == "f" => (value, true, tail),
        _ => return None,
    };
    if tail
        .iter()
        .take(nested + 1)
        .filter(|t| t.1 == RightParen)
        .count()
        != nested + 1
    {
        return None;
    }
    match name.as_str() {
        "p" if formatted || !value.contains('$') => {
            Some("Use ~p\"text\" for a literal or ~p\"$name\" for interpolation.")
        }
        "e" if aiv_transition::valid_name(value) && !value.contains('/') => {
            Some("Use ~e\"code\" for a literal error code.")
        }
        _ => None,
    }
}

/// The declarations as written, before any name is resolved.
pub(super) fn types(module: &str, source: &str) -> Result<UntypedModule, Diagnostic> {
    let (lowered, _) = crate::syntax::lower(module, source)?;
    backend::parse_aiv(module, &lowered)
}

pub(crate) fn data_module(module: &str, source: &str) -> Result<UntypedModule, Diagnostic> {
    let ast = self::types(module, source)?;
    let mut types = false;
    for item in &ast.definitions {
        let allowed = match &item.definition {
            Definition::CustomType(t) => {
                types = true;
                t.publicity.is_public() && !t.opaque && !t.constructors.is_empty()
            }
            Definition::Import(import) => {
                import.as_name.is_none()
                    && import.unqualified_types.is_empty()
                    && import.unqualified_values.is_empty()
            }
            _ => false,
        };
        if !allowed || item.target.is_some() {
            return Err(error(
                module,
                item.definition.location().start,
                "Data modules accept public type declarations and plain imports only. Move logic to equations.",
            ));
        }
    }
    if !types {
        return Err(error(
            module,
            0,
            "Declare a public domain type or write equations without explicit imports.",
        ));
    }
    Ok(ast)
}

/// The public types of an Edition 5 module that holds no equation.
/// A module of the Kit. The types of Aiv UI are Aiv, and the others are core source.
pub(crate) fn library(path: &str, source: &str) -> Result<UntypedModule, Diagnostic> {
    match path {
        "aiv/ui" => declared_types(path, source, &Default::default(), &Policy::default()),
        _ => backend::parse(path, source),
    }
}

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

struct Forms<'a> {
    source: &'a str,
    /// Name the fields of two or more, call a declaration without ().
    edition5: bool,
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
fn named_call(expr: &TypedExpr) -> Option<&[aiv_core::type_::TypedCallArg]> {
    let TypedExpr::Call { fun, arguments, .. } = ungroup(expr) else {
        return None;
    };
    if arguments.is_empty()
        || fun.location().is_empty()
        || crate::effects::function_name(fun).is_none()
    {
        return None;
    }
    Some(arguments)
}

// Use the very same argument grammar as the chain parser. Never suggest
// a spelling for a call whose extra arguments cannot be moved into a stage.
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
fn is_linear(source: &str, expr: &TypedExpr) -> bool {
    let mut top = ungroup(expr);
    if let TypedExpr::Call { fun, arguments, .. } = top
        && fun.location().is_empty()
        && crate::effects::function_name(fun).as_deref() == Some("aiv/console.println")
        && let [value] = arguments.as_slice()
    {
        top = &value.value;
    }
    matches!(named_call(top),Some([value,extras @ ..]) if named_call(&value.value).is_some() && extras.iter().all(|arg|stage_argument(source,arg)))
}

impl<'ast> Visit<'ast> for Forms<'_> {
    fn visit_typed_pattern(&mut self, pattern: &'ast TypedPattern) {
        if let TypedPattern::Constructor { arguments, .. } = pattern
            && !(self.edition5 && arguments.len() > 1)
            && let Some(arg) = arguments
                .iter()
                .find(|arg| arg.label.is_some() && arg.implicit.is_none())
        {
            self.issue.get_or_insert((
                arg.location.start,
                if self.edition5 {
                    "Match the only field without its name."
                } else {
                    "Match arguments positionally in declaration order."
                },
            ));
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
            TypedExpr::Var {
                location,
                name,
                constructor,
                ..
            } if !self.edition5
                && name == "Error"
                && constructor.variant.is_record()
                && self.source.as_bytes().get(location.start as usize) != Some(&b'~') =>
            {
                self.issue.get_or_insert((location.start,"Construct a failure with ~e\"code\" or ~e(payload). Match with Error(payload)."));
            }
            TypedExpr::Call { fun, arguments, .. } => {
                let at = fun.location();
                if at.start != at.end {
                    match crate::effects::function_name(fun).as_deref() {
                        Some("aiv/console.println") => {
                            self.issue
                                .get_or_insert((at.start, "Use ~p\"text\" or ~p(expression)."));
                        }
                        Some("aiv/json.get") if matches!(arguments.as_slice(), [row,key] if matches!(ungroup(&row.value),TypedExpr::Var{constructor,..} if constructor.variant.is_local_variable()) && matches!(ungroup(&key.value),TypedExpr::String{value,..} if field(value))) =>
                        {
                            self.issue.get_or_insert((at.start, "Read a literal JSON field with row@field. Use json.get for dynamic keys."));
                        }
                        Some("aiv/observe.tap") => {
                            self.issue.get_or_insert((
                                at.start,
                                "Use ~t(expression). The compiler supplies the site.",
                            ));
                        }
                        _ => {}
                    }
                }
                let named =
                    self.edition5 && arguments.len() > 1 && crate::effects::is_constructor(fun);
                if !named
                    && let Some(arg) = arguments
                        .iter()
                        .find(|a| a.label.is_some() && a.implicit.is_none())
                {
                    let constructor = crate::effects::is_constructor(fun);
                    self.issue.get_or_insert((
                        arg.location.start,
                        if self.edition5 && constructor {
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

pub(crate) fn typed(
    module: &str,
    source: &str,
    ast: &TypedModule,
    edition5: bool,
) -> Result<(), Diagnostic> {
    let mut forms = Forms {
        source,
        edition5,
        issue: None,
    };
    for fun in &ast.definitions.functions {
        forms.visit_typed_function(fun);
        if let Some((at, message)) = forms.issue {
            return Err(error(module, at, message));
        }
        if let [Statement::Expression(expr)] = fun.body.as_slice()
            && !edition5
            && is_linear(source, expr)
        {
            return Err(error(
                module,
                expr.location().start,
                "Write a chain of two or more functions as inputs |> first second, with optional final ~p.",
            ));
        }
    }
    if edition5 {
        super::patterns::check(module, source, ast)?;
        super::endless::check(module, source, ast)?;
        super::pipes::check_typed(module, source, ast)?;
    }
    Ok(())
}
