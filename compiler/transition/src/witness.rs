// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Search for a concrete difference on a bounded sample of native ABI rows.
use super::{Diagnostic, Expr, Plan, Schema, native};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Slots<'a> = BTreeMap<&'a str, usize>;

fn number(s: &str) -> i64 {
    s.parse().expect("validated native literal")
}

// The parser already checked operand types. Booleans use 0 and 1 internally.
// None means checked arithmetic overflow, which produces no output row.
fn eval(expr: &Expr, slots: &Slots, row: &[i64]) -> Option<i64> {
    let (op, a, b) = match expr {
        Expr::Field(name) => return Some(row[slots[name.as_str()]]),
        Expr::Literal(n) => return Some(number(n)),
        Expr::Binary(op, a, b) => (*op, a, b),
    };
    let a = eval(a, slots, row)?;
    match op {
        "&&" if a == 0 => return Some(0),
        "||" if a != 0 => return Some(1),
        _ => {}
    }
    let b = eval(b, slots, row)?;
    match op {
        "+" => a.checked_add(b),
        "-" => a.checked_sub(b),
        "*" => a.checked_mul(b),
        "%" => a.checked_rem(b),
        "<" => Some((a < b).into()),
        ">" => Some((a > b).into()),
        "<=" => Some((a <= b).into()),
        ">=" => Some((a >= b).into()),
        "==" => Some((a == b).into()),
        "!=" => Some((a != b).into()),
        "&&" | "||" => Some(b),
        _ => unreachable!("checked transition operator"),
    }
}

fn step(plan: &Plan, slots: &Slots, state: usize, row: &[i64]) -> Option<Vec<i64>> {
    let reject = |code: &str| {
        let mut out = row[..state].to_vec();
        out.push(number(code));
        Some(out)
    };
    for (guard, code) in &plan.stops {
        if eval(guard, slots, row)? != 0 {
            return reject(code);
        }
    }
    let movement = &plan.movement;
    let key = eval(&movement.selector, slots, row)?.to_string();
    let Some((from, to)) = plan.routes.get(&key) else {
        return reject(&movement.invalid);
    };
    let (from, to) = (slots[from.as_str()], slots[to.as_str()]);
    let amount = eval(&movement.amount, slots, row)?;
    if amount < 0 || row[from] < amount {
        return reject(&movement.short);
    }
    let mut out = row[..state].to_vec();
    out[from] = row[from].checked_sub(amount)?;
    out[to] = row[to].checked_add(amount)?;
    for (name, value) in &plan.updates {
        out[slots[name.as_str()]] = eval(value, slots, row)?;
    }
    out.push(0);
    Some(out)
}

// Estimate the work of one probe while gathering a small set of boundaries.
fn inspect(expr: &Expr, points: &mut BTreeSet<i64>) -> usize {
    match expr {
        Expr::Binary(_, a, b) => 1 + inspect(a, points) + inspect(b, points),
        Expr::Literal(n) if points.len() < 64 => {
            points.insert(number(n));
            1
        }
        _ => 1,
    }
}

