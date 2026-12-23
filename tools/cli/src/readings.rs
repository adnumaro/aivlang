//! Read a request before implementing it. Issue the author's task, check each
//! reply and compare the checked rules. No step calls a model.
//! Open choices live in these reports. They are never syntax of the language.
use crate::{Diagnostic, decision, infra, operation::Sources, project, runtime};
use aiv_core::{
    ast::{
        BinOp, Statement, TypedExpr,
        visit::{self, Visit},
    },
    parse::{
        Token,
        lexer::{Spanned, make_equation_tokenizer},
    },
    strings::convert_string_escape_chars,
    type_::{Type, collapse_links},
};
use aiv_transition::show::{self, Message};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::{Path, PathBuf},
};

// Four replies over 19,683 situations took 8.4 CPU seconds and 0.7 GB in a release build.
const MAX_SITUATIONS: usize = 20_000;
// shortcut: facts tried for the reasons of one reply, raise it if a rule with many
// interacting facts reports reasons that list all of them.
const MAX_TRIED: usize = 10_000;
const ASSUMED: &str = "assumed";
const REASONS: &str = "The Kit cannot tell whether an assumed row contradicts a sentence or whether a cited sentence supports its row.";
const CITED: &str = "A number in the cited sentence closes the same literal, whatever the number refers to and whatever the comparison.";
const AGREEMENT: &str =
    "Agreement is not correctness. A guess that every author shares changes no answer.";
const SHARED: &str = "Shared assumptions cover rows that every author marked as assumed. One wrong citation hides the assumption.";

#[derive(clap::Args)]
pub struct Args {
    #[command(subcommand)]
    step: Step,
}

#[derive(clap::Subcommand)]
enum Step {
    /// Print the task for one author. Send it whole and unchanged.
    Ticket {
        request: PathBuf,
        /// Ask for the most different rule that still honors every sentence.
        #[arg(long)]
        contrast: bool,
    },
    /// Check one JSON reply. Report its assumed rows and open literals.
    Check { request: PathBuf, reply: PathBuf },
    /// Compare checked replies over situations derived from their own rules.
    Compare {
        request: PathBuf,
        #[arg(required = true, num_args = 2..)]
        replies: Vec<PathBuf>,
    },
}

fn invalid(code: &str, message: impl Into<Message>) -> Diagnostic {
    Diagnostic::project(code, message)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    /// The stored trial of 21 December 2026 has no edition. It is written in edition 4.
    #[serde(default = "stored")]
    edition: u8,
    decision: String,
    sentences: Vec<String>,
    inputs: Vec<String>,
    #[serde(default)]
    types: String,
    #[serde(skip)]
    header: String,
    #[serde(skip)]
    shape: Vec<Input>,
}

fn stored() -> u8 {
    4
}

struct Input {
    name: String,
    // Present for a record. A scalar input is its own single field.
    constructor: Option<String>,
    fields: Vec<(String, Kind)>,
}

#[derive(Clone, PartialEq)]
enum Kind {
    Bool,
    Int,
    Text,
    Enum(Vec<String>),
}

impl Request {
    fn load(path: &Path, sources: &mut Sources) -> Result<Self, Diagnostic> {
        let mut request: Self = toml::from_str(&decision::read(path)?).map_err(|e| {
            invalid(
                "RD01",
                format!("Invalid request file. {}", e.message().trim()),
            )
        })?;
        let line = |text: &str| !text.trim().is_empty() && !text.contains(char::is_control);
        if !line(&request.decision)
            || request.sentences.is_empty()
            || !request.sentences.iter().all(|s| line(s))
            || request.inputs.is_empty()
            || !matches!(request.edition, 4 | 5)
        {
            return Err(invalid(
                "RD01",
                "Give the decision and each sentence on one nonempty line. List at least one sentence and one input.",
            ));
        }
        request.header = "main".into();
        for input in &request.inputs {
            let (name, ty) = input
                .split_once(request.between())
                .filter(|(name, ty)| {
                    infra::identifier(name)
                        && !matches!(*name, "main" | "domain")
                        && ty.starts_with(|c: char| c.is_ascii_uppercase())
                        && ty.bytes().all(|c| c.is_ascii_alphanumeric())
                })
                .ok_or_else(|| {
                    let form = ["name", request.between(), "Type"].concat();
                    invalid("RD01", format!("Expected a {form} input · {input:?}"))
                })?;
            request.header += &request.typed(name, ty);
        }
        request.header += " =";
        let app = request.compile(&format!("{} False\n", request.header), sources)?;
        request.shape = shape(&app)?;
        Ok(request)
    }

