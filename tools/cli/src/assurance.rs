//! Point-in-time observations. Only allowlisted facts cross this boundary.
//! Never forward compiler output, project prose, identifiers or database errors.
use aiv_transition::show;
use crate::{Diagnostic, EXT, advice, compose, database, evidence, infra, project, runtime, terms};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

const SCHEMA: &str = "aiv.evidence.v1";
const REPORT_LIMIT: u64 = 64 * 1024;

#[derive(clap::Args)]
pub(crate) struct Args {
    #[arg(value_name = "PROJECT", conflicts_with = "verify")]
    path: Option<PathBuf>,
    /// Include engineering areas and remaining operator work.
    #[arg(long, value_parser = ["soc2"], conflicts_with = "verify")]
    profile: Option<String>,
    /// Also require a live catalog, history and (when guarded) active directory check.
    #[arg(long, value_name = "NAMESPACE", conflicts_with = "verify")]
    postgres: Option<String>,
    /// Reconcile local delivery and require no exhausted job. Needs the sender login.
    #[arg(long, requires = "postgres", conflicts_with = "verify")]
    inbox: bool,
    /// Dispatch selector for a transaction without an access contract.
    #[arg(long, requires = "inbox", value_name = "FIELD=TAG")]
    on: Option<String>,
    /// Stop before any live check if the Kit or project differs from this ticket base.
    #[arg(long, value_name = "BASE", conflicts_with = "verify")]
    require_base: Option<String>,
    /// Write a new private report file and emit its SHA-256 receipt on stdout.
    #[arg(long, value_name = "FILE", conflicts_with = "verify")]
    out: Option<PathBuf>,
    /// Check exact bytes against a trusted external pin without opening a project.
    #[arg(long, value_name = "FILE", requires = "sha256")]
    verify: Option<PathBuf>,
    #[arg(long, value_name = "PIN", requires = "verify")]
    sha256: Option<String>,
}

fn timestamp() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_millis()
        .try_into()
        .ok()
}

fn failed(d: Diagnostic) -> Value {
    json!({"status":"fail","code":d.code})
}

// Report only aggregate release observations. The compiler may allow a
// warning or a skipped check, but neither establishes a clean observation.
fn external(rows: &[Value]) -> Value {
    let policy = match rows.first().and_then(|row| row["policy"].as_str()) {
        Some(p @ ("strict" | "warn" | "skip")) if rows.iter().all(|row| row["policy"] == p) => p,
        _ => "unknown",
    };
    let count = |state: &str| rows.iter().filter(|row| row["status"] == state).count();
    let clear = count("clear");
    let skipped = count("skipped");
    let flagged = count("flagged");
    let unknown = rows.len() - clear - skipped - flagged;
    let findings = rows
        .iter()
        .any(|row| row["count"].as_u64().is_some_and(|n| n > 0) || row["retired"] == true);
    let status = if flagged > 0 || findings {
        "fail"
    } else if matches!(policy, "strict" | "warn")
        && clear == rows.len()
        && rows
            .iter()
            .all(|row| row["count"] == 0 && row["retired"] == false)
    {
        "pass"
    } else {
        "unverified"
    };
    json!({
        "scope":"hex_release_metadata", "status":status, "policy":policy, "packages":rows.len(),
        "clear":clear, "flagged":flagged, "unknown":unknown, "skipped":skipped
    })
}

// Only source bytes and their logical locations. Unlike a ticket, this stays
// comparable when the Kit or an adjacent declaration changes.
fn program_id(config: &str, sources: &crate::operation::Sources, inputs: &infra::Inputs) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(b"Aiv program inputs v1\0");
    let mut field = |s: &str| {
        hash.update((s.len() as u64).to_be_bytes());
        hash.update(s.as_bytes());
    };
    field(config);
    for (group, files) in [("src", sources), ("infra", inputs)] {
        for (name, text) in files {
            field(group);
            field(name);
            field(text);
        }
    }
    let bytes = hash.finalize();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn declarations(root: &Path, report: &mut Value) -> Option<String> {
    match evidence::declaration(root) {
        Ok(Some((spec, hash))) => {
            let findings = advice::finding_codes(&spec);
            report["controls"]["product"] = json!({
                "status":if findings.is_empty() {"pass"} else {"fail"},
                "mode":"strict", "findings":findings
            });
            Some(hash)
        }
        Ok(None) => {
            report["controls"]["product"] = json!({"status":"not_declared"});
            None
        }
        Err(d) => {
            report["controls"]["product"] = failed(d);
            None
        }
    }
}

