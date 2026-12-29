// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Lower a checked transition to a single, allocation-free C++23 function.
//! Field references become offsets. No source identifiers enter the header.
use super::{Diagnostic, Expr, Plan, Schema};
use std::collections::BTreeMap;
use std::fmt::Write;

fn literal(value: &str) -> Result<i64, Diagnostic> {
    value.parse::<i64>().map_err(|_| {
        Diagnostic::project(
            "R012",
            "Native transition literals, routes and status codes must fit a signed 64-bit integer.",
        )
    })
}

struct Emitter<'a> {
    fields: BTreeMap<&'a str, usize>,
    code: String,
    next: usize,
}

impl Emitter<'_> {
    fn temporary(&mut self) -> String {
        let name = format!("v{}", self.next);
        self.next += 1;
        name
    }

    fn checked(&mut self, op: &str, a: &str, b: &str, pad: &str) -> String {
        let result = self.temporary();
        writeln!(self.code, "{pad}std::int64_t {result};").unwrap();
        writeln!(
            self.code,
            "{pad}if (__builtin_{op}_overflow({a}, {b}, &{result})) return false;"
        )
        .unwrap();
        result
    }

    fn expression(&mut self, expr: &Expr, pad: &str) -> Result<String, Diagnostic> {
        let (op, left, right) = match expr {
            Expr::Field(name) => return Ok(format!("in[{}]", self.fields[name.as_str()])),
            Expr::Literal(value) => return Ok(format!("std::int64_t{{{}}}", literal(value)?)),
            Expr::Binary(op, left, right) => (*op, left, right),
        };
        let a = self.expression(left, pad)?;
        // A checked operation in a skipped operand must not report overflow.
        if matches!(op, "&&" | "||") {
            let result = self.temporary();
            let invert = if op == "||" { "!" } else { "" };
            writeln!(self.code, "{pad}bool {result} = {a};").unwrap();
            writeln!(self.code, "{pad}if ({invert}{result}) {{").unwrap();
            let b = self.expression(right, &format!("{pad}  "))?;
            writeln!(self.code, "{pad}  {result} = {b};\n{pad}}}").unwrap();
            return Ok(result);
        }
        let b = self.expression(right, pad)?;
        // Legal self-comparisons otherwise trigger -Wtautological-compare.
        // Evaluate both operands first so a checked operation is never lost.
        if a == b {
            match op {
                "==" | "<=" | ">=" => return Ok("true".into()),
                "!=" | "<" | ">" => return Ok("false".into()),
                _ => {}
            }
        }
        Ok(match op {
            "+" => self.checked("add", &a, &b, pad),
            "-" => self.checked("sub", &a, &b, pad),
            "*" => self.checked("mul", &a, &b, pad),
            // The checked grammar limits % to a positive literal divisor,
            // excluding both division by zero and INT64_MIN % -1.
            "%" | "<" | ">" | "<=" | ">=" | "==" | "!=" => {
                let result = self.temporary();
                writeln!(self.code, "{pad}const auto {result} = {a} {op} {b};").unwrap();
                result
            }
            _ => unreachable!("checked transition operator"),
        })
    }
}

// Keep the cost of forcing the generated function into its caller bounded.
// These are code generation heuristics, never limits on valid programs.
const INLINE_SLOTS: usize = 32;
const INLINE_ROUTES: usize = 16;
const INLINE_BYTES: usize = 16 * 1024;

pub(super) fn emit(schema: &Schema, plan: &Plan) -> Result<String, Diagnostic> {
    let inputs = schema.balances.len() + schema.metadata.len() + schema.inputs.len();
    if inputs > INLINE_SLOTS || plan.routes.len() > INLINE_ROUTES {
        return emit_compact(schema, plan);
    }
    emit_with_routes(schema, plan, true)
}

pub(super) fn emit_compact(schema: &Schema, plan: &Plan) -> Result<String, Diagnostic> {
    emit_with_routes(schema, plan, false)
}