    /// What stands between a name and its type.
    fn between(&self) -> &'static str {
        if self.edition == 5 { " " } else { ":" }
    }

    /// What names a type or a value of the request's own module.
    fn domain_prefix(&self) -> &'static str {
        if self.edition == 5 { "" } else { "domain." }
    }

    fn typed(&self, name: &str, ty: &str) -> String {
        let module = match ty {
            "Bool" | "Int" | "String" => "",
            _ => self.domain_prefix(),
        };
        format!(" {name}{}{module}{ty}", self.between())
    }

    // The policy of a module that holds one candidate rule or its parts.
    fn policy(&self, module: &str, exports: &[String]) -> String {
        let imports = if self.types.is_empty() {
            ""
        } else {
            "imports = [\"domain\"]\n"
        };
        format!("[modules.{module}]\nexports = {exports:?}\n{imports}\n")
    }

    fn domain(&self, manifest: &mut String, sources: &mut Sources) {
        if !self.types.is_empty() {
            manifest.push_str("[modules.domain]\nexports = []\n");
            sources.insert("domain".into(), self.types.clone());
        }
    }

    /// The normal check of one rule beside the request's own types.
    fn compile(&self, code: &str, sources: &mut Sources) -> Result<project::Checked, Diagnostic> {
        let mut manifest = format!(
            "edition = {}\nentry = \"main\"\n\n[modules.main]\nexports = [\"main\"]\n\n{}",
            self.edition,
            self.policy("reply", &["main".into()])
        );
        *sources = BTreeMap::from([
            ("main".into(), "main = Nil\n".into()),
            ("reply".into(), code.into()),
        ]);
        self.domain(&mut manifest, sources);
        project::check_given(&manifest, sources)
    }

    fn ticket(&self, contrast: bool) -> String {
        let mut text = String::from(
            "Work only from this message. Do not use any tool, read any file or look anything up. Reply with one JSON object and nothing else.\n\nA stakeholder says:\n",
        );
        for (i, sentence) in self.sentences.iter().enumerate() {
            text += &format!("[{}] \"{sentence}\"\n", i + 1);
        }
        text += &format!(
            "\nWrite one function in Aiv for this decision: {}\nYou cannot ask questions. Decide whatever is missing yourself.\n",
            self.decision
        );
        if contrast {
            text += "Other authors will write the most natural rule. Write the most different rule that still honors every sentence.\n";
        }
        if !self.types.is_empty() {
            text += &format!("\nTypes:\n{}\n", self.types.trim());
        }
        text += &format!(
            "
Aiv in one example. Rows are tried from top to bottom, the last row starts with _, each row is indented two spaces, results are True or False or a Bool expression. Operators: == != > >= < <= && || and ! for not. Compare inputs with each other or with a literal. Do not calculate, call a function or add another one. Write at least one condition row.
{}
  condition -> result
  _ -> result

Reply exactly in this shape:
{{\"code\": \"<the function, with that first line unchanged>\", \"why\": [{{\"row\": 1, \"from\": \"<reason>\"}}]}}
Give every row one reason, counting from 1 and including the last row. The reason is the number of the sentence that asks for the row, or \"{ASSUMED}\" for anything the stakeholder did not say. Every sentence needs at least one row. Every row before the last must decide at least one case that no earlier row decides.
",
            self.header
        );
        text
    }
}

fn shape(app: &project::Checked) -> Result<Vec<Input>, Diagnostic> {
    let unsupported = |name: &str| {
        invalid(
            "RD01",
            format!(
                "Input {name} needs Bool, Int, String, an enum without fields or one record of them with named fields."
            ),
        )
    };
    let custom = |ty: &Type| {
        let (module, name) = ty.named_type_name()?;
        let types = &app.modules.get(module.as_str())?.definitions.custom_types;
        types
            .iter()
            .find(|t| t.name == name && t.parameters.is_empty())
    };
    let kind = |ty: &Type| {
        Some(if ty.is_bool() {
            Kind::Bool
        } else if ty.is_int() {
            Kind::Int
        } else if ty.is_string() {
            Kind::Text
        } else {
            let constructors = &custom(ty)?.constructors;
            if constructors.iter().any(|c| !c.arguments.is_empty()) {
                return None;
            }
            Kind::Enum(constructors.iter().map(|c| c.name.to_string()).collect())
        })
    };
    let mut inputs = Vec::new();
    for arg in &app.modules["reply"].definitions.functions[0].arguments {
        let name = arg
            .get_variable_name()
            .expect("validated header")
            .to_string();
        let ty = collapse_links(arg.type_.clone());
        let (constructor, fields) = if let Some(kind) = kind(&ty) {
            (None, vec![(name.clone(), kind)])
        } else {
            let [record] = custom(&ty)
                .ok_or_else(|| unsupported(&name))?
                .constructors
                .as_slice()
            else {
                return Err(unsupported(&name));
            };
            let fields = record
                .arguments
                .iter()
                .map(|field| {
                    let (_, label) = field.label.as_ref()?;
                    Some((
                        label.to_string(),
                        kind(&collapse_links(field.type_.clone()))?,
                    ))
                })
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| unsupported(&name))?;
            (Some(record.name.to_string()), fields)
        };
        inputs.push(Input {
            name,
            constructor,
            fields,
        });
    }
    Ok(inputs)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    code: String,
    why: Vec<Why>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Why {
    row: usize,
    from: String,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Literal {
    Int(i64),
    Text(String),
}

impl Literal {
    fn is(&self, value: &Value) -> bool {
        match self {
            Self::Int(n) => value == n,
            Self::Text(text) => value == text,
        }
    }

    fn shown(&self) -> String {
        match self {
            Self::Int(n) => n.to_string(),
            Self::Text(text) => json!(text).to_string(),
        }
    }
}

/// A literal that its cited sentence never gives, with its comparison.
struct Open {
    literal: Literal,
    operator: Option<&'static str>,
}

struct Row {
    text: String,
    // The last row has none.
    condition: Option<String>,
    // None is an assumption.
    sentence: Option<usize>,
    open: Vec<Open>,
}

/// One side of a comparison.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Term {
    // The position across the fields of all inputs.
    Field(usize),
    Literal(Literal),
    Other,
}

/// What a rule reads and which terms it compares with each other.
struct Links<'a> {
    inputs: &'a [Input],
    read: BTreeSet<usize>,
    pairs: BTreeSet<(Term, Term)>,
    // By the position of the literal beside the comparison.
    operators: BTreeMap<u32, &'static str>,
}

impl Links<'_> {
    /// The compared terms. A record stands for its fields in order.
    fn terms(&self, mut expr: &TypedExpr) -> Vec<(Term, u32)> {
        while let TypedExpr::Block { statements, .. } = expr
            && let [Statement::Expression(inner)] = statements.as_slice()
        {
            expr = inner;
        }
        let term = match expr {
            TypedExpr::Int { int_value, .. } => {
                let value = int_value.to_string().parse();
                Term::Literal(Literal::Int(value.expect("the row check bounds integers")))
            }
            TypedExpr::String { value, .. } => {
                Term::Literal(Literal::Text(convert_string_escape_chars(value).into()))
            }
            TypedExpr::Call { arguments, .. } => {
                return arguments
                    .iter()
                    .flat_map(|a| self.terms(&a.value))
                    .collect();
            }
            TypedExpr::RecordAccess { record, index, .. } => {
                let mut fields = self.terms(record).into_iter().skip(*index as usize);
                return fields.next().into_iter().collect();
            }
            TypedExpr::Var { name, .. } => {
                let mut first = 0;
                for input in self.inputs {
                    let next = first + input.fields.len();
                    if input.name == name.as_str() {
                        return (first..next).map(|i| (Term::Field(i), 0)).collect();
                    }
                    first = next;
                }
                Term::Other
            }
            _ => Term::Other,
        };
        vec![(term, expr.location().start)]
    }
}

impl<'ast> Visit<'ast> for Links<'_> {
    fn visit_typed_expr(&mut self, expr: &'ast TypedExpr) {
        if matches!(expr, TypedExpr::RecordAccess { .. } | TypedExpr::Var { .. }) {
            for (term, _) in self.terms(expr) {
                if let Term::Field(i) = term {
                    self.read.insert(i);
                }
            }
        } else {
            visit::visit_typed_expr(self, expr);
        }
    }

    fn visit_typed_expr_bin_op(
        &mut self,
        location: &'ast src_span::SrcSpan,
        type_: &'ast std::sync::Arc<Type>,
        operator: &'ast BinOp,
        operator_start: &'ast u32,
        left: &'ast TypedExpr,
        right: &'ast TypedExpr,
    ) {
        if !matches!(operator, BinOp::And | BinOp::Or) {
            for (a, b) in self.terms(left).into_iter().zip(self.terms(right)) {
                for (term, at) in [&a, &b] {
                    if matches!(term, Term::Literal(_)) {
                        self.operators.insert(*at, operator.name());
                    }
                }
                self.pairs.insert((a.0, b.0));
            }
        }
        visit::visit_typed_expr_bin_op(
            self,
            location,
            type_,
            operator,
            operator_start,
            left,
            right,
        );
    }
}

struct Reply {
    name: String,
    code: String,
    rows: Vec<Row>,
    read: BTreeSet<usize>,
    pairs: BTreeSet<(Term, Term)>,
}

