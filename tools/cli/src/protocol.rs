//! Affine handles checked on the resolved Aiv syntax tree.
use aiv_transition::show::{self, Name};
use aiv_transition::shown;
use crate::{Diagnostic, Effects, project};
use aiv_core::ast::TypedModule;
use std::{collections::BTreeMap, path::Path};

pub(crate) const MODULE: &str = "aiv/protocol";
pub(crate) const LIBRARY: &str = r#"
import aiv/tx

pub opaque type Transaction(a) { Transaction(a) }
pub opaque type Borrow(a) { Borrow(a) }
pub opaque type View { View(String, Int) }
pub opaque type Request { Request(String, Int) }
pub type Failure { Expired }

pub fn begin(next: a) -> Transaction(a) { Transaction(next) }
pub fn borrow(owner: Transaction(a)) -> Borrow(a) {
  let Transaction(next) = owner
  Borrow(next)
}
pub fn read(loan: Borrow(a)) -> a {
  let Borrow(value) = loan
  value
}
pub fn inspect(owner: Transaction(a), check: fn(a) -> b) -> b {
  let Transaction(value) = owner
  check(value)
}
pub fn commit(owner: Transaction(a)) -> tx.Decision {
  let Transaction(_) = owner
  tx.Commit
}
pub fn cancel(owner: Transaction(a), why: String) -> tx.Decision {
  let Transaction(_) = owner
  tx.Reject(why)
}
pub fn open(key: String, generation: Int) -> View {
  View(key, generation)
}
pub fn reopen(view: View) -> View {
  let View(key, generation) = view
  case generation >= 0 {
    True -> View(key, generation + 1)
    False -> View(key, generation)
  }
}
pub fn ask(view: View) -> Request {
  let View(key, generation) = view
  Request(key, generation)
}
pub fn reply(view: View, ticket: Request, current: Int, value: a) -> Result(a, Failure) {
  let View(key, generation) = view
  let Request(original, expected) = ticket
  case key == original && generation == expected && current == generation && generation >= 0 {
    True -> Ok(value)
    False -> Error(Expired)
  }
}
pub fn drop(ticket: Request) -> Nil {
  let Request(_, _) = ticket
  Nil
}
pub fn close(view: View) -> Nil {
  let View(_, _) = view
  Nil
}
"#;

mod check;

pub(crate) fn verify(
    entry: &str,
    modules: &BTreeMap<String, TypedModule>,
    effects: &Effects,
) -> Result<(), Diagnostic> {
    check::check(entry, modules, effects).map(|_| ())
}

pub(crate) fn run(
    path: &Path,
    json: bool,
    sources: &mut BTreeMap<String, String>,
) -> Result<(), Diagnostic> {
    *sources = project::load(path)?;
    let app = project::check(path, sources)?;
    if !app.builtins.contains_key(MODULE) {
        return Err(Diagnostic::project(
            "L001",
            "Expected a project with an aiv/protocol import.",
        ));
    }
    let steps = check::check(&app.entry, &app.modules, &app.effects)?;
    if steps.is_empty() {
        return Err(Diagnostic::project(
            "L001",
            "The protocol has no operations.",
        ));
    }
    if json {
        show::json(&serde_json::json!({"ok":true,"entry":app.entry,"steps":steps}));
    } else {
        for step in steps {
            show::say(shown![Name(&step.operation), "@", step.offset, " ", Name(&step.action)]);
        }
    }
    Ok(())
}