fn emit_with_routes(schema: &Schema, plan: &Plan, specialize: bool) -> Result<String, Diagnostic> {
    let state = schema.balances.len() + schema.metadata.len();
    let inputs = state + schema.inputs.len();
    let attr = if specialize {
        "[[gnu::always_inline]] "
    } else {
        ""
    };
    let outputs = state + 1;
    let fields = schema
        .balances
        .iter()
        .chain(&schema.metadata)
        .chain(&schema.inputs)
        .enumerate()
        .map(|(i, name)| (name.as_str(), i))
        .collect();
    let mut emitter = Emitter {
        fields,
        next: 0,
        code: format!(
            r#"#pragma once
#include <cstddef>
#include <cstdint>
#include <cstring>

inline constexpr std::size_t aiv_input_count = {inputs};
inline constexpr std::size_t aiv_output_count = {outputs};

// Supply at least aiv_input_count readable and aiv_output_count writable slots.
// The buffers may overlap. Only arithmetic overflow returns false and leaves out untouched.
{attr}inline bool aiv_step(const std::int64_t* in, std::int64_t* out) noexcept {{
  const auto reject = [=](std::int64_t status) noexcept {{
    std::memmove(out, in, {state} * sizeof(*in));
    out[{state}] = status;
    return true;
  }};
"#
        ),
    };
    for (condition, status) in &plan.stops {
        let test = emitter.expression(condition, "  ")?;
        writeln!(
            emitter.code,
            "  if ({test}) return reject({});",
            literal(status)?
        )
        .unwrap();
    }
    let movement = &plan.movement;
    let selector = emitter.expression(&movement.selector, "  ")?;
    if !specialize {
        emitter.code.push_str("  std::size_t from, to;\n");
    }
    writeln!(emitter.code, "  switch ({selector}) {{").unwrap();
    let default = format!(
        "    default: return reject({});\n  }}\n",
        literal(&movement.invalid)?
    );
    for (label, (from, to)) in &plan.routes {
        let label = literal(label)?;
        let from = emitter.fields[from.as_str()];
        let to = emitter.fields[to.as_str()];
        if specialize {
            // Fixed offsets let the host compiler keep each slot in a register.
            // Keep the entire transfer inside the case, so an unmapped selector
            // never evaluates the amount and cannot expose a skipped overflow.
            writeln!(emitter.code, "    case {label}: {{").unwrap();
            emitter.transfer(plan, state, &from.to_string(), &to.to_string(), "      ")?;
            emitter.code.push_str("    }\n");
            if emitter.code.len() + default.len() + "}\n".len() > INLINE_BYTES {
                drop(emitter);
                return emit_compact(schema, plan);
            }
        } else {
            writeln!(
                emitter.code,
                "    case {label}: from = {from}; to = {to}; break;"
            )
            .unwrap();
        }
    }
    emitter.code.push_str(&default);
    if !specialize {
        emitter.transfer(plan, state, "from", "to", "  ")?;
    }
    emitter.code.push_str("}\n");
    Ok(emitter.code)
}

impl Emitter<'_> {
    fn transfer(
        &mut self,
        plan: &Plan,
        state: usize,
        from: &str,
        to: &str,
        pad: &str,
    ) -> Result<(), Diagnostic> {
        let movement = &plan.movement;
        let amount = self.expression(&movement.amount, pad)?;
        writeln!(
            self.code,
            "{pad}if ({amount} < 0 || in[{from}] < {amount}) return reject({});",
            literal(&movement.short)?
        )
        .unwrap();
        let debit = self.checked("sub", &format!("in[{from}]"), &amount, pad);
        let credit = self.checked("add", &format!("in[{to}]"), &amount, pad);

        // Stage every assignment before writing. Even a bare field may refer to a
        // slot that an earlier assignment would overwrite when in == out.
        let mut writes = String::new();
        for (name, expression) in &plan.updates {
            let i = self.fields[name.as_str()];
            let value = self.expression(expression, pad)?;
            writeln!(self.code, "{pad}const auto next{i} = {value};").unwrap();
            writeln!(writes, "{pad}out[{i}] = next{i};").unwrap();
        }
        writeln!(
            self.code,
            "{pad}std::memmove(out, in, {state} * sizeof(*in));\n{pad}out[{from}] = {debit};\n{pad}out[{to}] = {credit};\n{writes}{pad}out[{state}] = 0;\n{pad}return true;"
        )
        .unwrap();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
