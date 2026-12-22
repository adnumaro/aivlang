//! Read a request before implementing it. Issue the author's task, check each
//! reply and compare the checked rules. No step calls a model.
//! Open choices live in these reports. They are never Edition 4 syntax.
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
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

// A debug build compared six replies over 9,744 situations in 4.3 CPU seconds.
const MAX_SITUATIONS: usize = 10_000;
const MAX_PARTS: usize = 128;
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

fn invalid(code: &str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::project(code, message)
}

fn qualified(ty: &str) -> String {
    let module = if matches!(ty, "Bool" | "Int" | "String") {
        ""
    } else {
        "domain."
    };
    format!("{module}{ty}")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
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
        {
            return Err(invalid(
                "RD01",
                "Give the decision and each sentence on one nonempty line. List at least one sentence and one input.",
            ));
        }
        request.header = "main".into();
        for input in &request.inputs {
            let (name, ty) = input
                .split_once(':')
                .filter(|(name, ty)| {
                    infra::identifier(name)
                        && !matches!(*name, "main" | "domain")
                        && ty.starts_with(|c: char| c.is_ascii_uppercase())
                        && ty.bytes().all(|c| c.is_ascii_alphanumeric())
                })
                .ok_or_else(|| {
                    invalid("RD01", format!("Expected a name:Type input · {input:?}"))
                })?;
            request.header += &format!(" {name}:{}", qualified(ty));
        }
        request.header += " =";
        let app = request.compile(&format!("{} False\n", request.header), sources)?;
        request.shape = shape(&app)?;
        Ok(request)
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
            "edition = 4\nentry = \"main\"\n\n[modules.main]\nexports = [\"main\"]\n\n{}",
            self.policy("reply", &["main".into()])
        );
        *sources = BTreeMap::from([
            ("main".into(), "main = Nil\n".into()),
            ("reply".into(), code.into()),
        ]);
        self.domain(&mut manifest, sources);
        project::check_config(&manifest, sources)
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
Aiv in one example. Rows are tried from top to bottom, the last row starts with _, each row is indented two spaces, results are True or False or a Bool expression. Operators: == != > >= < <= && || and ! for not. Compare inputs with each other or with a literal. Do not calculate, call a function or add another one.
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
    // None is an assumption.
    sentence: Option<usize>,
    open: Vec<Open>,
}

/// One reason for an answer. `a || b -> False` has two and so does a final
/// `!a && b`. The first part whose condition holds decides, like a row.
struct Part {
    row: usize,
    // The comparisons that have to hold together. None always holds.
    tests: Vec<String>,
    allow: bool,
}

/// A comparison that every part with the other answer requires, negated. It
/// explains why a rule falls through to its last row.
struct Lack {
    allow: bool,
    test: String,
}

