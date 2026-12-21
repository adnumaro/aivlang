//! Read a request before implementing it. Issue the author's task, check each
//! reply and compare the checked rules. No step calls a model.
//! Open choices live in these reports. They are never Edition 4 syntax.
use crate::{Diagnostic, decision, infra, operation::Sources, project, runtime};
use aiv_core::{
    parse::{
        Token,
        lexer::{Spanned, make_equation_tokenizer},
    },
    type_::{Type, collapse_links},
};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

const MAX_SITUATIONS: usize = 2048;
const ASSUMED: &str = "assumed";
const REASONS: &str = "The Kit cannot tell whether an assumed row contradicts a sentence or whether a cited sentence supports its row.";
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
            let module = if matches!(ty, "Bool" | "Int" | "String") {
                ""
            } else {
                "domain."
            };
            request.header += &format!(" {name}:{module}{ty}");
        }
        request.header += " =";
        let app = request.compile(&format!("{} False\n", request.header), sources)?;
        request.shape = shape(&app)?;
        Ok(request)
    }

    // The imports and exports of a module that holds one candidate rule.
    fn policy(&self, module: &str) -> String {
        let imports = if self.types.is_empty() {
            ""
        } else {
            "imports = [\"domain\"]\n"
        };
        format!("[modules.{module}]\nexports = [\"main\"]\n{imports}\n")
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
            self.policy("reply")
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
Give every row one reason, counting from 1 and including the last row. The reason is the number of the sentence that asks for the row, or \"{ASSUMED}\" for anything the stakeholder did not say. Every sentence needs at least one row.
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

/// A literal that its cited sentence never gives, with the comparison beside it.
struct Open {
    literal: String,
    operator: Option<String>,
}

struct Row {
    text: String,
    condition: String,
    // None is an assumption.
    sentence: Option<usize>,
    open: Vec<Open>,
}

struct Reply {
    name: String,
    code: String,
    rows: Vec<Row>,
    literals: BTreeSet<Literal>,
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
        let mut literals = BTreeSet::new();
        let mut rows = Vec::new();
        for line in tokens
            .split(|t| t.1 == Token::NewLine)
            .filter(|line| !line.is_empty())
            .skip(1)
        {
            rows.push(row(code, line, &mut literals)?);
        }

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
                format!("Row {} has no reason · {}", i + 1, rows[i].text),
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
        for (row, (_, sentence)) in rows.iter_mut().zip(reasons) {
            row.sentence = sentence;
            if let Some(n) = sentence {
                let text = &request.sentences[n - 1];
                row.open.retain(|open| !occurs(&open.literal, text));
            }
        }
        Ok(Self {
            name: path
                .file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("reply")
                .into(),
            code: format!("{code}\n"),
            rows,
            literals,
        })
    }

    fn report(&self) -> Value {
        let rows: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let from = row.sentence.map_or(ASSUMED.into(), |n| n.to_string());
                json!({"row":i + 1,"rule":row.text,"from":from})
            })
            .collect();
        let open: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .flat_map(|(i, row)| {
                row.open
                    .iter()
                    .map(move |o| json!({"row":i + 1,"literal":o.literal,"operator":o.operator}))
            })
            .collect();
        json!({"ok":true,"rows":rows,"open":open,"limits":[REASONS]})
    }
}

/// Split one row and collect its literals. The derived situations are complete
/// only when inputs meet other inputs or literals directly, so refuse the rest.
fn row(code: &str, line: &[Spanned], literals: &mut BTreeSet<Literal>) -> Result<Row, Diagnostic> {
    use Token::*;
    let slice = |a: u32, b: u32| code[a as usize..b as usize].to_string();
    let refuse = |at: u32| {
        Diagnostic::at(
            "RD05",
            "reply",
            at,
            "Write each row on one line as condition -> result. Compare inputs with each other or with a literal. Do not calculate or call a function.",
        )
    };
    let compares = |token: &Token| {
        matches!(
            token,
            EqualEqual | NotEqual | Less | LessEqual | Greater | GreaterEqual
        )
    };
    let mut arrow = None;
    let mut open = Vec::new();
    for (i, (start, token, end)) in line.iter().enumerate() {
        let literal = match token {
            RArrow if arrow.replace((*start, *end)).is_none() => continue,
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
            String { value } => Literal::Text(value.to_string()),
            _ => return Err(refuse(*start)),
        };
        let operator = [i.checked_sub(1), Some(i + 1)]
            .into_iter()
            .flatten()
            .filter_map(|i| line.get(i))
            .find(|t| compares(&t.1))
            .map(|(a, _, b)| slice(*a, *b));
        open.push(Open {
            // One value has one spelling here, so 1_000 and 1000 are the same choice.
            literal: match &literal {
                Literal::Int(n) => n.to_string(),
                Literal::Text(_) => slice(*start, *end),
            },
            operator,
        });
        literals.insert(literal);
    }
    let (start, end) = (line[0].0, line[line.len() - 1].2);
    let (arrow, _) = arrow.ok_or_else(|| refuse(start))?;
    Ok(Row {
        text: slice(start, end),
        condition: slice(start, arrow).trim_end().into(),
        sentence: None,
        open,
    })
}

