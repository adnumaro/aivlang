//! Generate a canonical project or change a predicate in place.
//! Always compile and run the entire reviewed domain before publishing files.
mod contract;
mod emit;

use crate::{Diagnostic, EXT, compose, contract::Contracts, operation, project, runtime, witness};
use aiv_transition::show;
use contract::{Input, Plan};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(clap::Args)]
pub struct Args {
    /// Policy TOML, or MODULE.FUNCTION with --from and --expect.
    input: String,
    /// Preserve all other decisions of this reviewed project.
    #[arg(long, requires = "expect")]
    from: Option<PathBuf>,
    /// Exact reviewed changes, in witness --expect format.
    #[arg(long, requires = "from")]
    expect: Option<PathBuf>,
    /// Independently retained must_allow / must_deny obligations.
    #[arg(long)]
    invariants: Option<PathBuf>,
    /// Approval pin from a separate review of this exact preview.
    #[arg(long)]
    revision: Option<String>,
    /// Create a new project with the checked inputs only.
    #[arg(long, requires = "revision", conflicts_with = "verify")]
    output: Option<PathBuf>,
    /// Require byte-identical compiler inputs and recheck all outcomes.
    #[arg(long, requires = "revision")]
    verify: Option<PathBuf>,
    /// Return decision counts only. Keep the full preview for independent approval.
    #[arg(long)]
    brief: bool,
}

fn invalid_file() -> Diagnostic {
    Diagnostic::project(
        "G909",
        "Expected a regular UTF-8 input up to 64 KiB or a fresh output directory.",
    )
}
fn drift() -> Diagnostic {
    Diagnostic::project(
        "G911",
        "The compiler inputs differ from the generated project.",
    )
}
pub(crate) fn read(file: &Path) -> Result<String, Diagnostic> {
    let meta = file.symlink_metadata().map_err(|_| invalid_file())?;
    if !meta.is_file() || meta.len() > 65536 {
        return Err(invalid_file());
    }
    let mut text = String::new();
    fs::File::open(file)?
        .take(65537)
        .read_to_string(&mut text)
        .map_err(|_| invalid_file())?;
    if text.len() > 65536 {
        return Err(invalid_file());
    }
    Ok(text)
}

#[derive(PartialEq)]
struct Project {
    manifest: String,
    sources: operation::Sources,
    beside: project::Beside,
    product: Option<String>,
    decision: Option<String>,
}

impl Project {
    fn new(plan: &Plan) -> Self {
        let op = &plan.operation;
        let mut header = op.clone();
        let mut types = BTreeMap::new();
        for input in &plan.inputs {
            header.push_str(&format!(" {} ", input.name));
            if input.ty != "Bool" {
                types.insert(&input.ty, &input.values);
            }
            header.push_str(&input.ty);
        }
        let mut main = vec![format!("exports=main, {op}")];
        let mut forms = Vec::new();
        let body = emit::body(plan, None);
        let mut sources =
            BTreeMap::from([("main".into(), format!("main = Nil\n\n{header} = {body}\n"))]);
        if !types.is_empty() {
            main.push("imports=domain".into());
            forms.push(crate::contract::begun("modules/domain", &["exports=none".into()]));
            let mut domain = String::new();
            for (name, values) in types {
                let variants = values
                    .iter()
                    .map(|v| v.as_str().unwrap())
                    .collect::<Vec<_>>()
                    .join(" | ");
                domain.push_str(&format!("{name} = {variants}\n"));
            }
            sources.insert("domain".into(), domain);
        }
        forms.push(crate::contract::begun("modules/main", &main));
        let forms = forms.into_iter().collect();
        let contracts = Contracts::new("entry = \"main\"\n".into(), forms);
        let manifest = contracts.config(false).expect("forms of the Kit");
        project::drop_needless(&manifest, &mut sources);
        Self {
            manifest,
            sources,
            beside: project::Beside {
                contracts,
                // It has no static/, and a project on disk says so.
                statics: Some(Default::default()),
                ..Default::default()
            },
            product: None,
            decision: None,
        }
    }

    fn load(root: &Path) -> Result<Self, Diagnostic> {
        if root.is_symlink() || !root.is_dir() {
            return Err(drift());
        }
        let optional = |name: &str| {
            let path = root.join(name);
            if path.is_symlink() {
                return Err(drift());
            }
            path.try_exists()?.then(|| read(&path)).transpose()
        };
        Ok(Self {
            manifest: project::config(root)?,
            sources: project::load(root)?,
            beside: project::Beside::read(root)?,
            product: optional("product.toml")?,
            decision: optional("decision.json")?,
        })
    }

    fn base(&self) -> String {
        let product = self.product.as_deref().map(runtime::shape_id);
        let decision = self.decision.as_deref().map(runtime::shape_id);
        compose::input_base(
            EXT,
            &self.manifest,
            product.as_deref(),
            decision.as_deref(),
            &self.beside.infra,
            &self.sources,
        )
    }

    fn write(&self, root: &Path) -> Result<(), Diagnostic> {
        fs::create_dir(root).map_err(|_| invalid_file())?;
        let file = |name: &str, text: &str| -> Result<(), Diagnostic> {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::File::create_new(path)?.write_all(text.as_bytes())?;
            Ok(())
        };
        for (name, text) in &self.sources {
            file(&format!("src/{name}.{EXT}"), text)?;
        }
        for (name, text) in &self.beside.infra {
            file(&format!("infra/{name}"), text)?;
        }
        for (name, text) in &self.beside.samples {
            file(&format!("samples/{name}"), text)?;
        }
        if let Some(text) = &self.product {
            file("product.toml", text)?;
        }
        if let Some(text) = &self.decision {
            file("decision.json", text)?;
        }
        self.beside.contracts.write(root)
    }
}