impl Reply {
    fn check(request: &Request, path: &Path, sources: &mut Sources) -> Result<Self, Diagnostic> {
        let text = decision::read(path)?;
        let answer: Answer = Some(text.trim_start())
            .filter(|text| text.starts_with('{'))
            .and_then(|text| serde_json::from_str(text).ok())
            .ok_or_else(|| {
                invalid(
                    "RD02",
                    "Expected one JSON object with code and why. Each reason holds a row number and from as text.",
                )
            })?;
        let code = answer.code.trim_end();
        if code.lines().next().map(str::trim_end) != Some(request.header.as_str()) {
            return Err(invalid(
                "RD02",
                format!("Start the function with this line · {}", request.header),
            ));
        }
        let mut lines = code.lines().skip(1).map(str::trim);
        if lines
            .find(|line| !line.is_empty())
            .is_some_and(|line| line.starts_with('_'))
        {
            return Err(invalid(
                "RD05",
                "Write at least one condition -> result row before the last row.",
            ));
        }
        let app = request.compile(&format!("{code}\n"), sources)?;
        let functions = &app.modules["reply"].definitions.functions;
        if functions.len() != 1 || !functions[0].return_type.is_bool() {
            return Err(Diagnostic::at(
                "RD05",
                "reply",
                0,
                "Write one function that returns True or False.",
            ));
        }
        let tokens = make_equation_tokenizer(code)
            .collect::<Result<Vec<_>, _>>()
            .expect("the checked rule has valid tokens");
        let mut rows = Vec::new();
        for line in tokens
            .split(|t| t.1 == Token::NewLine)
            .filter(|line| !line.is_empty())
            .skip(1)
        {
            rows.push(row(code, line)?);
        }
        let mut links = Links {
            inputs: &request.shape,
            read: BTreeSet::new(),
            pairs: BTreeSet::new(),
            operators: BTreeMap::new(),
        };
        links.visit_typed_function(&functions[0]);

        let mut reasons = BTreeMap::new();
        for Why { row, from } in answer.why {
            let sentence = from.parse::<usize>().ok();
            if !(from == ASSUMED
                || sentence.is_some_and(|n| (1..=request.sentences.len()).contains(&n)))
                || !(1..=rows.len()).contains(&row)
                || reasons.insert(row, sentence).is_some()
            {
                return Err(invalid(
                    "RD03",
                    format!(
                        "Invalid reason for row {row}. Give each of the {} rows one sentence from 1 to {} or \"{ASSUMED}\".",
                        rows.len(),
                        request.sentences.len()
                    ),
                ));
            }
        }
        if let Some(i) = (0..rows.len()).find(|i| !reasons.contains_key(&(i + 1))) {
            return Err(invalid(
                "RD03",
                format!("Row {} has no reason · {}", i + 1, rows[i].0),
            ));
        }
        if let Some(n) =
            (1..=request.sentences.len()).find(|n| !reasons.values().any(|r| *r == Some(*n)))
        {
            return Err(invalid(
                "RD04",
                format!(
                    "The request is unfinished. No row cites sentence {n} · {}",
                    request.sentences[n - 1]
                ),
            ));
        }
        let rows = rows
            .into_iter()
            .zip(reasons)
            .map(|((text, condition, literals), (_, sentence))| {
                let cited = sentence.map_or("", |n| &request.sentences[n - 1]);
                let open = literals
                    .into_iter()
                    .filter(|(literal, _)| !occurs(literal, cited))
                    .map(|(literal, at)| Open {
                        literal,
                        operator: links.operators.get(&at).copied(),
                    })
                    .collect();
                Row {
                    text,
                    condition,
                    sentence,
                    open,
                }
            })
            .collect();
        Ok(Self {
            name: path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("reply")
                .into(),
            code: format!("{code}\n"),
            rows,
            read: links.read,
            pairs: links.pairs,
        })
    }

    /// Count the situations that each row decides. A row that decides none
    /// implements nothing, so it cannot answer for a sentence.
    fn reach<'o>(
        &self,
        request: &Request,
        outcomes: impl Iterator<Item = &'o Verdict>,
    ) -> Result<Vec<usize>, Diagnostic> {
        let mut decides = vec![0; self.rows.len()];
        for verdict in outcomes {
            decides[verdict.row] += 1;
        }
        let last = self.rows.len() - 1;
        if let Some(i) = decides[..last].iter().position(|n| *n == 0) {
            return Err(invalid(
                "RD07",
                format!(
                    "Row {} never decides. Its condition cannot hold or earlier rows cover it · {}",
                    i + 1,
                    self.rows[i].text
                ),
            ));
        }
        // The language requires a last row even when the others decide everything.
        let cited = |row: &Row| row.sentence == self.rows[last].sentence;
        if decides[last] == 0
            && let Some(n) = self.rows[last].sentence
            && !self.rows[..last].iter().any(cited)
        {
            return Err(invalid(
                "RD04",
                format!(
                    "The request is unfinished. Only the last row cites sentence {n} and it never decides · {}",
                    request.sentences[n - 1]
                ),
            ));
        }
        Ok(decides)
    }

    fn report(&self, decides: &[usize]) -> Value {
        let rows: Vec<_> = self
            .rows
            .iter()
            .zip(decides)
            .enumerate()
            .map(|(i, (row, decides))| {
                let from = row.sentence.map_or(ASSUMED.into(), |n| n.to_string());
                json!({"row":i + 1,"rule":row.text,"from":from,"situations":decides})
            })
            .collect();
        let open: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .flat_map(|(i, row)| {
                row.open.iter().map(
                    move |o| json!({"row":i + 1,"literal":o.literal.shown(),"operator":o.operator}),
                )
            })
            .collect();
        json!({"ok":true,"rows":rows,"open":open,"limits":[REASONS, CITED]})
    }
}

/// The text of a row, its condition and its literals with their positions.
type Split = (String, Option<String>, Vec<(Literal, u32)>);

/// Split one row. The derived situations are complete only when inputs meet
/// other inputs or literals directly, so refuse the rest.
fn row(code: &str, line: &[Spanned]) -> Result<Split, Diagnostic> {
    use Token::*;
    let refuse = |at: u32| {
        Diagnostic::at(
            "RD05",
            "reply",
            at,
            "Write each row on one line as condition -> result. Compare inputs with each other or with a literal. Do not calculate or call a function.",
        )
    };
    let mut arrow = None;
    let mut literals = Vec::new();
    for (i, (start, token, _)) in line.iter().enumerate() {
        let literal = match token {
            RArrow if arrow.replace(i).is_none() => continue,
            Name { .. } if !matches!(line.get(i + 1), Some((_, LeftParen, _))) => continue,
            UpName { .. }
            | DiscardName { .. }
            | Dot
            | LeftParen
            | RightParen
            | AmperAmper
            | VbarVbar
            | Bang
            | EqualEqual
            | NotEqual
            | Less
            | LessEqual
            | Greater
            | GreaterEqual => continue,
            Int { int_value, .. } => {
                // JSON readers keep integers exact below 2^53.
                let value = int_value.to_string().parse::<i64>().ok();
                let value = value.filter(|n| n.unsigned_abs() < 1 << 52);
                Literal::Int(value.ok_or_else(|| {
                    Diagnostic::at(
                        "RD05",
                        "reply",
                        *start,
                        "Use integers between -4503599627370495 and 4503599627370495.",
                    )
                })?)
            }
            String { value } => Literal::Text(convert_string_escape_chars(value).into()),
            _ => return Err(refuse(*start)),
        };
        literals.push((literal, *start));
    }
    let slice = |tokens: &[Spanned]| {
        let (first, last) = (tokens[0].0, tokens[tokens.len() - 1].2);
        code[first as usize..last as usize].to_string()
    };
    let condition = &line[..arrow.ok_or_else(|| refuse(line[0].0))?];
    let last = matches!(condition, [(_, DiscardName { .. }, _)]);
    Ok((slice(line), (!last).then(|| slice(condition)), literals))
}