fn lacks(parts: &[Part]) -> Vec<Lack> {
    let mut lacks = Vec::new();
    for allow in [false, true] {
        let others: Vec<_> = parts.iter().filter(|p| p.allow != allow).collect();
        let first = others.first().map_or(&[][..], |p| &p.tests);
        for test in first {
            if others.iter().all(|p| p.tests.contains(test)) {
                let test = match test.strip_prefix('!') {
                    Some(test) => test.into(),
                    None => format!("!{test}"),
                };
                lacks.push(Lack { allow, test });
            }
        }
    }
    lacks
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
    parts: Vec<Part>,
    lacks: Vec<Lack>,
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
        let mut parts = Vec::new();
        for line in tokens
            .split(|t| t.1 == Token::NewLine)
            .filter(|line| !line.is_empty())
            .skip(1)
        {
            rows.push(row(code, line, rows.len(), &mut parts)?);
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
            .map(|((text, literals), (_, sentence))| {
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
            lacks: lacks(&parts),
            parts,
            read: links.read,
            pairs: links.pairs,
        })
    }

    /// The condition behind one numbered reason.
    fn reason(&self, n: usize) -> String {
        match self.parts.get(n) {
            Some(part) => part.tests.join(" && "),
            None => self.lacks[n - self.parts.len()].test.clone(),
        }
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
            decides[self.parts[verdict.part].row] += 1;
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

/// Split one row into its reasons. Return its text and its literals with their
/// positions. The derived situations are complete only when inputs meet other
/// inputs or literals directly, so refuse the rest.
fn row(
    code: &str,
    line: &[Spanned],
    index: usize,
    parts: &mut Vec<Part>,
) -> Result<(String, Vec<(Literal, u32)>), Diagnostic> {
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
            | Bang => continue,
            token if compares(token) => continue,
            Int { int_value, .. } => {
                // JSON readers keep integers exact below 2^53.
                let value = int_value.to_string().parse::<i64>().ok();
                let value = value.filter(|n| n.unsigned_abs() < 1 << 52);
                Literal::Int(value.ok_or_else(|| refuse(*start))?)
            }
            String { value } => Literal::Text(convert_string_escape_chars(value).into()),
            _ => return Err(refuse(*start)),
        };
        literals.push((literal, *start));
    }
    let start = line[0].0;
    let arrow = arrow.ok_or_else(|| refuse(start))?;
    let condition = match &line[..arrow] {
        [(_, DiscardName { .. }, _)] => Logic::Known(true),
        condition => logic(code, condition, true),
    };
    // A result made of alternatives allows for any of them. Any other result
    // refuses for each requirement that fails.
    let result = logic(code, &line[arrow + 1..], true);
    let (allow, exits) = match result {
        Logic::Any(_) => (true, result),
        _ => (false, logic(code, &line[arrow + 1..], false)),
    };
    let size = condition.size().saturating_mul(exits.size() + 1);
    if parts.len().saturating_add(size) > MAX_PARTS {
        return Err(Diagnostic::at(
            "RD05",
            "reply",
            start,
            "The rule combines too many alternatives. Write fewer && and || in each row.",
        ));
    }
    for condition in condition.alternatives() {
        let exits = exits.alternatives().into_iter().map(|exit| (exit, allow));
        for (exit, allow) in exits.chain([(vec![], !allow)]) {
            let settled = exit.is_empty();
            parts.push(Part {
                row: index,
                tests: [condition.clone(), exit].concat(),
                allow,
            });
            // `x -> False` has one reason. Nothing in this row follows it.
            if settled {
                break;
            }
        }
    }
    let end = line[line.len() - 1].2;
    Ok((code[start as usize..end as usize].into(), literals))
}

fn compares(token: &Token) -> bool {
    use Token::*;
    matches!(
        token,
        EqualEqual | NotEqual | Less | LessEqual | Greater | GreaterEqual
    )
}

/// How comparisons combine, with each negation moved onto its comparison.
/// The compiled program still answers every comparison.
enum Logic {
    All(Vec<Logic>),
    Any(Vec<Logic>),
    Test(String),
    Known(bool),
}

impl Logic {
    fn size(&self) -> usize {
        match self {
            Self::All(parts) => parts.iter().fold(1, |n, p| n.saturating_mul(p.size())),
            Self::Any(parts) => parts.iter().fold(0, |n, p| n.saturating_add(p.size())),
            Self::Test(_) => 1,
            Self::Known(holds) => usize::from(*holds),
        }
    }

    /// Every way to hold, as the tests that have to hold together.
    fn alternatives(&self) -> Vec<Vec<String>> {
        match self {
            Self::Any(parts) => parts.iter().flat_map(Self::alternatives).collect(),
            Self::All(parts) => parts.iter().fold(vec![vec![]], |all, part| {
                let next = part.alternatives();
                all.iter()
                    .flat_map(|a| next.iter().map(|b| [a.clone(), b.clone()].concat()))
                    .collect()
            }),
            Self::Test(test) => vec![vec![test.clone()]],
            Self::Known(holds) => vec![vec![]; usize::from(*holds)],
        }
    }
}

/// Read when `line` equals `wanted`.
fn logic(code: &str, line: &[Spanned], wanted: bool) -> Logic {
    use Token::*;
    // Positions outside every group, in order.
    let mut depth = 0;
    let mut top = Vec::new();
    for (i, (_, token, _)) in line.iter().enumerate() {
        depth -= usize::from(*token == RightParen);
        if depth == 0 {
            top.push(i);
        }
        depth += usize::from(*token == LeftParen);
    }
    // `||` binds less than `&&` and both bind less than a comparison.
    for (by, any) in [(VbarVbar, wanted), (AmperAmper, !wanted)] {
        let mut from = 0;
        let mut parts = Vec::new();
        for i in top.iter().copied().filter(|i| line[*i].1 == by) {
            parts.push(logic(code, &line[from..i], wanted));
            from = i + 1;
        }
        if from > 0 {
            parts.push(logic(code, &line[from..], wanted));
            return if any {
                Logic::Any(parts)
            } else {
                Logic::All(parts)
            };
        }
    }
    let compared = top.iter().any(|i| compares(&line[*i].1));
    match line {
        [(_, UpName { name }, _)] if name == "True" || name == "False" => {
            Logic::Known((name == "True") == wanted)
        }
        [(_, LeftParen, _), inner @ .., (_, RightParen, _)] if !compared => {
            logic(code, inner, wanted)
        }
        [(_, Bang, _), inner @ ..] if !compared => logic(code, inner, !wanted),
        _ => {
            let test = &code[line[0].0 as usize..line[line.len() - 1].2 as usize];
            Logic::Test(format!("{}({test})", if wanted { "" } else { "!" }))
        }
    }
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

struct Situations<'a> {
    inputs: &'a [Input],
    fields: Vec<Field<'a>>,
    rows: Vec<Vec<usize>>,
}