impl Schema {
    /// Compare a deterministic sample. A miss does not establish equivalence.
    pub fn witness(
        &self,
        module: &str,
        name: &str,
        before: &str,
        after: &str,
        limit: usize,
    ) -> Result<Value, Diagnostic> {
        let checked_plan = |body| {
            let plan = self.parse(module, name, body)?;
            native::emit_compact(self, &plan)?;
            Ok::<_, Diagnostic>(plan)
        };
        let before = checked_plan(before)?;
        let after = checked_plan(after)?;
        let state = self.fields().count();
        let slots: Slots = self
            .fields()
            .chain(&self.inputs)
            .enumerate()
            .map(|(i, name)| (name.as_str(), i))
            .collect();
        let mut seed = vec![1; slots.len()];
        seed[..self.balances.len()].fill(3);
        seed[self.balances.len()..state].fill(0);
        let mut aligned = seed.clone();
        let mut cost = slots.len();
        let mut points = BTreeSet::new();
        let mut routes = BTreeSet::new();
        for plan in [&before, &after] {
            for (guard, _) in &plan.stops {
                cost += inspect(guard, &mut points);
                // Try to pass simple equality gates such as expected != revision.
                if let Expr::Binary("!=", a, b) = guard
                    && let (Expr::Field(a), Expr::Field(b)) = (&**a, &**b)
                {
                    let (i, j) = (slots[a.as_str()], slots[b.as_str()]);
                    if i.min(j) < state && i.max(j) >= state {
                        seed[i.max(j)] = seed[i.min(j)];
                        aligned[i] = seed[i.min(j)] + 1;
                        aligned[j] = aligned[i];
                    }
                }
            }
            let selector = &plan.movement.selector;
            cost += inspect(selector, &mut points) + inspect(&plan.movement.amount, &mut points);
            for expr in plan.updates.values() {
                cost += inspect(expr, &mut points);
            }
            for key in plan.routes.keys().take(32) {
                let label = number(key);
                points.insert(label);
                if let Expr::Field(field) = selector {
                    routes.insert((slots[field.as_str()], label));
                }
            }
        }

        // Bound both row storage and evaluation even for very wide or long plans.
        let budget = limit.min(65_536).min((4_194_304 / cost).max(1));
        let mut seeds = vec![seed.clone()];
        for (slot, label) in routes.into_iter().take(budget) {
            if seed[slot] != label {
                let mut row = seed.clone();
                row[slot] = label;
                seeds.push(row);
            }
        }
        if aligned != seed {
            seeds.push(aligned);
        }
        let values = [1, 0, 2, 3, -1, i64::MAX, i64::MIN].into_iter().chain(
            points
                .into_iter()
                .flat_map(|x| [x, x - 1, x.saturating_add(1), -x]),
        );
        // Try each route, then vary one field at a time around each seed.
        let variants = values.flat_map(|value| {
            seeds.iter().flat_map(move |seed| {
                let start = if value < 0 { state } else { 0 };
                (start..seed.len()).map(move |i| {
                    let mut row = seed.clone();
                    row[i] = value;
                    row
                })
            })
        });
        let mut seen = BTreeSet::new();
        let mut checked = 0;
        for input in seeds.iter().cloned().chain(variants).take(4 * budget) {
            if !seen.insert(input.clone()) {
                continue;
            }
            checked += 1;
            let a = step(&before, &slots, state, &input);
            let b = step(&after, &slots, state, &input);
            if a != b {
                let changed = match (&a, &b) {
                    (Some(a), Some(b)) => self
                        .fields()
                        .map(|field| match field.as_str() {
                            "status" => "state.status",
                            "overflow" => "state.overflow",
                            other => other,
                        })
                        .chain(["status"])
                        .zip(a.iter().zip(b))
                        .filter_map(|(name, (x, y))| (x != y).then_some(name))
                        .collect(),
                    _ => vec!["overflow"],
                };
                let output =
                    |v: Option<Vec<i64>>| v.map_or_else(|| json!("overflow"), |v| json!(v));
                return Ok(json!({
                    "different": true, "checked": checked, "exhaustive": false,
                    "input": input, "before": output(a), "after": output(b), "changed": changed
                }));
            }
            if checked == budget {
                break;
            }
        }
        Ok(json!({"different": false, "checked": checked, "exhaustive": false}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = r#"stop 10 if id <= 0 || expected < 0 || op < 1 || op > 5 || qty < 1 || qty > 1000
stop 1 if id == last_id && op == last_op && qty == last_qty && expected == version - 1
stop 11 if id == last_id
stop 12 if id < last_id
stop 13 if expected != version
move qty by op invalid 10 short 14
1: available -> reserved
2: reserved -> available
3: reserved -> shipped
4: shipped -> returned
5: returned -> available
set version = version + 1
set last_id = id
set last_op = op
set last_qty = qty
"#;
    const CHANGED: &str = r#"stop 10 if id <= 0 || expected < 0 || op < 1 || op > 6 || qty < 1 || qty > 1000
stop 1 if id == last_id && op == last_op && qty == last_qty && expected == version - 1
stop 11 if id == last_id
stop 12 if id < last_id
stop 13 if expected != version
stop 15 if op == 6 && qty % 3 != 0
move qty by op invalid 10 short 14
1: available -> reserved
2: reserved -> available
3: reserved -> shipped
4: shipped -> returned
5: returned -> available
6: available -> shipped
set version = version + 1
set last_id = id
set last_op = op
set last_qty = qty
"#;

    const CONTRACT: &str = r#"[transitions."ledger.step"]
balances = ["available", "reserved", "shipped", "returned"]
metadata = ["version", "last_id", "last_op", "last_qty"]
inputs = ["id", "expected", "op", "qty"]
"#;

    fn ledger() -> Schema {
        let contract: BTreeMap<String, BTreeMap<String, Schema>> =
            toml::from_str(CONTRACT).unwrap();
        contract["transitions"]["ledger.step"].clone()
    }

    fn compare(before: &str, after: &str, limit: usize) -> Value {
        ledger()
            .witness("ledger", "step", before, after, limit)
            .unwrap()
    }

    #[test]
    fn field_names_cannot_obscure_errors_or_the_result_code() {
        let mut schema = ledger();
        schema.metadata.extend(["status".into(), "overflow".into()]);
        let after = format!("{BASE}\nset status = 1\nset overflow = 2\n");
        let delta = schema.witness("ledger", "step", BASE, &after, 10).unwrap();
        assert_eq!(delta["changed"], json!(["state.status", "state.overflow"]));
    }

    #[test]
    fn route_extension_and_probe_limit() {
        let miss = json!({"different": false, "checked": 5, "exhaustive": false});
        assert_eq!(compare(BASE, CHANGED, 5), miss);
        assert_eq!(compare(BASE, BASE, 5), miss);
        let hit = compare(BASE, CHANGED, 4096);
        assert_eq!(hit, compare(BASE, CHANGED, 6));
        assert_eq!(hit["input"], json!([3, 3, 3, 3, 0, 0, 0, 0, 1, 0, 6, 1]));
        assert_eq!(hit["before"][8], 10);
        assert_eq!(hit["after"][8], 15);
        assert_eq!(hit["changed"], json!(["status"]));
        assert_eq!(hit["exhaustive"], false);
    }

    #[test]
    fn wrong_destination_and_missing_revision_gate() {
        let wrong = BASE.replace("available -> reserved", "available -> shipped");
        let hit = compare(BASE, &wrong, 1);
        assert_eq!(hit["input"], json!([3, 3, 3, 3, 0, 0, 0, 0, 1, 0, 1, 1]));
        assert_eq!(hit["before"], json!([2, 4, 3, 3, 1, 1, 1, 1, 0]));
        assert_eq!(hit["after"], json!([2, 3, 4, 3, 1, 1, 1, 1, 0]));
        assert_eq!(hit["changed"], json!(["reserved", "shipped"]));

        let stale = BASE.replace("stop 13 if expected != version", "");
        let hit = compare(BASE, &stale, 4096);
        assert_eq!(hit["input"][4], 1);
        assert_eq!(hit["input"][9], 0);
        assert_eq!(hit["before"][8], 13);
        assert_eq!(hit["after"][8], 0);

        let reset = BASE.replace("version + 1", "1");
        let hit = compare(BASE, &reset, 4096);
        assert_eq!(hit["input"][4], 1);
        assert_eq!(hit["input"][9], 1);
        assert_eq!(hit["changed"], json!(["version"]));
    }

    #[test]
    fn boundary_values_and_overflow_have_concrete_witnesses() {
        let hit = compare(BASE, &BASE.replace("qty > 1000", "qty >= 1000"), 4096);
        assert_eq!(hit["input"][11], 1000);
        let hit = compare(BASE, &format!("stop 99 if id == -7\n{BASE}"), 4096);
        assert_eq!(hit["input"][8], -7);
        let overflow = BASE.replace("version + 1", "9223372036854775807 + qty");
        let hit = compare(BASE, &overflow, 1);
        assert_eq!(hit["after"], "overflow");
        assert_eq!(hit["changed"], json!(["overflow"]));
        assert_eq!(compare(&overflow, &overflow, 1)["different"], false);
    }

    #[test]
    fn validates_both_plans_even_before_sampling() {
        for (before, after, code) in [
            ("", BASE, "R009"),
            (BASE, "stop 1 if typo == 2", "R003"),
            (
                BASE,
                "move qty by op invalid 4 short 5\n9223372036854775808: shipped -> returned",
                "N001",
            ),
        ] {
            let err = ledger()
                .witness("ledger", "step", before, after, 0)
                .unwrap_err();
            assert_eq!(err.code, code);
        }
    }

    #[test]
    fn checked_step_preserves_native_evaluation_order_and_original_bindings() {
        let s = ledger();
        let slots: Slots = s
            .fields()
            .chain(&s.inputs)
            .enumerate()
            .map(|(i, name)| (name.as_str(), i))
            .collect();
        let run = |body: &str| {
            let plan = s.parse("ledger", "step", body).unwrap();
            step(&plan, &slots, 8, &[4, 3, 0, 0, 5, 7, 0, 0, 1, 0, 1, 2])
        };
        let body = "move qty by op invalid 8 short 9\n1: available -> reserved\n";
        let overflow = "9223372036854775807 + qty";
        let stopped = format!(
            "stop 2 if op != 1 && {overflow} < 1\nstop 3 if op == 1 || {overflow} < 1\nstop 4 if op == 1\n{}",
            body.replace("by op", &format!("by {overflow}"))
        );
        assert_eq!(run(&stopped), Some(vec![4, 3, 0, 0, 5, 7, 0, 0, 3]));
        let unknown = body.replace("qty", overflow).replace("1:", "2:");
        assert_eq!(run(&unknown), Some(vec![4, 3, 0, 0, 5, 7, 0, 0, 8]));
        let short = format!("{}set version = {overflow}", body.replace("qty", "-qty"));
        assert_eq!(run(&short), Some(vec![4, 3, 0, 0, 5, 7, 0, 0, 9]));
        let swap = format!("{body}set version = last_id\nset last_id = version + available");
        assert_eq!(run(&swap), Some(vec![2, 5, 0, 0, 7, 9, 0, 0, 0]));
    }
}