struct Candidate {
    project: Project,
    plan: Plan,
    source: String,
    baseline: Option<String>,
    changed: Option<usize>,
}

fn revised(
    root: &Path,
    op: &str,
    review: &Path,
    rules: Option<&str>,
) -> Result<Candidate, Diagnostic> {
    let target = witness::target(root, op, review)?;
    let mut project = Project::load(root)?;
    if project.base() != target.base {
        return Err(Diagnostic::project(
            "W005",
            "The baseline changed during generation.",
        ));
    }
    let mut seen = BTreeSet::new();
    if target
        .names
        .iter()
        .any(|name| name.starts_with('_') || !seen.insert(name))
    {
        return Err(Diagnostic::project(
            "G902",
            "A reviewed edit requires distinct named inputs.",
        ));
    }
    let inputs = target
        .names
        .into_iter()
        .zip(target.types)
        .zip(target.values)
        .map(|((name, ty), values)| Input { name, ty, values })
        .collect();
    let mut plan = Plan {
        operation: op.into(),
        inputs,
        rows: target.rows,
        answers: target.answers,
        coverage: contract::Coverage::default(),
    };
    if let Some(text) = rules {
        plan.coverage = contract::check(&plan, text)?;
    }
    if target.changed > 0 {
        let app = operation::check(&project.manifest, false, &project.sources, &project.beside)?;
        app.corrections.apply_to(&mut project.sources);
        let edit = operation::select(&app, &project.sources, op)?;
        let body = emit::body(&plan, Some(&app.modules[edit.module]));
        operation::apply(
            &app,
            &project.manifest,
            false,
            &mut project.sources,
            &project.beside,
            &mut [(edit, body)],
        )?;
    }
    Ok(Candidate {
        project,
        plan,
        source: target.sha256,
        baseline: Some(target.base),
        changed: Some(target.changed),
    })
}

pub fn run(args: &Args) -> Result<(), Diagnostic> {
    if let (Some(root), Some(out)) = (&args.from, &args.output) {
        let parent = out
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let parent = parent.canonicalize().map_err(|_| invalid_file())?;
        if parent.starts_with(root.canonicalize()?) {
            return Err(Diagnostic::project(
                "G909",
                "Keep generated output outside the baseline project.",
            ));
        }
    }
    let rules = args.invariants.as_deref().map(read).transpose()?;
    let Candidate {
        project,
        mut plan,
        source,
        baseline,
        changed,
    } = if let (Some(root), Some(review)) = (&args.from, &args.expect) {
        revised(root, &args.input, review, rules.as_deref())?
    } else {
        let policy = read(Path::new(&args.input))?;
        let mut plan = contract::resolve(&policy, rules.as_deref())?;
        let project = Project::new(&plan);
        plan.operation = format!("main.{}", plan.operation);
        Candidate {
            project,
            plan,
            source: runtime::shape_id(&policy),
            baseline: None,
            changed: None,
        }
    };
    let artifact = project.base();
    if rules.is_none() {
        plan.coverage.first_gap = Some(plan.named(0));
    }
    let obligations = rules.as_deref().map(runtime::shape_id);
    let revision = runtime::shape_id(
        &json!([
            "finite-v1",
            plan.operation,
            baseline,
            source,
            obligations,
            artifact
        ])
        .to_string(),
    );
    if args.revision.as_ref().is_some_and(|pin| pin != &revision) {
        return Err(Diagnostic::project(
            "G910",
            "The reviewed revision does not match these inputs.",
        ));
    }
    if let Some(root) = &args.verify
        && Project::load(root)? != project
    {
        return Err(drift());
    }
    // Observe a private snapshot of the exact compared bytes. Never execute
    // an existing build or allow an edit between the comparison and compilation.
    let scratch = tempfile::tempdir()?;
    let dir = scratch.path().join("candidate");
    project.write(&dir)?;
    let (rows, answers) = witness::observe(&dir, &plan.operation)?;
    if rows != plan.rows || answers != plan.answers {
        let mut error =
            Diagnostic::project("G912", "Compiled decisions differ from the required table.");
        if let Some(i) = rows
            .iter()
            .zip(&answers)
            .zip(plan.rows.iter().zip(&plan.answers))
            .position(|(a, b)| a != b)
        {
            error.details = Some(Box::new(
                json!({"inputs":plan.rows[i],"actual_inputs":rows[i],"expected":plan.answers[i],"actual":answers[i]}),
            ));
        }
        return Err(error);
    }
    let phase = if let Some(root) = &args.output {
        project.write(root)?;
        if Project::load(root)? != project {
            return Err(drift());
        }
        "generated"
    } else if args.verify.is_some() {
        "verified"
    } else {
        "preview"
    };
    let mut report = json!({
        "ok":true, "phase":phase, "cases":rows.len(),"allowed":answers.iter().filter(|v| **v).count(),
        "changed":changed, "protected_cases":plan.coverage.covered
    });
    if !args.brief {
        report["operation"] = json!(plan.operation);
        report["revision"] = json!(revision);
        report["source_sha256"] = json!(source);
        report["invariants_sha256"] = json!(obligations);
        report["baseline_base"] = json!(baseline);
        report["artifact_base"] = json!(artifact);
        report["obligations"] = json!(plan.coverage.obligations);
        report["first_unprotected"] = json!(plan.coverage.first_gap);
        report["compiled"] = json!(true);
        report["unverified"] = json!(["product_approval", "callers", "deployed_behavior"]);
    }
    show::json(&report);
    Ok(())
}