/// Whole numbers match by value, with or without thousands separators. Text
/// matches whole words. A number written in words counts as absent.
fn occurs(literal: &str, sentence: &str) -> bool {
    if let Some(text) = literal.strip_prefix('"') {
        let text = &text[..text.len() - 1];
        return !text.is_empty()
            && sentence.match_indices(text).any(|(at, _)| {
                !sentence[..at].ends_with(char::is_alphanumeric)
                    && !sentence[at + text.len()..].starts_with(char::is_alphanumeric)
            });
    }
    let Ok(wanted) = literal.parse::<i64>() else {
        return false;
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
/// integer input needs one. Several need one each to appear in every order.
fn integers(literals: &BTreeSet<Literal>, inside: usize) -> Vec<i128> {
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
    // Aiv source beside the value shown in the report.
    values: Vec<(String, Value)>,
}

struct Situations<'a> {
    inputs: &'a [Input],
    fields: Vec<Field<'a>>,
    // Text values before this index are literals. The rest are fresh names.
    names: usize,
    rows: Vec<Vec<usize>>,
}

impl<'a> Situations<'a> {
    fn derive(inputs: &'a [Input], literals: &BTreeSet<Literal>) -> Result<Self, Diagnostic> {
        let count = |kind: &Kind| {
            let all = inputs.iter().flat_map(|i| &i.fields);
            all.filter(|(_, k)| k == kind).count()
        };
        let whole = integers(literals, count(&Kind::Int));
        let known: Vec<&str> = literals
            .iter()
            .filter_map(|l| match l {
                Literal::Text(text) => Some(text.as_str()),
                Literal::Int(_) => None,
            })
            .collect();
        let fresh = ('a'..='z')
            .map(String::from)
            .filter(|name| !known.contains(&name.as_str()))
            .take(count(&Kind::Text));
        let text: Vec<_> = known.iter().map(|t| t.to_string()).chain(fresh).collect();
        let mut fields = Vec::new();
        for input in inputs {
            for (name, kind) in &input.fields {
                let values = match kind {
                    Kind::Bool => {
                        vec![("False".into(), json!(false)), ("True".into(), json!(true))]
                    }
                    Kind::Int => whole
                        .iter()
                        .map(|n| (n.to_string(), json!(*n as i64)))
                        .collect(),
                    Kind::Text => text
                        .iter()
                        .map(|t| (format!("\"{t}\""), json!(t)))
                        .collect(),
                    Kind::Enum(names) => names
                        .iter()
                        .map(|n| (format!("domain.{n}"), json!(n)))
                        .collect(),
                };
                fields.push(Field {
                    path: if input.constructor.is_some() {
                        format!("{}.{name}", input.name)
                    } else {
                        name.clone()
                    },
                    kind,
                    values,
                });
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
                        .filter(|j| *fields[*j].kind == Kind::Text)
                        .map(|j| prefix[j] + 1)
                        .fold(known.len(), usize::max);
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
            names: known.len(),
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

    /// The order of two fields of the same kind. Text has no order, only equality.
    fn relation(&self, group: &[usize], i: usize, j: usize) -> Option<&'static str> {
        use std::cmp::Ordering::*;
        let kind = self.fields[i].kind;
        if kind != self.fields[j].kind || !matches!(kind, Kind::Int | Kind::Text) {
            return None;
        }
        let seen: BTreeSet<_> = group
            .iter()
            .map(|row| self.rows[*row][i].cmp(&self.rows[*row][j]))
            .collect();
        let has = |order| seen.contains(&order);
        match (has(Less), has(Equal), has(Greater)) {
            (false, true, false) => Some("=="),
            (_, false, _) if *kind == Kind::Text => Some("!="),
            _ if *kind == Kind::Text => None,
            (true, false, false) => Some("<"),
            (true, true, false) => Some("<="),
            (false, false, true) => Some(">"),
            (false, true, true) => Some(">="),
            (true, false, true) => Some("!="),
            _ => None,
        }
    }

    /// Neighbors differ in one field. Integers have to be consecutive. Several
    /// integers can move one step together and several texts can change while
    /// their equalities hold. Otherwise `a == b` would split at every value.
    fn adjacent(&self, a: &[usize], b: &[usize]) -> bool {
        let changed: Vec<usize> = (0..a.len()).filter(|i| a[*i] != b[*i]).collect();
        let all = |kind| changed.iter().all(|i| *self.fields[*i].kind == kind);
        if all(Kind::Int) {
            changed.iter().all(|i| a[*i] + 1 == b[*i]) || changed.iter().all(|i| b[*i] + 1 == a[*i])
        } else if changed.len() > 1 && all(Kind::Text) {
            let texts = (0..a.len()).filter(|i| *self.fields[*i].kind == Kind::Text);
            texts
                .clone()
                .all(|i| texts.clone().all(|j| (a[i] == a[j]) == (b[i] == b[j])))
        } else {
            changed.len() == 1
        }
    }

    /// Fields that hold less than their full range across a group.
    fn range(&self, group: &[usize]) -> Value {
        let mut range = Map::new();
        for (i, field) in self.fields.iter().enumerate() {
            let mut parts: Vec<String> = (0..i)
                .filter_map(|j| {
                    let sign = self.relation(group, i, j)?;
                    Some(format!("{sign} {}", self.fields[j].path))
                })
                .collect();
            let used: BTreeSet<usize> = group.iter().map(|row| self.rows[*row][i]).collect();
            let (first, last) = (*used.first().unwrap(), *used.last().unwrap());
            let shown = |i: usize| field.values[i].1.to_string();
            let end = field.values.len() - 1;
            match field.kind {
                Kind::Text if last >= self.names => {
                    let missing = (0..self.names).filter(|i| !used.contains(i));
                    parts.extend(missing.map(|i| format!("!= {}", shown(i))));
                }
                _ if used.len() == field.values.len() => {}
                // The outermost values stand for everything beyond them.
                Kind::Int if first == 0 => parts.push(format!("..{}", shown(last))),
                Kind::Int if last == end => parts.push(format!("{}..", shown(first))),
                Kind::Int if first < last => {
                    parts.push(format!("{}..{}", shown(first), shown(last)));
                }
                _ => parts.extend(used.iter().map(|i| shown(*i))),
            }
            if !parts.is_empty() {
                range.insert(field.path.clone(), json!(parts.join(" ")));
            }
        }
        Value::Object(range)
    }
}

/// The row that decides and its result, for each reply in one situation.
type Outcome = Vec<(usize, bool)>;

/// Compile one Aiv program that asks every rule about every situation. A copy
/// of each rule returns the letter of its deciding row in place of the result.
fn observe(
    request: &Request,
    replies: &[Reply],
    situations: &Situations<'_>,
) -> Result<Vec<Outcome>, Diagnostic> {
    let mut sources = Sources::new();
    let mut rules = String::new();
    let mut imports = String::from("\"aiv/console\"");
    let mut parts = Vec::new();
    let names: Vec<_> = (0..request.inputs.len()).map(|i| format!("x{i}")).collect();
    let values = names.join(", ");
    for (i, reply) in replies.iter().enumerate() {
        let mut letters = format!("{}\n", request.header);
        for (row, letter) in reply.rows.iter().zip('a'..) {
            letters += &format!("  {} -> \"{letter}\"\n", row.condition);
        }
        for (module, code) in [
            (format!("rule_{i}"), reply.code.clone()),
            (format!("row_{i}"), letters),
        ] {
            rules += &request.policy(&module);
            imports += &format!(", \"{module}\"");
            sources.insert(module, code);
        }
        parts.push(format!(
            "row_{i}.main({values}) <> bit(rule_{i}.main({values}))"
        ));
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
        let module = if matches!(ty, "Bool" | "Int" | "String") {
            ""
        } else {
            "domain."
        };
        header += &format!(" {name}:{module}{ty}");
    }
    let mut probe = format!(
        "bit ok = case ok\n  True -> \"1\"\n  False -> \"0\"\n\n{header} = {}\n",
        parts.join(" <> ")
    );
    let mut calls = Vec::new();
    for (i, chunk) in situations.rows.chunks(64).enumerate() {
        let asks: Vec<_> = chunk
            .iter()
            .map(|row| format!("ask({})", situations.call(row)))
            .collect();
        probe += &format!("\npart_{i} = {}\n", asks.join(" <> "));
        calls.push(format!("part_{i}()"));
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
    if !output.status.success() || answers.len() != situations.rows.len() * replies.len() * 2 {
        return Err(invalid(
            "RD06",
            "The compiled rules did not answer every situation. Check Erlang/OTP.",
        ));
    }
    Ok(answers
        .chunks(replies.len() * 2)
        .map(|situation| {
            situation
                .chunks(2)
                .map(|pair| ((pair[0] - b'a') as usize, pair[1] == b'1'))
                .collect()
        })
        .collect())
}

fn compare(request: &Request, replies: &[Reply]) -> Result<Value, Diagnostic> {
    let literals = replies.iter().flat_map(|r| r.literals.clone()).collect();
    let situations = Situations::derive(&request.shape, &literals)?;
    let outcomes = observe(request, replies, &situations)?;
    let split = |i: usize| outcomes[i].iter().map(|(_, allow)| *allow);
    let differs = |i: usize| split(i).any(|allow| allow != outcomes[i][0].1);
    let rows = |i: usize, side: &[usize]| -> BTreeSet<&str> {
        side.iter()
            .map(|r| replies[*r].rows[outcomes[i][*r].0].text.as_str())
            .collect()
    };

    // One open decision is a connected region where the replies split alike.
    let mut open = Vec::new();
    let mut seen = vec![false; outcomes.len()];
    for start in 0..outcomes.len() {
        if seen[start] || !differs(start) {
            continue;
        }
        seen[start] = true;
        let mut group = vec![start];
        let mut next = 0;
        while let Some(&at) = group.get(next) {
            next += 1;
            for other in 0..outcomes.len() {
                if !seen[other]
                    && situations.adjacent(&situations.rows[at], &situations.rows[other])
                    && split(at).eq(split(other))
                {
                    seen[other] = true;
                    group.push(other);
                }
            }
        }
        group.sort_unstable();
        let example = group[group.len() / 2];
        let side = |allowed: bool| {
            let side: Vec<usize> = (0..replies.len())
                .filter(|r| outcomes[example][*r].1 == allowed)
                .collect();
            let names: Vec<_> = side.iter().map(|r| &replies[*r].name).collect();
            json!({"replies":names,"rows":rows(example, &side)})
        };
        open.push(json!({
            "case":situations.case(&situations.rows[example]),
            "where":situations.range(&group), "situations":group.len(),
            "allow":side(true), "refuse":side(false), "allows_less":"refuse"
        }));
    }

    // Every author decided these situations with a row that no sentence asks for.
    let all: Vec<usize> = (0..replies.len()).collect();
    let mut assumed: BTreeMap<Vec<usize>, Vec<usize>> = BTreeMap::new();
    for (i, outcome) in outcomes.iter().enumerate() {
        let guess = |r: &usize| replies[*r].rows[outcome[*r].0].sentence.is_none();
        if !differs(i) && all.iter().all(guess) {
            let deciding = outcome.iter().map(|(row, _)| *row).collect();
            assumed.entry(deciding).or_default().push(i);
        }
    }
    let assumptions: Vec<_> = assumed
        .values()
        .map(|group| {
            // Fresh names come last, where fewer inputs coincide.
            let example = group[group.len() - 1];
            json!({
                "case":situations.case(&situations.rows[example]),
                "where":situations.range(group),
                "allowed":outcomes[example][0].1, "rows":rows(example, &all)
            })
        })
        .collect();

    let mut choices: BTreeMap<&str, (BTreeSet<&str>, BTreeSet<&str>)> = BTreeMap::new();
    for reply in replies {
        for choice in reply.rows.iter().flat_map(|row| &row.open) {
            let (operators, names) = choices.entry(&choice.literal).or_default();
            operators.extend(choice.operator.as_deref());
            names.insert(&reply.name);
        }
    }
    let shared: Vec<_> = choices
        .iter()
        .filter(|(_, (_, names))| names.len() == replies.len())
        .map(|(literal, _)| literal)
        .collect();
    let literals: Vec<_> = choices
        .iter()
        .map(|(literal, (operators, names))| {
            json!({"literal":literal,"operators":operators,"replies":names})
        })
        .collect();
    let names: Vec<_> = replies.iter().map(|r| &r.name).collect();
    Ok(json!({
        "ok":true, "replies":names, "situations":outcomes.len(),
        "agree":(0..outcomes.len()).filter(|i| !differs(*i)).count(),
        "open_decisions":open, "open_literals":literals,
        "shared_by_all":{"assumptions":assumptions,"literals":shared},
        "limits":[AGREEMENT, REASONS, SHARED]
    }))
}

pub fn run(args: &Args, sources: &mut Sources) -> Result<(), Diagnostic> {
    match &args.step {
        Step::Ticket { request, contrast } => {
            print!("{}", Request::load(request, sources)?.ticket(*contrast));
        }
        Step::Check { request, reply } => {
            let request = Request::load(request, sources)?;
            println!("{}", Reply::check(&request, reply, sources)?.report());
        }
        Step::Compare { request, replies } => {
            let request = Request::load(request, sources)?;
            let mut checked: Vec<Reply> = Vec::new();
            for path in replies {
                let reply = Reply::check(&request, path, sources).map_err(|mut error| {
                    error.details = Some(Box::new(json!({"reply":path})));
                    error
                })?;
                if checked.iter().any(|other| other.name == reply.name) {
                    return Err(invalid(
                        "RD06",
                        format!("Give each reply its own file name · {}", reply.name),
                    ));
                }
                checked.push(reply);
            }
            println!("{}", compare(&request, &checked)?);
        }
    }
    Ok(())
}