fn storage(app: &project::Checked, bundle: &infra::Bundle) -> Value {
    // Both entity projections and named SQL visibility end up in the checked
    // tables. The entity form has no separate manifest storage declaration.
    if !bundle.tables.is_empty() {
        return json!({
            "status":"declared", "mode":"visible",
            "plaintext_fields":bundle.tables.values().map(|t| t.len()).sum::<usize>()
        });
    }
    match &app.storage {
        None => json!({"status":"not_declared"}),
        Some(database::Storage::Visible(columns)) => json!({
            "status":"declared", "mode":"visible",
            "plaintext_fields":columns.values().map(|s| s.split_ascii_whitespace().count()).sum::<usize>()
        }),
        Some(database::Storage::Transaction(_, read_only)) => json!({
            "status":"declared", "mode":"sealed", "cipher":database::CIPHER,
            "read_only":read_only, "guarded":app.guarded(),
            "plaintext_fields":app.gate.as_ref().map_or(0, |g| g.exposed.len())
        }),
    }
}

fn observe(args: &Args, root: &Path, report: &mut Value) -> Result<(), Diagnostic> {
    let product = declarations(root, report);
    let decision = evidence::decision(root);
    let valid_metadata = decision.is_ok() && report["controls"]["product"]["code"].is_null();
    let decision = match decision {
        Ok(value) => {
            report["controls"]["decision"] =
                json!({"status":if value.is_some() {"present"} else {"not_declared"}});
            value
        }
        Err(d) => {
            report["controls"]["decision"] = failed(d);
            None
        }
    };
    report["product_sha256"] = json!(product);
    report["decision_sha256"] = json!(decision);
    let config = project::config(root)?;
    let mut sources = project::load(root)?;
    let beside = project::Beside::read(root)?;
    let inputs = &beside.infra;
    report["inputs_sha256"] = json!(program_id(&config, &sources, inputs));
    if valid_metadata {
        let base = compose::input_base(
            EXT,
            &config,
            product.as_deref(),
            decision.as_deref(),
            inputs,
            &sources,
        );
        if let Some(expected) = &args.require_base {
            report["controls"]["baseline"] = if *expected == base {
                json!({"status":"pass"})
            } else {
                json!({"status":"fail","code":"V003"})
            };
        }
        report["base"] = json!(base);
    }
    let app = project::check_config(&config, &mut sources, &beside)?;
    let bundle = &app.bundle;
    let controls = &mut report["controls"];
    controls["compiler"] = json!({
        "status":"pass","modules":app.policies.len(),"transitions":app.transitions.len(),
        "infrastructure_files":inputs.len(),
    });
    app.replies.report(&app, &mut controls["compiler"]);
    if !app.external.is_empty() {
        controls["external"] = external(&app.external);
    }
    controls["storage"] = storage(&app, bundle);
    if app.service() {
        let one = app.web.iter().filter_map(|web| web.report["queries"].as_object()).map(|own| own.len());
        let kinds = app.kinds.iter().filter_map(|kind| kind.served.as_ref()).map(|web| web.post.len());
        controls["compiler"]["web"] = json!({
            "guarded": true,
            "queries":one.chain(kinds).sum::<usize>(),
            "contract_sha256":crate::runtime::shape_id(&crate::web::document(&app)?.to_string())
        });
    }
    #[cfg(not(feature = "server"))]
    if args.postgres.is_some() {
        return Err(crate::server_required());
    }
    #[cfg(feature = "server")]
    if let Some(namespace) = &args.postgres {
        if !valid_metadata || controls["baseline"]["status"] == "fail" {
            return Ok(());
        }
        if !bundle.files.is_empty() {
            controls["postgres"] = json!({"status":"fail","code":"P401"});
            return Ok(());
        }
        if let Err(d) = crate::root_key::given(&[root], true) {
            controls["postgres"] = failed(d);
            return Ok(());
        }
        let target = database::Target {
            path: root.into(),
            postgres: namespace.clone(),
        };
        let guarded = app.guarded();
        controls["postgres"] = if !app.shards().is_empty() {
            match target.observe_cluster(&app, true, true) {
                Ok(report) => {
                    let mut observation = json!({
                        "status":"pass","primary_count":app.shards().len(),
                        "history_rows":report["history_rows"],
                        "active_directory_match":true,
                    });
                    if let Some(owners) = report.get("ownership") {
                        observation["ownership"] = owners.clone();
                    }
                    observation
                }
                Err(d) => failed(d),
            }
        } else {
            match target.observe(&app, true, guarded, None) {
                Ok(obs) => json!({
                    "status":"pass", "history_rows":obs.history_rows,
                    "grant_epoch":obs.grants.map(|(epoch, _)| epoch),
                    "active_directory_match":guarded.then_some(true),
                }),
                Err(d) => failed(d),
            }
        };
        if args.inbox && controls["postgres"]["status"] == "pass" {
            controls["inbox"] = match crate::dispatch::observe(&app, target, args.on.clone()) {
                Ok(observed) => {
                    let mut counts = json!({"status":"pass"});
                    for name in [
                        "scanned",
                        "matched",
                        "backlog",
                        "pending",
                        "active",
                        "expired",
                        "sent",
                        "cancelled",
                        "dead",
                        "retries",
                    ] {
                        let Some(count) = observed[name].as_u64() else {
                            controls["inbox"] = json!({"status":"fail","code":"Q502"});
                            return Ok(());
                        };
                        counts[name] = json!(count);
                    }
                    // Only a queue for an external call reports outcomes.
                    for name in ["sending", "refused", "unknown", "escalated"] {
                        if let Some(count) = observed[name].as_u64() {
                            counts[name] = json!(count);
                        }
                    }
                    if counts["dead"] != 0 || counts["escalated"].as_u64().is_some_and(|n| n > 0) {
                        counts["status"] = json!("fail");
                        counts["code"] = json!("Q503");
                    }
                    counts
                }
                Err(d) => failed(d),
            };
        }
    }
    Ok(())
}