/// Whole numbers match by value, with or without thousands separators. Text
/// matches whole words. A number written in words counts as absent.
fn occurs(literal: &Literal, sentence: &str) -> bool {
    let wanted = match literal {
        Literal::Int(n) => *n,
        Literal::Text(text) => {
            return !text.is_empty()
                && sentence.match_indices(text).any(|(at, _)| {
                    !sentence[..at].ends_with(char::is_alphanumeric)
                        && !sentence[at + text.len()..].starts_with(char::is_alphanumeric)
                });
        }
    };
    let mut at = 0;
    let mut found = false;
    for run in sentence.split(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ','))) {
        let start = at + sentence[at..].find(run).unwrap_or(0);
        at = start + run.len();
        let run = run.trim_matches(['.', ',']);
        let mut groups = run.split(['.', ',']);
        let first = groups.next().unwrap_or("");
        let rest: Vec<_> = groups.collect();
        if first.is_empty()
            || !rest.is_empty()
                && (first.len() > 3 || first.starts_with('0') || rest.iter().any(|g| g.len() != 3))
        {
            continue;
        }
        let before = &sentence[..start];
        let negative = before
            .strip_suffix(['-', '−'])
            .is_some_and(|b| !b.ends_with(|c: char| c.is_ascii_digit()));
        let value = format!("{first}{}", rest.concat()).parse::<i64>();
        found |= value.is_ok_and(|n| wanted == if negative { -n } else { n });
    }
    found
}

/// Every literal, both neighbors and `inside` values from each interval. One
/// integer field needs one. Fields that meet need one each to appear in every order.
fn integers(literals: &BTreeSet<&Literal>, inside: usize) -> Vec<i128> {
    let edges: BTreeSet<i128> = literals
        .iter()
        .filter_map(|l| match l {
            Literal::Int(n) => Some(i128::from(*n)),
            Literal::Text(_) => None,
        })
        .flat_map(|n| [n - 1, n, n + 1])
        .collect();
    let k = inside as i128;
    let (Some(&low), Some(&high)) = (edges.first(), edges.last()) else {
        return (0..k).collect();
    };
    let sorted: Vec<_> = edges.iter().copied().collect();
    let mut pool = edges;
    pool.extend((1..=k).flat_map(|i| [low - i, high + i]));
    for pair in sorted.windows(2) {
        let (a, width) = (pair[0], pair[1] - pair[0]);
        if width <= k + 1 {
            pool.extend((1..width).map(|i| a + i));
        } else {
            pool.extend((1..=k).map(|i| a + width * i / (k + 1)));
        }
    }
    pool.into_iter().collect()
}

struct Field<'a> {
    path: String,
    kind: &'a Kind,
    // Fields that meet in a comparison share one group and one list of values.
    group: usize,
    // Aiv source beside the value shown in the report.
    values: Vec<(String, Value)>,
    // The values that are literals. Text lists them first, before fresh names.
    literals: BTreeSet<usize>,
}

impl Field<'_> {
    /// Values between the same two literals behave alike, and so do fresh names.
    fn place(&self, value: usize) -> usize {
        match self.kind {
            Kind::Int | Kind::Text => {
                let below = self.literals.range(..value).count();
                2 * below + usize::from(self.literals.contains(&value))
            }
            Kind::Bool | Kind::Enum(_) => value,
        }
    }

    fn describe(&self, places: &BTreeSet<usize>) -> Option<String> {
        let int = *self.kind == Kind::Int;
        let end = self.values.len() - 1;
        let shown = |i: usize| self.values[i].1.to_string();
        let used = (0..=end).filter(|v| places.contains(&self.place(*v)));
        let used: BTreeSet<_> = used.collect();
        if used.len() > end {
            return None;
        }
        if *self.kind == Kind::Text && used.contains(&end) {
            let missing = self.literals.difference(&used);
            let missing: Vec<_> = missing.map(|v| format!("!= {}", shown(*v))).collect();
            return Some(missing.join(" "));
        }
        // Consecutive integers form one range. The outermost values stand for
        // everything beyond them.
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for i in used {
            match runs.last_mut() {
                Some(run) if int && run.1 + 1 == i => run.1 = i,
                _ => runs.push((i, i)),
            }
        }
        let runs = runs.into_iter().map(|(first, last)| match (first, last) {
            (0, last) if int => format!("..{}", shown(last)),
            (first, last) if int && last == end => format!("{}..", shown(first)),
            (first, last) if first < last => format!("{}..{}", shown(first), shown(last)),
            _ => shown(first),
        });
        Some(runs.collect::<Vec<_>>().join(" or "))
    }
}

/// Something a rule can depend on: the place of a field among its literals, or
/// the order of two fields that meet. Text has no order, only equality.
struct Fact {
    field: usize,
    other: Option<usize>,
}

/// The values that some facts may take, by the position of each fact.
type Facts = BTreeMap<usize, BTreeSet<usize>>;

struct Situations<'a> {
    request: &'a Request,
    fields: Vec<Field<'a>>,
    rows: Vec<Vec<usize>>,
    facts: Vec<Fact>,
    // The value of every fact in every situation.
    table: Vec<Vec<usize>>,
}

impl<'a> Situations<'a> {
    fn derive(request: &'a Request, replies: &[Reply]) -> Result<Self, Diagnostic> {
        let mut fields: Vec<Field> = Vec::new();
        for input in &request.shape {
            for (name, kind) in &input.fields {
                fields.push(Field {
                    path: if input.constructor.is_some() {
                        format!("{}.{name}", input.name)
                    } else {
                        name.clone()
                    },
                    kind,
                    group: fields.len(),
                    values: Vec::new(),
                    literals: BTreeSet::new(),
                });
            }
        }
        let pairs: BTreeSet<_> = replies.iter().flat_map(|r| &r.pairs).collect();
        for pair in &pairs {
            if let (Term::Field(a), Term::Field(b)) = pair {
                let (from, to) = (fields[*a].group, fields[*b].group);
                for field in fields.iter_mut().filter(|f| f.group == from) {
                    field.group = to;
                }
            }
        }
        // A literal matters only to the fields that a rule compares with it.
        let mut literals = vec![BTreeSet::new(); fields.len()];
        for pair in &pairs {
            if let (Term::Field(field), Term::Literal(literal))
            | (Term::Literal(literal), Term::Field(field)) = pair
            {
                literals[fields[*field].group].insert(literal);
            }
        }
        let taken: BTreeSet<_> = literals.iter().flatten().map(|l| l.shown()).collect();
        let mut fresh = ('a'..='z')
            .map(String::from)
            .chain((1..).map(|n| format!("name {n}")))
            .filter(|name| !taken.contains(&json!(name).to_string()));
        for (group, known) in literals.iter().enumerate() {
            let members: Vec<_> = (0..fields.len())
                .filter(|i| fields[*i].group == group)
                .collect();
            let Some(first) = members.first() else {
                continue;
            };
            let values: Vec<_> = match fields[*first].kind {
                Kind::Bool => vec![("False".into(), json!(false)), ("True".into(), json!(true))],
                Kind::Int => integers(known, members.len())
                    .into_iter()
                    .map(|n| (n.to_string(), json!(n as i64)))
                    .collect(),
                Kind::Text => known
                    .iter()
                    .filter_map(|l| match l {
                        Literal::Text(text) => Some(text.clone()),
                        Literal::Int(_) => None,
                    })
                    .chain(fresh.by_ref().take(members.len()))
                    .map(|text| {
                        // Escape every character, so any text is a valid literal.
                        let escaped = text.chars().map(|c| format!("\\u{{{:x}}}", c as u32));
                        (format!("\"{}\"", escaped.collect::<String>()), json!(text))
                    })
                    .collect(),
                Kind::Enum(names) => names
                    .iter()
                    .map(|n| (format!("{}{n}", request.domain_prefix()), json!(n)))
                    .collect(),
            };
            for i in members {
                // No rule can tell the values of an unread field apart.
                let read = replies.iter().any(|r| r.read.contains(&i));
                fields[i].values = values[..if read { values.len() } else { 1 }].to_vec();
                let literal = |value: &(String, Value)| known.iter().any(|l| l.is(&value.1));
                fields[i].literals = (0..fields[i].values.len())
                    .filter(|v| literal(&values[*v]))
                    .collect();
            }
        }
        let mut rows = vec![vec![]];
        for (i, field) in fields.iter().enumerate() {
            let mut next = Vec::new();
            for prefix in rows {
                // Renaming a fresh name changes no comparison. Introduce fresh
                // names in order so that each pattern of equal texts appears once.
                let limit = if *field.kind == Kind::Text {
                    let used = (0..i)
                        .filter(|j| fields[*j].group == field.group)
                        .map(|j| prefix[j] + 1)
                        .fold(field.literals.len(), usize::max);
                    field.values.len().min(used + 1)
                } else {
                    field.values.len()
                };
                for value in 0..limit {
                    let mut row: Vec<usize> = prefix.clone();
                    row.push(value);
                    next.push(row);
                }
                if next.len() > MAX_SITUATIONS {
                    return Err(too_many(&fields, &literals, replies.len()));
                }
            }
            rows = next;
        }
        let mut facts: Vec<Fact> = Vec::new();
        for (field, own) in fields.iter().enumerate() {
            facts.push(Fact { field, other: None });
            if matches!(own.kind, Kind::Int | Kind::Text) {
                let peers = (0..field).filter(|j| fields[*j].group == own.group);
                facts.extend(peers.map(|j| Fact {
                    field,
                    other: Some(j),
                }));
            }
        }
        // Yes-or-no facts and names explain a refusal before limits do.
        facts.sort_by_key(|f| (*fields[f.field].kind == Kind::Int, f.other.is_some()));
        let value = |row: &Vec<usize>, fact: &Fact| match fact.other {
            None => fields[fact.field].place(row[fact.field]),
            Some(other) if *fields[other].kind == Kind::Text => {
                usize::from(row[fact.field] == row[other])
            }
            Some(other) => (row[fact.field].cmp(&row[other]) as i8 + 1) as usize,
        };
        let table = rows
            .iter()
            .map(|row| facts.iter().map(|fact| value(row, fact)).collect())
            .collect();
        Ok(Self {
            request,
            fields,
            rows,
            facts,
            table,
        })
    }

