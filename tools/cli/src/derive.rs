//! Generate one constrained, reproducible service from an approved product
//! contract. A reviewer's digest and acceptance oracle live outside the tree.
use crate::{Diagnostic, advice, contract, project, runtime};
use aiv_transition::{form::lower::Forms, show};
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(clap::Args)]
pub struct Args {
    /// Product specification, independent of the working program.
    pub spec: PathBuf,
    /// Bind the independently provisioned PostgreSQL login into the revision.
    #[arg(long, default_value = "aiv_review")]
    role: String,
    /// Apply one supported change sentence as a separate delta.
    #[arg(long)]
    change: Option<String>,
    /// Pin the exact specification and delta from the reviewer's preview.
    #[arg(long)]
    revision: Option<String>,
    /// Create a new service directory. Existing files are never replaced.
    #[arg(long, requires = "revision", conflicts_with = "verify")]
    output: Option<PathBuf>,
    /// Check the independently supplied tree against the pinned decisions.
    #[arg(long, requires = "revision")]
    verify: Option<PathBuf>,
}

fn error(message: &'static str) -> Diagnostic {
    Diagnostic::project("S004", message)
}

fn quorum(sentence: &str) -> Result<u8, Diagnostic> {
    let s = sentence.trim().to_lowercase();
    let words = s
        .strip_suffix('.')
        .unwrap_or(&s)
        .split_whitespace()
        .collect::<Vec<_>>();
    let n = match words.as_slice() {
        ["require", n, "independent", "approvals"]
        | ["require", n, "approvals"]
        | ["exige", n, "aprobaciones", "independientes"]
        | ["exige", n, "aprobaciones"] => Some(n),
        _ => None,
    };
    n.and_then(|v| v.parse::<u8>().ok().filter(|x| (1..=64).contains(x) && x.to_string()==**v))
        .ok_or_else(||error("Unresolved requirement. Change only the quorum with 'Require 3 approvals.' or 'Exige 3 aprobaciones.'. Review other changes in the specification."))
}

const DOMAIN: &str = "Status = Draft | Published\nDocument(status Status, title String, content String)\n";
// Check the proposal without rewriting accepted text.
fn predicate(doc: &advice::Document) -> String {
    let [title, content] = doc.reject_blank();
    let value = |name: &str, check_blank: bool| {
        if check_blank {
            format!("text.nonblank(next.{name})")
        } else {
            format!("next.{name} != \"\"")
        }
    };
    format!(
        "main next = {} && {}\n",
        value("title", title),
        value("content", content)
    )
}

