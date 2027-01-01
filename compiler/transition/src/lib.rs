// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! One closed, pure stock transition per module. The manifest fixes the ABI.
//! User text never enters the generated module without parsing and type checks.
mod delivery;
mod expression;
pub mod form;
pub mod show;

mod lexer;
mod manifest;
mod native;
mod outbound;
mod witness;
pub use delivery::{Delivery, Exchange};
use expression::{Boolean, Integer};
use lexer::{Spanned, Token};
pub use manifest::{
    Access, Acts, Address, CONTRAST, DesignLimits, Encryption, Intent, KindForms, Looks, Manifest, Pages, Policy, Postgres,
    Records, Seal, Served, Web, configuration, manifest, reserved_module, service_name, valid_name,
};
pub use outbound::{
    At, Call, Case, Choice, Destination, Fault, Field, Kind, Piece, Shape,
    Template, Text, body_place, dns_name, fixed_headers, header_name, header_text, input_type, kept_headers,
    limit, pascal, path_fault, request_header, rule, secret_name, text_name, type_name,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[derive(Debug)]
pub struct Diagnostic {
    pub code: String,
    pub module: String,
    pub offset: u32,
    pub message: show::Message,
}

impl Diagnostic {
    fn at(code: &str, module: &str, offset: u32, message: impl Into<show::Message>) -> Self {
        Self {
            code: code.into(),
            module: module.into(),
            offset,
            message: message.into(),
        }
    }
    pub fn project(code: &str, message: impl Into<show::Message>) -> Self {
        Self::at(code, "", 0, message)
    }
}

enum Expr {
    Field(String),
    Literal(String),
    Binary(&'static str, Box<Expr>, Box<Expr>),
}

impl std::fmt::Display for Expr {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Field(s) | Self::Literal(s) => out.write_str(s),
            Self::Binary(op, l, r) => write!(out, "({l} {op} {r})"),
        }
    }
}

struct Plan {
    stops: Vec<(Expr, String)>,
    movement: Movement,
    routes: BTreeMap<String, (String, String)>,
    updates: BTreeMap<String, Expr>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Schema {
    pub balances: Vec<String>,
    #[serde(default)]
    pub metadata: Vec<String>,
    pub inputs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer: Option<Transfer>,
}

/// Policy can specify the exact routing of an already authorized quantity.
/// Bodies then decide rejections and metadata only.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Transfer {
    amount: String,
    by: String,
    routes: BTreeMap<String, (String, String)>,
}

fn identifier(s: &str) -> bool {
    s.len() <= 255
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        && !lexer::reserved(s)
        && !matches!(
            s,
            "pure"
                | "query"
                | "command"
                | "move"
                | "by"
                | "short"
                | "invalid"
                | "stop"
                | "set"
                | "state"
        )
}

const VERSION: &str = env!("CARGO_PKG_VERSION");

impl Schema {
    pub fn lesson(&self, op: &str) -> String {
        let balances = self.balances.join(", ");
        let inputs = self.inputs.join(", ");
        let meta = if self.metadata.is_empty() {
            "(none)".to_owned()
        } else {
            self.metadata.join(", ")
        };
        let (movement, routing) = if let Some(t) = &self.transfer {
            (
                "move invalid CODE short CODE",
                format!(
                    "One move. Policy fixes {} by {} and all routes. Omit route lines.",
                    t.amount, t.by
                ),
            )
        } else {
            ("move AMOUNT by SELECTOR invalid CODE short CODE\nVALUE: SOURCE -> DESTINATION","One move, one or more distinct unsigned decimal routes between different balances.".to_owned())
        };
        format!(
            r#"# Aiv {VERSION} · {op} · transition
Return only clauses, one per line. All fields are Int.
Balances: {balances}
Metadata: {meta}
Inputs: {inputs}
In order, replace uppercase placeholders:
stop CODE if CONDITION
{movement}
set FIELD = EXPRESSION
Repeat stop and set as needed. {routing} First matching stop, unknown route or shortage preserves state with its positive status code. Success moves the amount, applies simultaneous metadata assignments and returns 0. Negative amount counts as shortage. Use fields, integers, parentheses, + - * % (positive literal divisor), comparisons, == != && ||. No function wrapper.
"#
        )
    }