    /// The Aiv arguments of one situation.
    fn call(&self, row: &[usize]) -> String {
        let mut values = row.iter().zip(&self.fields).map(|(i, f)| &f.values[*i].0);
        let arguments: Vec<_> = self
            .request
            .shape
            .iter()
            .map(|input| {
                let fields: Vec<_> = values
                    .by_ref()
                    .take(input.fields.len())
                    .map(String::as_str)
                    .collect();
                match &input.constructor {
                    Some(name) if self.request.edition == 5 && fields.len() > 1 => {
                        let names = input.fields.iter().map(|(name, _)| name);
                        let fields = names
                            .zip(fields)
                            .map(|(name, value)| format!("{name}: {value}"));
                        format!("{name}({})", fields.collect::<Vec<_>>().join(", "))
                    }
                    Some(name) => {
                        let module = self.request.domain_prefix();
                        format!("{module}{name}({})", fields.join(", "))
                    }
                    None => fields.concat(),
                }
            })
            .collect();
        arguments.join(", ")
    }

    fn case(&self, row: &[usize]) -> Value {
        let mut values = row.iter().zip(&self.fields).map(|(i, f)| &f.values[*i].1);
        let mut case = Map::new();
        for input in &self.request.shape {
            let value = if input.constructor.is_some() {
                let names = input.fields.iter().map(|(name, _)| name.clone());
                Value::Object(names.zip(values.by_ref().cloned()).collect())
            } else {
                values.next().expect("one value per field").clone()
            };
            case.insert(input.name.clone(), value);
        }
        Value::Object(case)
    }

    fn holds(&self, facts: &Facts, situation: usize) -> bool {
        let row = &self.table[situation];
        facts.iter().all(|(k, values)| values.contains(&row[*k]))
    }

    /// Name the facts that hold less than their full range.
    fn describe(&self, facts: &Facts) -> Value {
        let mut parts: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        let relations = facts
            .iter()
            .filter(|(k, _)| self.facts[**k].other.is_some());
        let places = facts
            .iter()
            .filter(|(k, _)| self.facts[**k].other.is_none());
        for (k, values) in relations.chain(places) {
            let fact = &self.facts[*k];
            let field = &self.fields[fact.field];
            let part = match fact.other {
                None => field.describe(values),
                Some(other) => {
                    let has = |v| values.contains(&v);
                    let sign = match (has(0), has(1), has(2)) {
                        (true, false, false) if *field.kind == Kind::Text => Some("!="),
                        _ if *field.kind == Kind::Text && has(0) => None,
                        (false, true, false) => Some("=="),
                        (true, false, false) => Some("<"),
                        (true, true, false) => Some("<="),
                        (false, false, true) => Some(">"),
                        (false, true, true) => Some(">="),
                        (true, false, true) => Some("!="),
                        _ => None,
                    };
                    sign.map(|sign| format!("{sign} {}", self.fields[other].path))
                }
            };
            parts.entry(&field.path).or_default().extend(part);
        }
        let parts = parts.into_iter().filter(|(_, parts)| !parts.is_empty());
        parts
            .map(|(path, parts)| (path.to_string(), json!(parts.join(" "))))
            .collect::<Map<_, _>>()
            .into()
    }

    /// Describe a group. Also count the other situations that this covers.
    fn range(&self, group: &[usize]) -> (Value, usize) {
        let mut facts: Facts = (0..self.facts.len())
            .map(|k| (k, group.iter().map(|i| self.table[*i][k]).collect()))
            .collect();
        let covers = |facts: &Facts| {
            (0..self.rows.len())
                .filter(|i| self.holds(facts, *i))
                .count()
        };
        let covered = covers(&facts);
        // Leave out an order that the ranges already imply.
        for k in (0..self.facts.len()).filter(|k| self.facts[*k].other.is_some()) {
            let order = facts.remove(&k).expect("every fact");
            if covers(&facts) > covered {
                facts.insert(k, order);
            }
        }
        (self.describe(&facts), covered - group.len())
    }
}

fn too_many(fields: &[Field], literals: &[BTreeSet<&Literal>], replies: usize) -> Diagnostic {
    let mut parts = Vec::new();
    for (group, literals) in literals.iter().enumerate() {
        let members: Vec<_> = fields.iter().filter(|f| f.group == group).collect();
        let Some(values) = members.first().map(|f| f.values.len()).filter(|n| *n > 2) else {
            continue;
        };
        let names: Vec<_> = members.iter().map(|f| f.path.as_str()).collect();
        let mut part = format!("{} · {values} values", names.join(", "));
        if members.len() > 1 {
            part += " each because the rules compare them";
        }
        if !literals.is_empty() {
            let shown: Vec<_> = literals.iter().map(|l| l.shown()).collect();
            part += &format!(" · literals {}", shown.join(", "));
        }
        parts.push(part);
    }
    let fewer = if replies > 1 {
        "Compare fewer replies or split"
    } else {
        "Split"
    };
    invalid(
        "RD06",
        format!(
            "These rules need more than {MAX_SITUATIONS} situations. {fewer} the request into smaller decisions. These values multiply: {}.",
            parts.join(" × ")
        ),
    )
}

/// Why one reply gives one of its two answers. This reads only its answers, so
/// two spellings of one rule have the same reasons.
struct Reasons {
    // Each is a smallest set of facts under which the answer is always the same.
    all: Vec<Facts>,
    // For each situation with this answer, the reasons that hold, best first.
    held: Vec<Vec<usize>>,
    // One best reason for every such situation.
    chosen: BTreeSet<usize>,
}