impl<'a> Situations<'a> {
    fn derive(inputs: &'a [Input], replies: &[Reply]) -> Result<Self, Diagnostic> {
        let mut fields: Vec<Field> = Vec::new();
        for input in inputs {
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
        for group in 0..fields.len() {
            let members: Vec<_> = (0..fields.len())
                .filter(|i| fields[*i].group == group)
                .collect();
            let Some(first) = members.first() else {
                continue;
            };
            let known = &literals[group];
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
                    .map(|n| (format!("domain.{n}"), json!(n)))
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
                    return Err(invalid(
                        "RD06",
                        format!(
                            "These rules need more than {MAX_SITUATIONS} situations. Split the request into smaller decisions."
                        ),
                    ));
                }
            }
            rows = next;
        }
        Ok(Self {
            inputs,
            fields,
            rows,
        })
    }

    /// The Aiv arguments of one situation.
    fn call(&self, row: &[usize]) -> String {
        let mut values = row.iter().zip(&self.fields).map(|(i, f)| &f.values[*i].0);
        let arguments: Vec<_> = self
            .inputs
            .iter()
            .map(|input| {
                let fields: Vec<_> = values
                    .by_ref()
                    .take(input.fields.len())
                    .map(String::as_str)
                    .collect();
                match &input.constructor {
                    Some(name) => format!("domain.{name}({})", fields.join(", ")),
                    None => fields.concat(),
                }
            })
            .collect();
        arguments.join(", ")
    }

    fn case(&self, row: &[usize]) -> Value {
        let mut values = row.iter().zip(&self.fields).map(|(i, f)| &f.values[*i].1);
        let mut case = Map::new();
        for input in self.inputs {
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

    /// The order of two fields that meet. Text has no order, only equality.
    fn relation(&self, group: &[usize], i: usize, j: usize) -> Option<&'static str> {
        use std::cmp::Ordering::*;
        let field = &self.fields[i];
        if field.group != self.fields[j].group || !matches!(field.kind, Kind::Int | Kind::Text) {
            return None;
        }
        let seen: BTreeSet<_> = group
            .iter()
            .map(|row| self.rows[*row][i].cmp(&self.rows[*row][j]))
            .collect();
        let has = |order| seen.contains(&order);
        match (has(Less), has(Equal), has(Greater)) {
            (false, true, false) => Some("=="),
            (_, false, _) if *field.kind == Kind::Text => Some("!="),
            _ if *field.kind == Kind::Text => None,
            (true, false, false) => Some("<"),
            (true, true, false) => Some("<="),
            (false, false, true) => Some(">"),
            (false, true, true) => Some(">="),
            (true, false, true) => Some("!="),
            _ => None,
        }
    }

    /// Fields that hold less than their full range across a group. Also count
    /// the other situations that this description covers.
    fn range(&self, group: &[usize]) -> (Value, usize) {
        let mut range = Map::new();
        let mut covered: Vec<_> = self.rows.iter().collect();
        for (i, field) in self.fields.iter().enumerate() {
            let mut parts = Vec::new();
            for j in 0..i {
                let Some(sign) = self.relation(group, i, j) else {
                    continue;
                };
                parts.push(format!("{sign} {}", self.fields[j].path));
                covered.retain(|row| match sign {
                    "==" => row[i] == row[j],
                    "!=" => row[i] != row[j],
                    "<" => row[i] < row[j],
                    "<=" => row[i] <= row[j],
                    ">" => row[i] > row[j],
                    _ => row[i] >= row[j],
                });
            }
            let mut used: BTreeSet<usize> = group.iter().map(|row| self.rows[*row][i]).collect();
            // Values between the same two literals differ only in their relation
            // to other fields, which is already shown. Fresh names do too.
            let place = |v: usize| {
                (
                    field.literals.range(..v).count(),
                    field.literals.contains(&v),
                )
            };
            let places: BTreeSet<_> = used.iter().map(|v| place(*v)).collect();
            if matches!(field.kind, Kind::Int | Kind::Text) {
                used.extend((0..field.values.len()).filter(|v| places.contains(&place(*v))));
            }
            let end = field.values.len() - 1;
            let shown = |i: usize| field.values[i].1.to_string();
            if *field.kind == Kind::Text && !field.literals.contains(used.last().unwrap()) {
                let missing = field.literals.iter().filter(|v| !used.contains(v));
                parts.extend(missing.map(|v| format!("!= {}", shown(*v))));
            } else if used.len() <= end {
                // Consecutive integers form one range. The outermost values
                // stand for everything beyond them.
                let mut runs: Vec<(usize, usize)> = Vec::new();
                for i in &used {
                    match runs.last_mut() {
                        Some(run) if *field.kind == Kind::Int && run.1 + 1 == *i => run.1 = *i,
                        _ => runs.push((*i, *i)),
                    }
                }
                let int = *field.kind == Kind::Int;
                let runs = runs.into_iter().map(|(first, last)| match (first, last) {
                    (0, last) if int => format!("..{}", shown(last)),
                    (first, last) if int && last == end => format!("{}..", shown(first)),
                    (first, last) if first < last => format!("{}..{}", shown(first), shown(last)),
                    _ => shown(first),
                });
                parts.push(runs.collect::<Vec<_>>().join(" or "));
            }
            covered.retain(|row| used.contains(&row[i]));
            if !parts.is_empty() {
                range.insert(field.path.clone(), json!(parts.join(" ")));
            }
        }
        (Value::Object(range), covered.len() - group.len())
    }
}