fn collect(args: &Args) -> Value {
    let root = args.path.as_deref().unwrap_or_else(|| Path::new("."));
    let pending = |requested: bool| {
        if requested {
            "blocked"
        } else {
            "not_requested"
        }
    };
    let mut report = json!({
        "schema":SCHEMA, "scope":"point_in_time", "started_unix_ms":timestamp(),
        "kit":{"version":env!("CARGO_PKG_VERSION"),"sources_sha256":env!("AIV_KIT_SOURCES")},
        "assurance":{"approval":"unverified", "deployed_behavior":"unverified",
            "period_coverage":"unverified", "target_identity":"unverified"},
        "controls":{
            "compiler":{"status":"blocked"}, "storage":{"status":"blocked"},
            "baseline":{"status":pending(args.require_base.is_some())},
            "postgres":{"status":pending(args.postgres.is_some())},
            "inbox":{"status":pending(args.inbox)}
        }
    });
    if args.profile.is_some() {
        report["profile"] = json!({
            "name":"soc2","purpose":"operator_review_only",
            "areas":{
                "security":{"evidence":["compiler","baseline","postgres"],"review":"Access reviews, changes and incident response"},
                "confidentiality":{"evidence":["storage","postgres"],"review":"Approved disclosures, retention and key custody"},
                "processing_integrity":{"evidence":["product","postgres","inbox"],"review":"Independent outcomes and reconciliation"},
                "availability":{"evidence":[],"review":"Restore drills, service objectives and outage records"},
                "privacy":{"evidence":["product","storage"],"review":"Purpose, consent, deletion and actual data flows"}
            }
        });
    }
    if let Err(d) = observe(args, root, &mut report) {
        report["controls"]["compiler"] = failed(d);
    }
    if args.profile.is_some() && report["controls"].get("external").is_some() {
        report["profile"]["areas"]["security"]["evidence"] =
            json!(["compiler", "external", "baseline", "postgres"]);
    }
    report["finished_unix_ms"] = json!(timestamp());
    report["ok"] = json!(passed(&report["controls"]));
    report
}