impl Reasons {
    /// The fewest reasons that still explain these situations.
    fn fewest(&self, situations: &[usize]) -> BTreeSet<usize> {
        let held: Vec<_> = situations.iter().map(|i| &self.held[*i]).collect();
        let mut kept: BTreeSet<usize> = held.iter().copied().flatten().copied().collect();
        for n in (0..self.all.len()).rev() {
            let other = |m: &usize| *m != n && kept.contains(m);
            if held.iter().all(|held| held.iter().any(other)) {
                kept.remove(&n);
            }
        }
        kept
    }
}

/// What a reply told apart, and its answer.
type Cell = (Vec<usize>, bool);

/// Rename one value of a fact as another, unless the reply tells them apart.
fn join(cells: &mut Vec<Cell>, k: usize, from: usize, to: usize) -> bool {
    let mut answers = HashMap::new();
    for (cell, allow) in cells.iter() {
        let mut cell = cell.clone();
        if cell[k] == from {
            cell[k] = to;
        }
        if *answers.entry(cell).or_insert(*allow) != *allow {
            return false;
        }
    }
    *cells = answers.into_iter().collect();
    true
}

/// Join the values of each fact that the reply never tells apart. Return the
/// new name of every value.
fn classes(situations: &Situations<'_>, cells: &mut Vec<Cell>) -> Vec<BTreeMap<usize, usize>> {
    let mut names = Vec::new();
    for (k, fact) in situations.facts.iter().enumerate() {
        let field = &situations.fields[fact.field];
        let values: BTreeSet<usize> = cells.iter().map(|(cell, _)| cell[k]).collect();
        let mut name: BTreeMap<usize, usize> = values.iter().map(|v| (*v, *v)).collect();
        let last = *values.last().expect("at least one situation");
        match field.kind {
            Kind::Int if fact.other.is_none() => {
                let mut runs: Vec<usize> = Vec::new();
                for v in values {
                    match runs.last() {
                        Some(run) if join(cells, k, v, *run) => {
                            name.insert(v, *run);
                        }
                        _ => runs.push(v),
                    }
                }
                // A range without one of its integers is one fact. Other separate
                // ranges come from different limits.
                for j in 2..runs.len() {
                    let [low, middle, high] = [runs[j - 2], runs[j - 1], runs[j]];
                    let single = |run: usize| {
                        let places = (0..field.values.len()).map(|v| name.get(&field.place(v)));
                        places.filter(|name| *name == Some(&run)).count() == 1
                    };
                    if single(middle) && !single(low) && !single(high) && join(cells, k, high, low)
                    {
                        let same = name.values_mut().filter(|n| **n == high);
                        same.for_each(|n| *n = low);
                        runs[j] = low;
                    }
                }
            }
            // A text that the reply never names is like any other text.
            Kind::Text if fact.other.is_none() => {
                for v in values {
                    if v != last && last.is_multiple_of(2) && join(cells, k, v, last) {
                        name.insert(v, last);
                    }
                }
            }
            // Name most of the values together and the exceptions apart.
            _ => {
                for first in &values {
                    let mut joined = cells.clone();
                    let alike: Vec<_> = values
                        .iter()
                        .filter(|v| *v == first || join(&mut joined, k, **v, *first))
                        .collect();
                    if 2 * alike.len() > values.len() {
                        *cells = joined;
                        name.extend(alike.into_iter().map(|v| (*v, *first)));
                        break;
                    }
                }
            }
        }
        names.push(name);
    }
    names
}

/// The reasons for one answer of the reply at this position.
fn reasons(
    situations: &Situations<'_>,
    outcomes: &[Outcome],
    reply: usize,
    answer: bool,
) -> Reasons {
    let answers: Vec<bool> = outcomes.iter().map(|o| o[reply].allow != answer).collect();
    let cells: HashSet<Cell> = situations
        .table
        .iter()
        .cloned()
        .zip(answers.iter().copied())
        .collect();
    let mut cells: Vec<Cell> = cells.into_iter().collect();
    let names = classes(situations, &mut cells);
    let count = |k: usize| names[k].values().collect::<BTreeSet<_>>().len();
    let relevant: Vec<usize> = (0..names.len()).filter(|k| count(*k) > 1).collect();
    let (others, wanted): (Vec<_>, Vec<_>) = cells.into_iter().partition(|(_, other)| *other);

    // Try few facts before many. Stop once every situation has a reason.
    let project =
        |cell: &Cell, facts: &[usize]| facts.iter().map(|k| cell.0[*k]).collect::<Vec<_>>();
    let mut found: Vec<Vec<Vec<usize>>> = vec![vec![]; wanted.len()];
    let mut tried = 0;
    let mut level: Vec<Vec<usize>> = vec![vec![]];
    while found.iter().any(Vec::is_empty) {
        if level.is_empty() || tried > MAX_TRIED {
            for found in found.iter_mut().filter(|f| f.is_empty()) {
                found.push(relevant.clone());
            }
            break;
        }
        for facts in &level {
            let open: HashSet<_> = others.iter().map(|cell| project(cell, facts)).collect();
            for (cell, found) in wanted.iter().zip(&mut found) {
                let smaller = found.iter().any(|f| f.iter().all(|k| facts.contains(k)));
                if !smaller && !open.contains(&project(cell, facts)) {
                    found.push(facts.clone());
                }
            }
        }
        tried += level.len();
        let longer = |facts: &Vec<usize>| {
            let last = facts.last().copied();
            let next = relevant
                .iter()
                .filter(move |k| last.is_none_or(|last| **k > last));
            next.map(|k| [facts.as_slice(), &[*k]].concat())
                .collect::<Vec<_>>()
        };
        level = level.iter().flat_map(longer).collect();
    }

    // A reason that alone explains some situation comes first.
    let mut only = HashSet::new();
    let mut known = BTreeSet::new();
    for (cell, found) in wanted.iter().zip(&found) {
        for facts in found {
            let reason = (facts.clone(), project(cell, facts));
            if found.len() == 1 {
                only.insert(reason.clone());
            }
            known.insert(reason);
        }
    }
    let mut known: Vec<_> = known.into_iter().collect();
    known.sort_by_key(|reason| (!only.contains(reason), reason.0.len()));
    let ids: HashMap<_, _> = known.iter().enumerate().map(|(n, r)| (r, n)).collect();
    let by_cell: HashMap<_, _> = wanted.iter().map(|(cell, _)| cell).zip(&found).collect();
    let held: Vec<Vec<usize>> = situations
        .table
        .iter()
        .zip(answers)
        .map(|(row, other)| {
            if other {
                return vec![];
            }
            let row = row.iter().zip(&names).map(|(value, names)| names[value]);
            let cell = (row.collect(), false);
            let mut held: Vec<_> = by_cell[&cell.0]
                .iter()
                .map(|facts| ids[&(facts.clone(), project(&cell, facts))])
                .collect();
            held.sort_unstable();
            // Reasons that explain nothing alone matter only without a better one.
            if only.contains(&known[held[0]]) {
                held.retain(|id| only.contains(&known[*id]));
            }
            held
        })
        .collect();
    let chosen = held
        .iter()
        .filter_map(|held| held.first().copied())
        .collect();
    let all = known
        .iter()
        .map(|(facts, values)| {
            let same = |(k, value): (&usize, &usize)| {
                let same = names[*k].iter().filter(|(_, name)| *name == value);
                (*k, same.map(|(v, _)| *v).collect())
            };
            facts.iter().zip(values).map(same).collect()
        })
        .collect();
    Reasons { all, held, chosen }
}