fn manifest(role: &str) -> String {
    format!(
        r#"entry = "review"

[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_EDITORIAL_KEY"

[postgres]
role = "{role}"
"#
    )
}

/// Who may read the document, how many people approve it and what the rule may use.
fn access(minimum: u8, doc: &advice::Document) -> Forms {
    let [title, content, status] = doc.fields();
    let mut values = vec![
        "publish.field=status".to_owned(),
        format!("publish.minimum={minimum}"),
        format!("status={status}"),
        format!("title={title}"),
        format!("content={content}"),
    ];
    if doc.status_exp {
        values.push("sql.plaintext=status".into());
    }
    let imports = match doc.reject_blank().contains(&true) {
        true => "imports=domain, aiv/text",
        false => "imports=domain",
    };
    let review = ["exports=main", imports].map(String::from);
    Forms::from([
        contract::begun("access/document", &values),
        contract::begun("modules/domain", &["exports=none".into()]),
        contract::begun("modules/review", &review),
    ])
    .beside("modules/review", "MainInput(next Document)\n")
}

fn verify(
    root: &Path,
    config: &str,
    forms: &Forms,
    evidence: &str,
    expected: &BTreeMap<String, String>,
) -> Result<(), Diagnostic> {
    if root.is_symlink() || !root.is_dir() || !crate::infra::inputs(root)?.is_empty() {
        return Err(error(
            "Expected one generated service without extra infrastructure.",
        ));
    }
    let binding = root.join("decision.json");
    if binding.is_symlink()
        || !binding.is_file()
        || binding.metadata()?.len() != evidence.len() as u64
        || fs::read_to_string(binding)? != evidence
    {
        return Err(error(
            "Evidence belongs to another requirement or decision. Review and re-derive the approved inputs.",
        ));
    }
    let file = root.join("aiv.toml");
    if file.is_symlink() || !file.is_file() || file.metadata()?.len() > 65536 {
        return Err(error("Missing or invalid application contract."));
    }
    let loaded = fs::read_to_string(file)?;
    // Reject new imports, removed restrictions and changes to grant scope.
    // Reordering TOML tables and ordinary comments has no semantic effect.
    let actual = toml::from_str::<toml::Table>(&loaded)
        .map_err(|_| error("Invalid application contract."))?;
    let approved = toml::from_str::<toml::Table>(config).expect("compiler template");
    if actual != approved || Forms::read(root)? != *forms {
        return Err(error(
            "Contract differs from approved policy. Restore the manifest or issue a new specification.",
        ));
    }
    let mut sources = project::load(root)?;
    if &sources != expected {
        return Err(error(
            "The generated domain or rule changed. Re-derive it from the pinned specification.",
        ));
    }
    project::check_config(
        &project::config(root)?,
        &mut sources,
        &project::Beside::read(root)?,
    )?;
    Ok(())
}

pub fn run(args: &Args) -> Result<(), Diagnostic> {
    let (spec, id) = advice::load(&args.spec)?;
    let policy=spec.publication.as_ref().filter(|p|p.buildable()).ok_or_else(||error(
        "The document profile requires 1..64 distinct current approvals, excludes the author and delivers to an inbox."))?;
    if !advice::clear(&spec) {
        return Err(error(
            "Resolve all findings with aivk advise --strict before generating a service.",
        ));
    }
    let old = policy.minimum;
    let new = args
        .change
        .as_deref()
        .map(quorum)
        .transpose()?
        .unwrap_or(old);
    if args.role.len() > 41
        || !args.role.starts_with(|c: char| c.is_ascii_lowercase())
        || !args
            .role
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    {
        return Err(error("Choose one dedicated lowercase service login."));
    }
    let document=spec.document.as_ref().filter(|d|d.nonempty_title && d.nonempty_content && d.local_inbox)
        .ok_or_else(||error("Explicitly approve all [document] read roles, status_exp, a local inbox and both nonempty checks. No visibility is inferred from free text."))?;
    let config = manifest(&args.role);
    let forms = access(new, document);
    let lowered = contract::lowered(&config, &forms)?;
    let rule = predicate(document);
    let [title, content] = document.reject_blank();
    let expected = BTreeMap::from([
        ("domain".to_string(), DOMAIN.to_owned()),
        ("review".to_string(), rule.clone()),
    ]);
    let artifact = runtime::shape_id(&json!([lowered, expected]).to_string());
    let revision = runtime::shape_id(
        &json!([
            env!("CARGO_PKG_VERSION"),
            env!("AIV_KIT_SOURCES"),
            "document-v1",
            id,
            args.change,
            artifact
        ])
        .to_string(),
    );
    if let Some(pin) = &args.revision
        && pin != &revision
    {
        return Err(error(
            "Stale approval. Review the current Kit, specification, change and artifact before delivery.",
        ));
    }
    let app = project::check_config(&lowered, &mut expected.clone(), &Default::default())?;
    let gate = app.gate.as_ref().expect("checked template");
    let evidence = format!(
        "{}\n",
        json!({"source":id,"revision":revision,"artifact":artifact,"operation":"review.main","policy":gate.digest,"minimum":new})
    );
    let phase = if let Some(root) = &args.output {
        // Write the manifest last. Never write into a previous build.
        fs::create_dir(root)
            .map_err(|_| error("Select a new output directory with an existing trusted parent."))?;
        fs::create_dir(root.join("src"))?;
        for (name, src) in &expected {
            fs::write(root.join(format!("src/{name}.aivl")), src)?;
        }
        fs::write(root.join("decision.json"), &evidence)?;
        fs::write(root.join("aiv.toml"), &config)?;
        contract::plant(root, &forms)?;
        verify(root, &config, &forms, &evidence, &expected)?;
        "generated"
    } else if let Some(root) = &args.verify {
        verify(root, &config, &forms, &evidence, &expected)?;
        "verified"
    } else {
        "preview"
    };
    let witness = if old == new {
        None
    } else {
        Some(json!({"independent_current":old.min(new),"before":old<new,"after":new<old}))
    };
    show::json(&json!({
            "ok":true,"phase":phase,"profile":"document-v1","source":id,"revision":revision,
            "artifact":artifact,"operation":"review.main","rule":rule.trim(),"record":DOMAIN.trim(),
            "text_boundary":{"input":" ","accepted_as_title":!title,"accepted_as_content":!content,"other_field":"x","preserve_input":true},
            "delta":if old==new{json!({})}else{json!({"access.minimum":{"from":old,"to":new}})},
            "witness":witness,"access":gate.report(),"history":runtime::storage_shape(&app),
            "obligations":["PUB-01 current grants","PUB-02 exact approved revision","PUB-03 receipt and one local inbox item"],
            "verification":"generated inputs and compiler only","requirement_interpreted":false,"inbox":"local_marker_only","authorization_source":"operator_directory","external":["authentication provider","operator grants","recipient delivery","natural language interpretation","acceptance observations"]
        }));
    Ok(())
}
