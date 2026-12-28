//! A one-off, two-voter administrative program. No service binary contains
//! the other application, its key reference or the repartition entry point.
use aiv_transition::show::{self, Message};
use crate::{
    Diagnostic, backend, database, db_policy,
    project::{self, Checked},
    runtime,
};
use erlang_generation::ErlangModuleName;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
};

#[derive(clap::Args)]
pub(crate) struct Args {
    /// Checked project using one related aggregate per key.
    aggregate: PathBuf,
    /// Checked project with the same model partitioned into documents.
    documents: PathBuf,
    /// Existing aggregate namespace on AIV_ADMIN_DATABASE_URL.
    #[arg(long)]
    postgres: String,
    /// Fresh document namespace, or the original copy for rollback.
    #[arg(long)]
    into: String,
    /// Current disabled grant epoch in the aggregate namespace.
    #[arg(long, value_parser = clap::value_parser!(i64).range(0..i64::MAX))]
    expect: i64,
    /// Verify the untouched copy and fence it before resuming the aggregate.
    #[arg(long, requires = "expect_documents")]
    rollback: bool,
    /// Current disabled grant epoch in the document namespace.
    #[arg(long, requires = "rollback", value_parser = clap::value_parser!(i64).range(0..i64::MAX))]
    expect_documents: Option<i64>,
}

fn invalid(message: impl Into<Message>) -> Diagnostic {
    Diagnostic::project("P426", message)
}

fn checked(path: &Path) -> Result<(Checked, String), Diagnostic> {
    if !crate::infra::inputs(path)?.is_empty() {
        return Err(invalid(
            "Keep each web project isolated from separate infrastructure plans.",
        ));
    }
    let mut sources = project::load(path)?;
    let app = project::check(path, &mut sources)?;
    // It carries the records from the forms of one project to those of the other.
    app.contracts.granted()?;
    let pin = runtime::shape_id(&serde_json::to_string(&(&app.manifest_hash, &sources)).unwrap());
    Ok((app, pin))
}

// Reducing or expanding permissions is a separate operator decision.
// The only new fields in the collection definitions describe ownership.
fn layout(app: &Checked, documents: bool) -> Result<Value, Diagnostic> {
    if let (Some(web), Some(gate)) = (&app.web, &app.gate)
        && gate.documents == documents
        && gate.related.is_some()
        && gate.owned.is_none()
        && app.shards().is_empty()
        && app.external.is_empty()
    {
        let mut collections = web.report["collections"].clone();
        for collection in collections.as_object_mut().unwrap().values_mut() {
            collection.as_object_mut().unwrap().remove("within");
        }
        Ok(serde_json::json!([
            gate.report()["read"],
            collections,
            app.vote_shape
        ]))
    } else {
        Err(invalid(
            "Use an unsharded related service followed by a document service, both with per-project grants.",
        ))
    }
}

// Use the backend's module mapper, never a substitution over generated
// Erlang. The two Aiv entries may have identical module and function names.
fn old_name(name: &str) -> String {
    backend::beam_name(name).replacen("aivapp@@", "aivold@@", 1)
}

fn compile_old(app: &Checked, dir: &Path) -> Result<(), Diagnostic> {
    let mut files = Vec::new();
    for (name, module) in &app.modules {
        let file = format!("{}.erl", old_name(name));
        let own = |name: &str| ErlangModuleName::new(&old_name(name));
        let (code, _) = backend::generate_as(module, &app.effects, false, own);
        fs::write(dir.join(&file), code)?;
        files.push(file);
    }
    // The target's regular packager links builtins used by either voter.
    for (name, module) in &app.builtins {
        fs::write(
            dir.join(format!("{}.erl", backend::beam_name(name))),
            backend::generate(module, &app.effects),
        )?;
    }
    runtime::compile_erlang(app, dir, &files)
}