/// The row that decides one situation and its answer.
struct Verdict {
    row: usize,
    allow: bool,
}

/// One verdict for each reply.
type Outcome = Vec<Verdict>;

/// Compile one Aiv program that asks every rule about every situation. It also
/// asks which conditions hold, so that nothing here evaluates one.
fn observe<'a>(
    request: &'a Request,
    replies: &[Reply],
) -> Result<(Situations<'a>, Vec<Outcome>), Diagnostic> {
    let situations = Situations::derive(request, replies)?;
    let mut sources = Sources::new();
    let mut rules = String::new();
    let mut imports = String::from("\"aiv/console\"");
    let mut asks = Vec::new();
    let names: Vec<_> = (0..request.inputs.len()).map(|i| format!("x{i}")).collect();
    let values = names.join(", ");
    let inputs = request
        .header
        .strip_prefix("main")
        .expect("generated header");
    for (i, reply) in replies.iter().enumerate() {
        let mut tests = String::new();
        let mut holds = Vec::new();
        for (n, condition) in reply
            .rows
            .iter()
            .filter_map(|r| r.condition.as_ref())
            .enumerate()
        {
            holds.push(format!("holds_{n}"));
            tests += &format!("holds_{n}{inputs} {condition}\n\n");
        }
        for (module, code, exports) in [
            (format!("rule_{i}"), reply.code.clone(), vec!["main".into()]),
            (format!("rows_{i}"), tests, holds),
        ] {
            rules += &request.policy(&module, &exports);
            imports += &format!(", \"{module}\"");
            asks.extend(
                exports
                    .iter()
                    .map(|f| format!("bit({module}.{f}({values}))")),
            );
            sources.insert(module, code);
        }
    }
    if !request.types.is_empty() {
        imports += ", \"domain\"";
    }
    let mut manifest = format!(
        "edition = {}\nentry = \"probe\"\n\n[modules.probe]\nexports = [\"main\"]\nimports = [{imports}]\ngrants = [\"Print\"]\n\n{rules}",
        request.edition
    );
    request.domain(&mut manifest, &mut sources);
    let mut header = String::from("ask");
    for (name, input) in names.iter().zip(&request.inputs) {
        let ty = input
            .split_once(request.between())
            .expect("validated input")
            .1;
        header += &request.typed(name, ty);
    }
    let mut probe = format!(
        "bit ok = case ok\n  True -> \"1\"\n  False -> \"0\"\n\n{header} = {}\n",
        asks.join(" <> ")
    );
    let mut calls = Vec::new();
    for (i, chunk) in situations.rows.chunks(64).enumerate() {
        let chunk: Vec<_> = chunk
            .iter()
            .map(|row| format!("ask({})", situations.call(row)))
            .collect();
        probe += &format!("\nsome_{i} = {}\n", chunk.join(" <> "));
        calls.push(format!(
            "some_{i}{}",
            if request.edition == 5 { "" } else { "()" }
        ));
    }
    let print = if request.edition == 5 { "print" } else { "~p" };
    probe += &format!("\nmain!Print = {print}({})\n", calls.join(" <> "));
    sources.insert("probe".into(), probe);

    let app = project::check_given(&manifest, &mut sources)?;
    let dir = tempfile::tempdir()?;
    let program = runtime::compile(&app, dir.path())?;
    // Checked rows hold comparisons only, so every rule terminates.
    let output = aivlang::beam_command("escript", &[])
        .arg(program)
        .output()?;
    let answers = output.stdout.trim_ascii_end();
    if !output.status.success() || answers.len() != situations.rows.len() * asks.len() {
        return Err(invalid(
            "RD06",
            "The compiled rules did not answer every situation. Check Erlang/OTP.",
        ));
    }
    let outcomes = answers
        .chunks(asks.len())
        .map(|mut answers| {
            let verdict = |reply: &Reply| {
                let (own, rest) = answers.split_at(reply.rows.len());
                answers = rest;
                let last = reply.rows.len() - 1;
                let row = own[1..]
                    .iter()
                    .position(|holds| *holds == b'1')
                    .unwrap_or(last);
                Verdict {
                    row,
                    allow: own[0] == b'1',
                }
            };
            replies.iter().map(verdict).collect()
        })
        .collect();
    Ok((situations, outcomes))
}

/// Why one reply stands on its side of a decision.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    Refuse(usize),
    // The facts that keep the case out of its own similar refusals.
    Allow(Facts),
}

