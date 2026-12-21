//! The runner chooses the project and allowed operations, keeps ticket metadata
//! and attaches each author's body. A base identifies the checked inputs.
use crate::{
    Diagnostic, EXT, gleam,
    operation::{self, Sources},
    project, teach,
};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::{io, path::Path};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Read each input once. Hash the raw inputs in module order, before checking
/// installs trusted libraries or expands a transition into generated source.
/// A project that fails its check still has a fingerprint.
pub(crate) fn read(
    root: &Path,
    is_gleam: bool,
) -> Result<(String, Sources, crate::infra::Inputs, String), Diagnostic> {
    let extension = if is_gleam { gleam::EXT } else { EXT };
    let config = operation::config(root, is_gleam)?;
    let sources = project::load_sources(root, extension)?;
    let (product, decision) = if is_gleam {
        (None, None)
    } else {
        (
            crate::evidence::product(root)?,
            crate::evidence::decision(root)?,
        )
    };
    let inputs = crate::infra::inputs(root)?;
    let base = input_base(
        extension,
        &config,
        product.as_deref(),
        decision.as_deref(),
        &inputs,
        &sources,
    );
    Ok((config, sources, inputs, base))
}

fn snapshot(
    root: &Path,
    is_gleam: bool,
    sources: &mut Sources,
) -> Result<(String, String), Diagnostic> {
    let (config, loaded, inputs, base) = read(root, is_gleam)?;
    *sources = loaded;
    if !inputs.is_empty() {
        let app = operation::check(&config, is_gleam, sources)?;
        crate::infra::compile(&inputs, &app)?;
    }
    Ok((config, base))
}

/// Both author tickets and operator observations bind exactly the inputs checked.
pub(crate) fn input_base(
    extension: &str,
    config: &str,
    product: Option<&str>,
    decision: Option<&str>,
    inputs: &crate::infra::Inputs,
    sources: &Sources,
) -> String {
    let mut hash = Sha256::new();
    let mut field = |text: &str| {
        hash.update((text.len() as u64).to_be_bytes());
        hash.update(text.as_bytes());
    };
    field(VERSION);
    field(env!("AIV_KIT_SOURCES"));
    field(extension);
    field(config);
    // Keep product prose and operator evidence out of author cards. A change to
    // either still invalidates an outstanding edit, even with identical code.
    if let Some(product) = product {
        field("product.toml");
        field(product);
    }
    if let Some(decision) = decision {
        field("decision.json");
        field(decision);
    }
    for (path, contract) in inputs {
        field(&format!("infra/{path}"));
        field(contract);
    }
    for (name, source) in sources.iter() {
        field(name);
        field(source);
    }
    let mut base = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(base, "{byte:02x}").unwrap();
    }
    base
}

pub fn ticket(
    root: &Path,
    operation: &str,
    is_gleam: bool,
    sources: &mut Sources,
) -> Result<(), Diagnostic> {
    let (config, base) = snapshot(root, is_gleam, sources)?;
    let original = operation::check(&config, is_gleam, sources)?;
    let card = teach::checked_card(&original, operation, &config, is_gleam, false, sources)?;
    println!(
        "{}",
        json!({"operation":operation,"base":base,"version":VERSION,"markdown":card})
    );
    Ok(())
}

// An untagged struct variant requires an object. A derived struct alone would
// also accept a positional array where the field names are missing.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Proposal {
    Body {
        operation: String,
        base: String,
        body: String,
    },
}

fn batch_error() -> Diagnostic {
    Diagnostic::project(
        "C007",
        "Choose distinct operations with --allow. Supply one JSON object with operation, base and body per operation in a single array.",
    )
}

pub fn compose(
    root: &Path,
    allow: &[String],
    is_gleam: bool,
    sources: &mut Sources,
) -> Result<(), Diagnostic> {
    let mut remaining: BTreeSet<_> = allow.iter().map(String::as_str).collect();
    if remaining.is_empty() || remaining.len() != allow.len() {
        return Err(batch_error());
    }
    let proposals: Vec<Proposal> =
        serde_json::from_reader(io::stdin().lock()).map_err(|_| batch_error())?;
    let mut authorized = BTreeMap::new();
    for Proposal::Body {
        operation,
        base,
        body,
    } in proposals
    {
        let op = remaining.take(operation.as_str()).ok_or_else(batch_error)?;
        authorized.insert(op, (base, body));
    }
    if !remaining.is_empty() {
        return Err(batch_error());
    }

    let (config, base) = snapshot(root, is_gleam, sources)?;
    if authorized.values().any(|(id, _)| id != &base) {
        return Err(Diagnostic::project(
            "C006",
            "The project or compiler changed. Issue fresh tickets and review the bodies against the new base.",
        ));
    }
    let original = operation::check(&config, is_gleam, sources)?;
    let mut edits = authorized
        .into_iter()
        .map(|(op, (_, body))| Ok((operation::select(&original, sources, op)?, body)))
        .collect::<Result<Vec<_>, Diagnostic>>()?;

    // No author may depend on another edit to pass. Two valid edits can
    // still interact, for example by making an effectful call cycle pure.
    if edits.len() > 1 {
        for edit in &mut edits {
            let module = edit.0.module;
            let saved = sources[module].clone();
            operation::apply(
                &original,
                &config,
                is_gleam,
                sources,
                std::slice::from_mut(edit),
            )?;
            sources.insert(module.to_owned(), saved);
        }
    }
    operation::apply(&original, &config, is_gleam, sources, &mut edits)?;
    let modules: BTreeMap<_, _> = edits
        .iter()
        .map(|(e, _)| (e.module, &sources[e.module]))
        .collect();
    println!("{}", json!({"ok":true,"base":base,"modules":modules}));
    Ok(())
}