    fn fields(&self) -> impl Iterator<Item = &String> {
        self.balances.iter().chain(&self.metadata)
    }

    pub fn validate(&self, module: &str, name: &str) -> Result<(), Diagnostic> {
        let invalid = |reason: &str| {
            Diagnostic::project("R010", format!("Transition {module}.{name} · {reason}"))
        };
        if !identifier(name) {
            return Err(invalid(
                "Choose an unreserved lowercase function name up to 255 bytes.",
            ));
        }
        if name == "record_info" && self.inputs.len() == 1 {
            return Err(invalid(
                "The BEAM compiler reserves record_info/2. Choose a different name.",
            ));
        }
        // The extra state argument counts toward the BEAM function arity limit.
        if self.balances.len() < 2 || !(1..=254).contains(&self.inputs.len()) {
            return Err(invalid(
                "Declare at least two balances and 1 to 254 inputs.",
            ));
        }
        let mut names = BTreeSet::new();
        for field in self.fields().chain(&self.inputs) {
            if !identifier(field) || !names.insert(field) {
                return Err(invalid(&format!(
                    "Invalid, reserved or repeated field {field:?}. Use distinct lowercase names up to 255 bytes."
                )));
            }
        }
        if let Some(t) = &self.transfer {
            if !self.inputs.contains(&t.amount)
                || !self.inputs.contains(&t.by)
                || t.amount == t.by
                || t.routes.is_empty()
            {
                return Err(invalid(
                    "A fixed transfer needs two distinct input fields and at least one route.",
                ));
            }
            for (key, (from, to)) in &t.routes {
                if key.is_empty()
                    || (key.len() > 1 && key.starts_with('0'))
                    || !key.bytes().all(|b| b.is_ascii_digit())
                    || from == to
                    || !self.balances.contains(from)
                    || !self.balances.contains(to)
                {
                    return Err(invalid(
                        "Use canonical unsigned decimals and distinct declared balances in fixed routes.",
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn compile(&self, module: &str, name: &str, body: &str) -> Result<String, Diagnostic> {
        let plan = self.parse(module, name, body)?;
        Ok(self.emit(name, plan))
    }

    pub fn cpp(&self, module: &str, name: &str, body: &str) -> Result<String, Diagnostic> {
        native::emit(self, &self.parse(module, name, body)?)
    }

    pub fn cpp_compact(&self, module: &str, name: &str, body: &str) -> Result<String, Diagnostic> {
        native::emit_compact(self, &self.parse(module, name, body)?)
    }

    fn parse(&self, module: &str, name: &str, body: &str) -> Result<Plan, Diagnostic> {
        self.validate(module, name)?;
        if body.len() > u32::MAX as usize {
            return Err(Diagnostic::project(
                "R002",
                "Transition source exceeds the span limit.",
            ));
        }
        let mut draft = Draft::default();
        let mut offset = 0;
        for raw in body.split_inclusive('\n') {
            let text = raw
                .split_once("//")
                .map_or(raw, |(text, _)| text)
                .trim_end_matches(['\n', '\r']);
            let tokens = lexer::scan(module, text, offset)?;
            if !tokens.is_empty() {
                let mut line = Line {
                    schema: self,
                    module,
                    tokens: &tokens,
                    end: offset + text.len() as u32,
                };
                line.clause(&mut draft)?;
                if line.peek().is_some() {
                    return Err(line.error("R002", "Unexpected text. Write one clause per line."));
                }
            }
            offset += raw.len() as u32;
        }
        let Some(movement) = draft.movement.take() else {
            return Err(Diagnostic::at(
                "R009",
                module,
                offset,
                if self.transfer.is_some() {
                    "Add move invalid CODE short CODE. Policy supplies the routes."
                } else {
                    "Add move AMOUNT by SELECTOR invalid CODE short CODE."
                },
            ));
        };
        if draft.routes.is_empty() {
            return Err(Diagnostic::at(
                "R009",
                module,
                offset,
                "Add a route after move, e.g. 1: source -> destination.",
            ));
        }
        Ok(Plan {
            movement,
            stops: draft.stops,
            routes: draft.routes,
            updates: draft.updates,
        })
    }
}

struct Movement {
    amount: Expr,
    selector: Expr,
    invalid: String,
    short: String,
}

#[derive(Default)]
struct Draft {
    stops: Vec<(Expr, String)>,
    movement: Option<Movement>,
    routes: BTreeMap<String, (String, String)>,
    updates: BTreeMap<String, Expr>,
}

struct Line<'a> {
    schema: &'a Schema,
    module: &'a str,
    tokens: &'a [Spanned],
    end: u32,
}

impl Line<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.first().map(|(_, t, _)| t)
    }

    fn error(&self, code: &str, reason: impl Into<show::Message>) -> Diagnostic {
        Diagnostic::at(
            code,
            self.module,
            self.tokens.first().map_or(self.end, |t| t.0),
            reason,
        )
    }

    fn consume(&mut self, token: &Token) -> bool {
        if self.peek() != Some(token) {
            return false;
        }
        self.tokens = &self.tokens[1..];
        true
    }

    fn expect(&mut self, token: Token) -> Result<(), Diagnostic> {
        if !self.consume(&token) {
            return Err(self.error("R002", format!("Expected {token}.")));
        }
        Ok(())
    }

    fn number(&mut self, positive: bool) -> Result<String, Diagnostic> {
        if let Some(Token::Int { value }) = self.peek()
            && value.bytes().all(|b| b.is_ascii_digit())
        {
            let digits = value.trim_start_matches('0');
            let canonical = if digits.is_empty() { "0" } else { digits }.to_owned();
            if !positive || canonical != "0" {
                self.tokens = &self.tokens[1..];
                return Ok(canonical);
            }
        }
        Err(self.error(
            "R005",
            if positive {
                "Use a positive decimal status code. Zero is reserved for success."
            } else {
                "Use an unsigned decimal integer."
            },
        ))
    }

    fn balance(&mut self) -> Result<String, Diagnostic> {
        if let Some(Token::Name { name }) = self.peek()
            && self.schema.balances.iter().any(|b| b == name.as_str())
        {
            let result = name.to_string();
            self.tokens = &self.tokens[1..];
            return Ok(result);
        }
        Err(self.error(
            "R006",
            format!("Choose a balance from {}.", self.schema.balances.join(", ")),
        ))
    }

    fn clause(&mut self, draft: &mut Draft) -> Result<(), Diagnostic> {
        let word = |s: &str| Token::Name { name: s.to_owned() };
        if draft.movement.is_none() && self.consume(&word("stop")) {
            let status = self.number(true)?;
            self.expect(Token::If)?;
            draft.stops.push((self.expression(Boolean)?, status));
        } else if draft.movement.is_none() && self.consume(&word("move")) {
            let (amount, selector) = if let Some(transfer) = &self.schema.transfer {
                if self.peek() != Some(&word("invalid")) {
                    return Err(self.error("R011","Policy fixes the amount, selector and routes. Use move invalid CODE short CODE."));
                }
                draft.routes.clone_from(&transfer.routes);
                (
                    Expr::Field(transfer.amount.clone()),
                    Expr::Field(transfer.by.clone()),
                )
            } else {
                let amount = self.expression(Integer)?;
                self.expect(word("by"))?;
                (amount, self.expression(Integer)?)
            };
            self.expect(word("invalid"))?;
            let invalid = self.number(true)?;
            self.expect(word("short"))?;
            let short = self.number(true)?;
            draft.movement = Some(Movement {
                amount,
                selector,
                invalid,
                short,
            });
        } else if draft.movement.is_some()
            && draft.updates.is_empty()
            && matches!(self.peek(), Some(Token::Int { .. }))
        {
            let label_at = self.tokens[0].0;
            if self.schema.transfer.is_some() {
                return Err(self.error("R011", "Policy fixes every destination. Omit route lines."));
            }
            let label = self.number(false)?;
            if draft.routes.contains_key(&label) {
                return Err(Diagnostic::at(
                    "R007",
                    self.module,
                    label_at,
                    "Use a distinct selector value for each route.",
                ));
            }
            self.expect(Token::Colon)?;
            let from = self.balance()?;
            self.expect(Token::RArrow)?;
            let target_at = self.tokens.first().map_or(self.end, |t| t.0);
            let to = self.balance()?;
            if from == to {
                return Err(Diagnostic::at(
                    "R006",
                    self.module,
                    target_at,
                    "The destination must differ from the source.",
                ));
            }
            draft.routes.insert(label, (from, to));
        } else if !draft.routes.is_empty() && self.consume(&word("set")) {
            let Some(Token::Name { name }) = self.peek() else {
                return Err(self.error("R008", "Expected a metadata field after set."));
            };
            let field = name.to_string();
            if !self.schema.metadata.contains(&field) || draft.updates.contains_key(&field) {
                return Err(self.error(
                    "R008",
                    format!("Only set declared metadata once per field. Cannot set {field}."),
                ));
            }
            self.tokens = &self.tokens[1..];
            self.expect(Token::Equal)?;
            draft.updates.insert(field, self.expression(Integer)?);
        } else {
            return Err(self.error(
                "R002",
                if self.schema.transfer.is_some() {
                    "Write optional stops, move invalid CODE short CODE and optional set clauses. Policy supplies the routes."
                } else {
                    "Write optional stops, one move, routes and optional set clauses in that order."
                },
            ));
        }
        Ok(())
    }
}

impl Schema {
    fn emit(&self, name: &str, plan: Plan) -> String {
        let movement = plan.movement;
        let n = self.balances.len() + self.metadata.len();
        let tuple = |len| vec!["Int"; len].join(", ");
        let fields = self.fields().cloned().collect::<Vec<_>>().join(", ");
        let inputs = self
            .inputs
            .iter()
            .map(|s| format!("{s}: Int"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut out = format!(
            "pub fn {name}(state: #({}), {inputs}) -> #({}) {{\n  let #({fields}) = state\n  case {} {{\n",
            tuple(n),
            tuple(n + 1),
            movement.selector
        );
        // Every rejection returns the original tuple with a nonzero status.
        for (condition, status) in plan.stops {
            writeln!(out, "    _ if {condition} -> #({fields}, {status})").unwrap();
        }
        let qty = movement.amount;
        for (label, (source, target)) in plan.routes {
            writeln!(
                out,
                "    {label} if {qty} < 0 || {source} < {qty} -> #({fields}, {})",
                movement.short
            )
            .unwrap();
            // The same expression debits one field and credits one other.
            // Each metadata expression sees only the input bindings.
            write!(out, "    {label} -> #(").unwrap();
            for field in self.fields() {
                if field == &source {
                    write!(out, "{field} - {qty}, ").unwrap();
                } else if field == &target {
                    write!(out, "{field} + {qty}, ").unwrap();
                } else {
                    if let Some(expr) = plan.updates.get(field) {
                        write!(out, "{expr}, ").unwrap();
                    } else {
                        write!(out, "{field}, ").unwrap();
                    }
                }
            }
            out.push_str("0)\n");
        }
        writeln!(out, "    _ -> #({fields}, {})\n  }}\n}}", movement.invalid).unwrap();
        out
    }
}

#[cfg(test)]
mod tests;