/// How one reply answers one situation.
struct Verdict {
    part: usize,
    allow: bool,
    // Without the deciding part, the next part that holds answers otherwise.
    alone: bool,
    // The same after removing every part that agrees with it.
    matters: bool,
    // The shared requirements that fail here.
    lacks: Vec<usize>,
}

/// One verdict for each reply.
type Outcome = Vec<Verdict>;

/// Compile one Aiv program that asks every rule about every situation. It also
/// asks which parts of the rule hold, so that nothing here evaluates a condition.
fn observe<'a>(
    request: &'a Request,
    replies: &[Reply],
) -> Result<(Situations<'a>, Vec<Outcome>), Diagnostic> {
    let situations = Situations::derive(&request.shape, replies)?;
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
        let mut conditions: Vec<_> = reply.parts.iter().map(|p| p.tests.join(" && ")).collect();
        conditions.extend(reply.lacks.iter().map(|lack| lack.test.clone()));
        let mut tests = String::new();
        let mut holds = Vec::new();
        for (n, condition) in conditions.iter().enumerate() {
            let condition = if condition.is_empty() {
                "True"
            } else {
                condition
            };
            holds.push(format!("holds_{n}"));
            tests += &format!("holds_{n}{inputs} {condition}\n\n");
        }
        for (module, code, exports) in [
            (format!("rule_{i}"), reply.code.clone(), vec!["main".into()]),
            (format!("part_{i}"), tests, holds),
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
        "edition = 4\nentry = \"probe\"\n\n[modules.probe]\nexports = [\"main\"]\nimports = [{imports}]\ngrants = [\"Print\"]\n\n{rules}"
    );
    request.domain(&mut manifest, &mut sources);
    let mut header = String::from("ask");
    for (name, input) in names.iter().zip(&request.inputs) {
        let ty = input.split_once(':').expect("validated input").1;
        header += &format!(" {name}:{}", qualified(ty));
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
        calls.push(format!("some_{i}()"));
    }
    probe += &format!("\nmain!Print = ~p({})\n", calls.join(" <> "));
    sources.insert("probe".into(), probe);

    let app = project::check_config(&manifest, &mut sources)?;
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
                let (own, rest) = answers.split_at(1 + reply.parts.len() + reply.lacks.len());
                answers = rest;
                let mut holding = (0..reply.parts.len()).filter(|i| own[i + 1] == b'1');
                let part = holding.next().expect("the last part always holds");
                let allow = reply.parts[part].allow;
                assert_eq!(own[0] == b'1', allow, "the parts restate the rule");
                let mut others = holding.map(|i| reply.parts[i].allow != allow).peekable();
                Verdict {
                    part,
                    allow,
                    alone: others.peek() == Some(&true),
                    matters: others.any(|other| other),
                    lacks: (0..reply.lacks.len())
                        .filter(|i| own[1 + reply.parts.len() + i] == b'1')
                        .filter(|i| reply.lacks[*i].allow == allow)
                        .collect(),
                }
            };
            replies.iter().map(verdict).collect()
        })
        .collect();
    Ok((situations, outcomes))
}