fn passed(controls: &Value) -> bool {
    let status = |key: &str| controls[key]["status"].as_str();
    status("compiler") == Some("pass")
        && (controls.get("external").is_none() || status("external") == Some("pass"))
        && matches!(status("storage"), Some("declared" | "not_declared"))
        && matches!(status("decision"), Some("present" | "not_declared"))
        && matches!(status("product"), Some("pass" | "not_declared"))
        && matches!(status("baseline"), Some("pass" | "not_requested"))
        && matches!(status("postgres"), Some("pass" | "not_requested"))
        && matches!(status("inbox"), Some("pass" | "not_requested"))
}

/// The folders of a project that a build reads.
const INPUTS: [&str; 4] = ["src", "infra", "contracts", "samples"];

fn save(root: &Path, path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    // A report must not create an input to the next build, even via a parent alias.
    let dir = dir.canonicalize()?;
    if let Ok(project) = root.canonicalize() {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if (dir == project
            && matches!(
                name.as_str(),
                "aiv.toml" | "product.toml" | "decision.json"
            ) || dir == project && INPUTS.contains(&name.as_str()))
            || INPUTS.iter().any(|d| {
                project
                    .join(d)
                    .canonicalize()
                    .is_ok_and(|p| dir.starts_with(p))
            })
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
    }
    let mut file = tempfile::NamedTempFile::new_in(&dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(dir.join(path.file_name().ok_or(io::ErrorKind::InvalidInput)?))?;
    Ok(())
}

// The trusted pin is supplied out of band. This checks retention only and
// never upgrades a failed observation or re-executes its checks.
fn verify(path: &Path, pin: &str) -> Option<Value> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > REPORT_LIMIT {
        return None;
    }
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(REPORT_LIMIT + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > REPORT_LIMIT || runtime::shape_id(&text) != pin {
        return None;
    }
    let report: Value = serde_json::from_str(&text).ok()?;
    if report["schema"] != SCHEMA || !report["controls"].is_object() {
        return None;
    }
    let ok = report["ok"].as_bool()?;
    if ok != passed(&report["controls"]) {
        return None;
    }
    Some(json!({"ok":ok,"integrity":"match","scope":"retained_bytes"}))
}

fn output(args: &Args) -> Value {
    if let Some(file) = &args.verify {
        return verify(file, args.sha256.as_deref().unwrap_or_default())
            .unwrap_or_else(|| json!({"ok":false,"integrity":"unverified","code":"V002"}));
    }
    let root = args.path.as_deref().unwrap_or_else(|| Path::new("."));
    if let Err(d) = terms::project(root, true) {
        return json!({"ok":false,"code":d.code,"message":d.message});
    }
    let report = collect(args);
    let Some(file) = &args.out else { return report };
    let text = format!("{report}\n");
    if save(root, file, text.as_bytes()).is_err() {
        return json!({"ok":false,"code":"V001"});
    }
    json!({"ok":report["ok"],"schema":SCHEMA,"sha256":runtime::shape_id(&text)})
}

pub(crate) fn run(args: &Args) -> ExitCode {
    let result = output(args);
    show::json(&result);
    show::ended(result["ok"] == true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_evidence_distinguishes_findings_from_missing_observations() {
        let clear = json!({"policy":"warn","status":"clear","count":0,"retired":false});
        let mut row = clear.clone();
        let status = |r: &Value| external(&[clear.clone(), r.clone()])["status"].clone();
        assert_eq!(status(&row), "pass");
        row["status"] = json!("unknown");
        row["count"] = Value::Null;
        assert_eq!(status(&row), "unverified");
        row["retired"] = json!(true);
        assert_eq!(status(&row), "fail");
        row["status"] = json!("flagged");
        row["retired"] = json!(false);
        row["count"] = json!(1);
        assert_eq!(status(&row), "fail");
        row["advisories"] = json!(["private_advisory_canary"]);
        assert!(
            !external(&[row])
                .to_string()
                .contains("private_advisory_canary")
        );
    }
}