impl Args {
    pub(crate) fn run(&self) -> Result<(), Diagnostic> {
        let (old, old_pin) = checked(&self.aggregate)?;
        let (new, new_pin) = checked(&self.documents)?;
        if layout(&old, false)? != layout(&new, true)? {
            return Err(invalid(
                "Keep the exact record type, references, limits and field and collection roles across layouts.",
            ));
        }
        let (source, role) = database::contract(&old)?;
        let (target, new_role) = database::contract(&new)?;
        if role == new_role {
            return Err(invalid(
                "Provision a distinct restricted PostgreSQL login for the document namespace.",
            ));
        }
        let policy = db_policy::guard(&self.postgres, role, false, false, true, false, false).map_err(invalid)?;
        db_policy::guard(&self.into, new_role, false, false, true, false, false).map_err(invalid)?;
        if self.postgres == self.into {
            return Err(invalid("Use two distinct PostgreSQL namespaces."));
        }
        let stage = tempfile::tempdir()?;
        compile_old(&old, stage.path())?;
        let entry = old_name(&old.entry);
        let vote = if old.gate.as_ref().unwrap().unary {
            format!(
                r#"rp_old_vote(_,Next,_) -> case '{entry}':main(Next) of true -> commit; false -> {{reject,<<"invalid">>}} end."#
            )
        } else {
            format!("rp_old_vote(Key,Next,Prior) -> '{entry}':main(Key,Next,Prior).")
        };
        let admin = format!(
            r#"{vote}
rp_source() -> <<"{}">>.
rp_storage() -> {{<<"{}">>, <<"{}">>, "{}", <<"{role}">>}}.
rp_shape() -> <<"{}">>.
rp_contract() -> <<"{}">>.
rp_policy() -> <<{}/utf8>>.
rp_pin() -> <<"{old_pin}{new_pin}">>.
{}"#,
            self.postgres,
            source.cipher,
            source.key_id,
            source.key_env,
            runtime::storage_shape(&old),
            runtime::contract_shape(&old),
            serde_json::to_string(&policy).unwrap(),
            aiv_server::REPARTITION,
        );
        let program = runtime::compile_with_admin(&new, stage.path(), &admin)?;
        let failed = || {
            invalid(
                "Repartition unconfirmed. Audit both namespaces before retrying. Check both keys and the deployment login.",
            )
        };
        let out =
            runtime::service_command(&[&source.key_env, &target.key_env, "AIV_ADMIN_DATABASE_URL"])
                .arg(program)
                .args([
                    "--repartition",
                    &self.into,
                    &self.expect.to_string(),
                    if self.rollback { "rollback" } else { "split" },
                    &self.expect_documents.unwrap_or(0).to_string(),
                ])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .map_err(|_| failed())?;
        if !out.status.success() {
            return Err(database::stopped(out.status, failed));
        }
        let result: Value = serde_json::from_slice(&out.stdout).map_err(|_| failed())?;
        if result["ok"] != true {
            return Err(match result["phase"].as_str() {
                Some("source") => {
                    invalid("Check the aggregate policy, key, disabled grants and expected epoch.")
                }
                Some("target") => invalid(
                    "Use a fresh namespace for the split. For rollback check the document policy, key, disabled grants and expected epoch.",
                ),
                Some("history") => invalid(
                    "Aggregate history, references or application vote failed verification.",
                ),
                Some("copy") => invalid(
                    "Document partition, vote or exact copy check failed. Rollback requires the original projects and no later writes.",
                ),
                _ => failed(),
            });
        }
        show::json(&result);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_projects_must_be_deployable_before_opening_a_database() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path();
        fs::create_dir(root.join("src")).unwrap();
        for module in ["domain.aivl", "project.aivl"] {
            fs::copy(
                Path::new("../../examples/documents/src").join(module),
                root.join("src").join(module),
            )
            .unwrap();
        }
        let documents = Path::new("../../examples/documents");
        let forms = aiv_transition::form::lower::Forms::read(documents).unwrap();
        crate::contract::plant(root, &forms).unwrap();
        let config = fs::read_to_string(documents.join("aiv.toml")).unwrap();
        fs::write(
            root.join("aiv.toml"),
            config.replace("aiv_documents", "aiv_narrative"),
        )
        .unwrap();
        let command = Args {
            aggregate: "../../examples/narrative".into(),
            documents: root.into(),
            postgres: "old".into(),
            into: "new".into(),
            expect: 0,
            rollback: false,
            expect_documents: None,
        };
        assert!(
            command
                .run()
                .unwrap_err()
                .message
                .contains("distinct restricted")
        );
        fs::write(root.join("aiv.toml"), config).unwrap();
        fs::create_dir(root.join("infra")).unwrap();
        fs::write(root.join("infra/storage.toml"), "").unwrap();
        assert!(
            command
                .run()
                .unwrap_err()
                .message
                .contains("infrastructure")
        );
        assert!(checked(root).is_err());
    }

    /// Everything up to the connection. The packager links the programs of both projects.
    #[test]
    fn the_program_builds_without_a_database() {
        let command = Args {
            aggregate: "../../examples/narrative".into(),
            documents: "../../examples/documents".into(),
            postgres: "aiv_no_source".into(),
            into: "aiv_no_target".into(),
            expect: 0,
            rollback: false,
            expect_documents: None,
        };
        let error = command.run().unwrap_err();
        assert!(
            error.message.contains("Repartition unconfirmed"),
            "{} {}",
            error.code,
            error.message
        );
    }

    #[test]
    fn only_partitioning_may_change_the_record_contract() {
        let (old, _) = checked(Path::new("../../examples/narrative")).unwrap();
        let docs = Path::new("../../examples/documents");
        let (new, _) = checked(docs).unwrap();
        let original = layout(&old, false).unwrap();
        assert_eq!(original, layout(&new, true).unwrap());
        assert!(layout(&new, false).is_err());
        assert!(layout(&old, true).is_err());
        let config = project::config(docs).unwrap();
        let check = |config: String| {
            let mut sources = project::load(docs).unwrap();
            project::check_config(&config, &mut sources, &Default::default()).unwrap()
        };
        for changed in [
            config.replace("limit = 64", "limit = 63"),
            config.replace("speaker = \"sheets\"", "speaker = \"flows\""),
            config.replace("write = \"editor\"", "write = \"owner\""),
            config.replace("title = \"member\"", "title = \"editor\""),
        ] {
            assert_ne!(original, layout(&check(changed), true).unwrap());
        }
        let sharded = check(config.replace("[postgres]", "[postgres]\nshards = ['east', 'west']"));
        assert!(layout(&sharded, true).is_err());
    }
}