fn compare(replies: &[Reply], situations: &Situations<'_>, outcomes: &[Outcome]) -> Value {
    let differs = |i: usize| outcomes[i].iter().any(|v| v.allow != outcomes[i][0].allow);
    let row = |i: usize, r: usize| replies[r].parts[outcomes[i][r].part].row;
    let rows = |group: &[usize], side: &[usize]| -> BTreeSet<&str> {
        let pairs = group
            .iter()
            .flat_map(|i| side.iter().map(move |r| (*i, *r)));
        pairs
            .map(|(i, r)| replies[r].rows[row(i, r)].text.as_str())
            .collect()
    };

    // Situations decided by the same parts belong together.
    let mut clashes: BTreeMap<Vec<usize>, Vec<usize>> = BTreeMap::new();
    for i in (0..outcomes.len()).filter(|i| differs(*i)) {
        let deciding = outcomes[i].iter().map(|v| v.part).collect();
        clashes.entry(deciding).or_default().push(i);
    }
    // A part explains its reply only if the reply would ever answer otherwise
    // without it. Parts that matter never share a decision with other parts.
    let mut decisions: BTreeMap<Vec<(bool, Option<usize>)>, Vec<usize>> = BTreeMap::new();
    for group in clashes.into_values() {
        let explains = |r: usize| group.iter().any(|i| outcomes[*i][r].matters);
        let explained: Vec<_> = (0..replies.len()).map(explains).collect();
        for i in group {
            let sides = outcomes[i].iter().enumerate().map(|(r, verdict)| {
                let reason = if explained.contains(&true) {
                    explained[r].then_some(verdict.part)
                } else {
                    // Every rule fell through. Look for the requirement that failed.
                    let lack = verdict.lacks.first();
                    lack.map(|n| replies[r].parts.len() + n)
                };
                (verdict.allow, reason)
            });
            decisions.entry(sides.collect()).or_default().push(i);
        }
    }
    let mut decisions: Vec<_> = decisions.into_iter().collect();
    for (_, group) in &mut decisions {
        group.sort_unstable();
    }
    decisions.sort_by_key(|(_, group)| group[0]);
    let open: Vec<_> = decisions
        .iter()
        .map(|(sides, group)| {
            // Show a case that no other part of the same reply also explains.
            let clear: Vec<_> = group
                .iter()
                .filter(|i| {
                    let mut each = sides.iter().zip(&outcomes[**i]).zip(replies);
                    each.all(|(((_, reason), verdict), reply)| match reason {
                        Some(n) if *n < reply.parts.len() => verdict.alone,
                        _ => reason.is_none() || verdict.lacks.len() == 1,
                    })
                })
                .collect();
            let example = clear
                .get(clear.len() / 2)
                .map_or(group[group.len() / 2], |i| **i);
            let side = |allowed: bool| {
                let side: Vec<usize> = (0..replies.len())
                    .filter(|r| sides[*r].0 == allowed)
                    .collect();
                let names: Vec<_> = side.iter().map(|r| &replies[*r].name).collect();
                let because: BTreeSet<_> = side
                    .iter()
                    .filter_map(|r| Some(replies[*r].reason(sides[*r].1?)))
                    .collect();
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
        let guess = |r: &usize| replies[*r].rows[row(i, *r)].sentence.is_none();
        if !differs(i) && all.iter().all(guess) {
            let deciding = all.iter().map(|r| row(i, *r)).collect();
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
            print!("{}", Request::load(request, sources)?.ticket(*contrast));
        }
        Step::Check { request, reply } => {
            let request = Request::load(request, sources)?;
            let reply = Reply::check(&request, reply, sources)?;
            let (_, outcomes) = observe(&request, std::slice::from_ref(&reply))?;
            let decides = reply.reach(&request, outcomes.iter().map(|o| &o[0]))?;
            println!("{}", reply.report(&decides));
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
            println!("{}", compare(&checked, &situations, &outcomes));
        }
    }
    Ok(())
}