fn compare(replies: &[Reply], situations: &Situations<'_>, outcomes: &[Outcome]) -> Value {
    let differs = |i: usize| outcomes[i].iter().any(|v| v.allow != outcomes[i][0].allow);
    let rows = |group: &[usize], side: &[usize]| -> BTreeSet<&str> {
        let pairs = group
            .iter()
            .flat_map(|i| side.iter().map(move |r| (*i, *r)));
        pairs
            .map(|(i, r)| replies[r].rows[outcomes[i][r].row].text.as_str())
            .collect()
    };

    let explain = |answer: bool| -> Vec<Reasons> {
        let each = 0..replies.len();
        each.map(|r| reasons(situations, outcomes, r, answer))
            .collect()
    };
    let (refusals, permits) = (explain(false), explain(true));
    let clashes: Vec<usize> = (0..outcomes.len()).filter(|i| differs(*i)).collect();
    let refuses = |i: usize, r: usize| !outcomes[i][r].allow;

    // Prefer an explanation about the same facts for every refusal.
    let kept: Vec<_> = (0..replies.len())
        .map(|r| {
            let refused: Vec<_> = clashes.iter().copied().filter(|i| refuses(*i, r)).collect();
            refusals[r].fewest(&refused)
        })
        .collect();
    let refused = |i: usize| -> BTreeMap<usize, usize> {
        let about = |r: usize, n: usize| refusals[r].all[n].keys().copied().collect::<Vec<_>>();
        let held = |r: usize| -> Vec<usize> {
            let held = refusals[r].held[i].iter().copied();
            held.filter(|n| kept[r].contains(n)).collect()
        };
        let held: BTreeMap<_, _> = (0..replies.len())
            .filter(|r| refuses(i, *r))
            .map(|r| (r, held(r)))
            .collect();
        let (first, reasons) = held.first_key_value().expect("a clash has a refusal");
        let shared = reasons
            .iter()
            .map(|n| about(*first, *n))
            .filter(|facts| {
                let mut each = held.iter();
                each.all(|(r, held)| held.iter().any(|n| about(*r, *n) == *facts))
            })
            .min_by_key(|facts| (facts.len(), facts.clone()));
        held.iter()
            .map(|(r, held)| {
                let same = held.iter().find(|n| Some(about(*r, **n)) == shared);
                (*r, *same.unwrap_or(&held[0]))
            })
            .collect()
    };
    let refused: Vec<_> = clashes.iter().map(|i| refused(*i)).collect();

    // A reply that allows a case may still refuse others like it. Two refusals
    // are alike if they share a field and can hold together. A reply that always
    // refuses is like every other.
    let mut related = HashMap::new();
    let mut alike = |(a, n): (usize, usize), (b, m): (usize, usize)| {
        *related.entry((a, n, b, m)).or_insert_with(|| {
            let fields = |facts: &Facts| -> BTreeSet<usize> {
                let facts = facts.keys().map(|k| &situations.facts[*k]);
                facts
                    .flat_map(|f| [Some(f.field), f.other])
                    .flatten()
                    .collect()
            };
            let (one, two) = (&refusals[a].all[n], &refusals[b].all[m]);
            let both = |i| situations.holds(one, i) && situations.holds(two, i);
            one.is_empty()
                || !fields(one).is_disjoint(&fields(two)) && (0..outcomes.len()).any(both)
        })
    };
    let mut near = |refused: &BTreeMap<usize, usize>, r: usize| -> Vec<usize> {
        let own = refusals[r].chosen.iter().copied();
        own.filter(|n| refused.iter().any(|(a, m)| alike((*a, *m), (r, *n))))
            .collect()
    };
    let near: Vec<Vec<_>> = refused
        .iter()
        .map(|refused| (0..replies.len()).map(|r| near(refused, r)).collect())
        .collect();
    let permitted: Vec<_> = (0..replies.len())
        .map(|r| {
            let similar = clashes.iter().zip(&near);
            let similar = similar.filter(|(i, near)| !refuses(**i, r) && !near[r].is_empty());
            permits[r].fewest(&similar.map(|(i, _)| *i).collect::<Vec<_>>())
        })
        .collect();

    let mut decisions: BTreeMap<Vec<Side>, Vec<usize>> = BTreeMap::new();
    for ((i, refused), near) in clashes.iter().zip(&refused).zip(&near) {
        let sides = (0..replies.len()).map(|r| {
            if let Some(n) = refused.get(&r) {
                return Side::Refuse(*n);
            }
            let mut held = permits[r].held[*i].iter();
            let Some(n) = held
                .find(|n| permitted[r].contains(n))
                .filter(|_| !near[r].is_empty())
            else {
                return Side::Allow(Facts::new());
            };
            let opposes = |k: &usize, values: &BTreeSet<usize>| {
                let mut near = near[r].iter().filter_map(|n| refusals[r].all[*n].get(k));
                near.any(|refused| refused.is_disjoint(values))
            };
            let facts = permits[r].all[*n].iter().filter(|(k, v)| opposes(k, v));
            Side::Allow(facts.map(|(k, v)| (*k, v.clone())).collect())
        });
        decisions.entry(sides.collect()).or_default().push(*i);
    }
    let mut decisions: Vec<_> = decisions.into_iter().collect();
    decisions.sort_by_key(|(_, group)| group[0]);
    let open: Vec<_> = decisions
        .iter()
        .map(|(sides, group)| {
            // Show a case that the same reply has no other reason to refuse.
            let clear: Vec<_> = group
                .iter()
                .filter(|i| refusals.iter().all(|why| why.held[**i].len() < 2))
                .collect();
            let example = clear
                .get(clear.len() / 2)
                .map_or(group[group.len() / 2], |i| **i);
            let side = |allowed: bool| {
                let side: Vec<usize> = (0..replies.len())
                    .filter(|r| matches!(sides[*r], Side::Allow(_)) == allowed)
                    .collect();
                let names: Vec<_> = side.iter().map(|r| &replies[*r].name).collect();
                let mut because: Vec<Value> = Vec::new();
                for r in &side {
                    let facts = match &sides[*r] {
                        Side::Refuse(n) => &refusals[*r].all[*n],
                        Side::Allow(facts) => facts,
                    };
                    let shown = situations.describe(facts);
                    if !facts.is_empty() && !because.contains(&shown) {
                        because.push(shown);
                    }
                }
                json!({"replies":names,"rows":rows(group, &side),"because":because})
            };
            let (range, others) = situations.range(group);
            json!({
                "case":situations.case(&situations.rows[example]),
                "where":range, "situations":group.len(), "where_also_covers":others,
                "allow":side(true), "refuse":side(false), "allows_less":"refuse"
            })
        })
        .collect();

    // Every author decided these situations with a row that no sentence asks for.
    let all: Vec<usize> = (0..replies.len()).collect();
    let mut assumed: BTreeMap<Vec<usize>, Vec<usize>> = BTreeMap::new();
    for i in 0..outcomes.len() {
        let guess = |r: &usize| replies[*r].rows[outcomes[i][*r].row].sentence.is_none();
        if !differs(i) && all.iter().all(guess) {
            let deciding = outcomes[i].iter().map(|v| v.row).collect();
            assumed.entry(deciding).or_default().push(i);
        }
    }
    let assumptions: Vec<_> = assumed
        .values()
        .map(|group| {
            // Fresh names come last, where fewer inputs coincide.
            let example = group[group.len() - 1];
            let (range, others) = situations.range(group);
            json!({
                "case":situations.case(&situations.rows[example]),
                "where":range, "where_also_covers":others,
                "allowed":outcomes[example][0].allow, "rows":rows(group, &all)
            })
        })
        .collect();

    let mut choices: BTreeMap<&Literal, (BTreeSet<&str>, BTreeSet<&str>)> = BTreeMap::new();
    for reply in replies {
        for choice in reply.rows.iter().flat_map(|row| &row.open) {
            let (operators, names) = choices.entry(&choice.literal).or_default();
            operators.extend(choice.operator);
            names.insert(&reply.name);
        }
    }
    let shared: Vec<_> = choices
        .iter()
        .filter(|(_, (_, names))| names.len() == replies.len())
        .map(|(literal, _)| literal.shown())
        .collect();
    let literals: Vec<_> = choices
        .iter()
        .map(|(literal, (operators, names))| {
            json!({"literal":literal.shown(),"operators":operators,"replies":names})
        })
        .collect();
    let names: Vec<_> = replies.iter().map(|r| &r.name).collect();
    json!({
        "ok":true, "replies":names, "situations":outcomes.len(),
        "agree":(0..outcomes.len()).filter(|i| !differs(*i)).count(),
        "open_decisions":open, "open_literals":literals,
        "shared_by_all":{"assumptions":assumptions,"literals":shared},
        "limits":[AGREEMENT, REASONS, SHARED, CITED]
    })
}

pub fn run(args: &Args, sources: &mut Sources) -> Result<(), Diagnostic> {
    match &args.step {
        Step::Ticket { request, contrast } => {
            show::page(&Request::load(request, sources)?.ticket(*contrast));
        }
        Step::Check { request, reply } => {
            let request = Request::load(request, sources)?;
            let reply = Reply::check(&request, reply, sources)?;
            let (_, outcomes) = observe(&request, std::slice::from_ref(&reply))?;
            let decides = reply.reach(&request, outcomes.iter().map(|o| &o[0]))?;
            show::json(&reply.report(&decides));
        }
        Step::Compare { request, replies } => {
            let request = Request::load(request, sources)?;
            let mut checked: Vec<Reply> = Vec::new();
            let blame = |path: &PathBuf, mut error: Diagnostic| {
                error.details = Some(Box::new(json!({"reply":path})));
                error
            };
            for path in replies {
                let reply = Reply::check(&request, path, sources).map_err(|e| blame(path, e))?;
                if checked.iter().any(|other| other.name == reply.name) {
                    return Err(invalid(
                        "RD06",
                        format!("Give each reply its own file name · {}", reply.name),
                    ));
                }
                checked.push(reply);
            }
            let (situations, outcomes) = observe(&request, &checked)?;
            for (r, (reply, path)) in checked.iter().zip(replies).enumerate() {
                let own = outcomes.iter().map(|o| &o[r]);
                reply.reach(&request, own).map_err(|e| blame(path, e))?;
            }
            show::json(&compare(&checked, &situations, &outcomes));
        }
    }
    Ok(())
}
