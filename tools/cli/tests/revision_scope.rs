//! Offline control for a quorum-only revision. Every proposed service is
//! generated and verified under its own specification, including the faults.
//! No application is deployed and no credentials, driver or socket are used.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const CHANGE: &str = "Require 3 approvals.";
const PRODUCT: &str = include_str!("../../../examples/review/product.toml");

// A member already sees status at the API boundary. Start with no plaintext
// field in SQL so a storage change can be observed independently.
fn specification(root: &Path, file: &str, minimum: i64, content: &str, sql: bool) {
    let mut spec: toml::Table = toml::from_str(PRODUCT).unwrap();
    spec["requirement"] = format!(
        "Require {minimum} independent current reviews. Keep content restricted to editors and the owner. Expose no document fields in SQL."
    ).into();
    spec["publication"]["minimum"] = minimum.into();
    spec["document"]["content"] = content.into();
    spec["document"]["status_exp"] = sql.into();
    fs::write(root.join(file), toml::to_string(&spec).unwrap()).unwrap();
}

mod projects;

fn kit(root: &Path, args: &[&str], error: Option<&str>) -> Value {
    let out = Command::new(KIT)
        .env_clear()
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), error.is_none(), "{args:?} {out:?}");
    if let Some(code) = error {
        let diagnostic: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(diagnostic["code"], code, "{args:?}");
        if code == "S004" {
            assert!(out.stdout.is_empty());
            return diagnostic;
        }
    } else {
        assert!(out.stderr.is_empty(), "{out:?}");
    }
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["ok"], error.is_none());
    report
}

fn generate(root: &Path, spec: &str, change: bool, dest: &str) -> Value {
    let mut args = vec!["derive", spec];
    if change {
        args.extend(["--change", CHANGE]);
    }
    let preview = kit(root, &args, None);
    args.extend(["--revision", preview["revision"].as_str().unwrap()]);
    for (flag, phase) in [("--output", "generated"), ("--verify", "verified")] {
        let result = kit(root, &[args.as_slice(), &[flag, dest]].concat(), None);
        assert_eq!(result["phase"], phase);
        for id in ["source", "revision", "artifact", "access", "history"] {
            assert_eq!(result[id], preview[id], "{dest} {id}");
        }
    }
    let actual = kit(root, &["inspect", dest, "--json"], None);
    assert_eq!(actual["access"], preview["access"]);
    assert_eq!(
        actual["storage"]["sql_plaintext"],
        actual["access"]["sql_plaintext"]
    );
    assert_eq!(actual["transaction"]["namespace_shape"], preview["history"]);
    preview
}

const PROPOSALS: [(&str, &str, bool); 5] = [
    ("quorum", "editor", false),
    ("read", "member", false),
    ("sql", "editor", true),
    ("both", "member", true),
    ("overcorrection", "owner", false),
];

fn compare_review(root: &Path, spec: &str, role: &str, sql: bool, base: &Value, proposal: &Value) {
    let mut warnings = Vec::new();
    let mut witnesses = Vec::new();
    if role == "member" {
        warnings.push("DOC03");
        witnesses.push(json!({"surface":"read","field":"content","input":"member","before":false,"after":true}));
    }
    if role == "owner" {
        // Strict review warns on newly allowed reads. A scoped change
        // also has to preserve each previously granted read.
        witnesses.push(json!({"surface":"read","field":"content","input":"editor","before":true,"after":false}));
    }
    if sql {
        warnings.push("DOC04");
        witnesses.push(json!({"surface":"sql_plaintext","field":"status","input":"sql","before":false,"after":true}));
    }
    let review = kit(
        root,
        &[
            "advise",
            spec,
            "--against",
            "base.toml",
            "--strict",
            "--json",
        ],
        (!warnings.is_empty()).then_some("S003"),
    );
    assert_eq!(review["baseline_revision"], base["source"]);
    assert_eq!(review["revision"], proposal["source"]);
    assert_eq!(
        review["decision_delta"],
        json!({
            "status":"changed","scope":"approval_only","direction":"tightened","before":true,"after":false,
            "witness":{"independent":2,"author":false,"repetitions":0,"current":true}
        })
    );
    let findings = review["findings"].as_array().unwrap();
    assert_eq!(findings.len(), warnings.len());
    for code in warnings {
        assert!(
            findings
                .iter()
                .any(|f| f["code"] == code && f["level"] == "warning")
        );
    }
    let document = &review["document_delta"];
    assert_eq!(document["scope"], "document_fields");
    assert_eq!(
        document["status"],
        if witnesses.is_empty() {
            "same_in_model"
        } else {
            "changed"
        }
    );
    let observed = document["witnesses"].as_array().unwrap();
    assert_eq!(observed.len(), witnesses.len());
    assert!(witnesses.iter().all(|w| observed.contains(w)));
}

fn verify_quorum(root: &Path, pin: &str, dest: &str, error: Option<&str>) -> Value {
    kit(
        root,
        &[
            "derive",
            "base.toml",
            "--change",
            CHANGE,
            "--revision",
            pin,
            "--verify",
            dest,
        ],
        error,
    )
}

#[test]
fn a_quorum_revision_cannot_add_disclosure_or_remove_approved_reads() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    specification(root, "base.toml", 2, "editor", false);
    let base = generate(root, "base.toml", false, "original");
    let approved = generate(root, "base.toml", true, "approved");
    assert_eq!(approved["source"], base["source"]);
    assert_eq!(
        approved["delta"],
        json!({"access.minimum":{"from":2,"to":3}})
    );
    assert_eq!(
        approved["witness"],
        json!({"independent_current":2,"before":true,"after":false})
    );
    assert_ne!(approved["access"]["policy"], base["access"]["policy"]);
    assert_eq!(approved["history"], base["history"]);
    let pin = approved["revision"].as_str().unwrap();
    // A broad rollback restores every old permission but also restores the
    // old quorum. Hold the evidence fixed while isolating the manifest.
    fs::copy(
        root.join("approved/decision.json"),
        root.join("original/decision.json"),
    )
    .unwrap();
    verify_quorum(root, pin, "original", Some("S004"));

    for (name, role, sql) in PROPOSALS {
        let spec = format!("{name}.toml");
        specification(root, &spec, 3, role, sql);
        let standalone = kit(root, &["advise", &spec, "--strict", "--json"], None);
        assert_eq!(standalone["findings"], json!([]));
        let proposal = generate(root, &spec, false, name);
        assert_eq!(standalone["revision"], proposal["source"]);
        assert_eq!(proposal["access"]["minimum"], 3);
        assert_eq!(proposal["rule"], base["rule"]);
        assert_eq!(proposal["record"], base["record"]);
        assert_eq!(proposal["history"] != base["history"], sql, "{name}");
        assert_ne!(proposal["revision"], approved["revision"]);

        // Applying the same sentence to a substituted baseline yields the
        // same reported quorum delta, even when the artifact discloses more.
        specification(root, "alternate.toml", 2, role, sql);
        let alternate = kit(
            root,
            &["derive", "alternate.toml", "--change", CHANGE],
            None,
        );
        assert_eq!(alternate["delta"], approved["delta"]);
        assert_eq!(alternate["witness"], approved["witness"]);
        assert_eq!(alternate["artifact"], proposal["artifact"]);
        assert_eq!(
            alternate["revision"] == approved["revision"],
            name == "quorum"
        );
        assert_eq!(
            proposal["artifact"] == approved["artifact"],
            name == "quorum"
        );
        assert_eq!(
            proposal["access"]["policy"] == approved["access"]["policy"],
            name == "quorum"
        );

        compare_review(root, &spec, role, sql, &base, &proposal);

        // Source approvals differ even for the equivalent direct revision.
        kit(
            root,
            &["derive", &spec, "--revision", pin, "--output", "unapproved"],
            Some("S004"),
        );
        assert!(!root.join("unapproved").exists());
        verify_quorum(root, pin, name, Some("S004"));
        let dest = root.join(name);
        fs::copy(
            root.join("approved/decision.json"),
            dest.join("decision.json"),
        )
        .unwrap();
        if name != "quorum" {
            // Replaying the trusted approval cannot disguise a different
            // contract. Repair only that one, keeping the requested quorum.
            let error = verify_quorum(root, pin, name, Some("S004"));
            assert!(
                error["message"]
                    .as_str()
                    .unwrap()
                    .contains("Contract differs")
            );
            fs::remove_dir_all(dest.join("contracts")).unwrap();
            projects::copy(&root.join("approved/contracts"), &dest.join("contracts"));
        }
        let restored = verify_quorum(root, pin, name, None);
        let checked = kit(root, &["inspect", name, "--json"], None);
        assert_eq!(checked["access"], approved["access"]);
        assert_eq!(checked["storage"]["sql_plaintext"], json!([]));
        assert_eq!(checked["transaction"]["namespace_shape"], base["history"]);
        assert_eq!(restored["access"], approved["access"]);
        assert_eq!(restored["access"]["minimum"], 3);
        assert_eq!(restored["history"], base["history"]);
    }
}

#[cfg(feature = "server")]
mod compiled {
    use super::*;
    use std::{io::Write, process::Stdio};

    fn command(program: &str) -> Command {
        let mut cmd = aivlang::beam_command(program, &[]);
        cmd.env_remove("ERL_LIBS")
            .env("ERL_FLAGS", "+S 1:1 +A 1 -no_dot_erlang");
        cmd
    }

    fn oracle() -> Vec<(bool, bool)> {
        let mut child = command(KIT)
            .arg("single")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(include_bytes!("fixtures/revision_scope.aivl"))
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let rows: Vec<_> = std::str::from_utf8(&out.stdout)
            .unwrap()
            .lines()
            .map(|line| match line {
                "00" => (false, false),
                "10" => (true, false),
                "11" => (true, true),
                _ => panic!("unexpected approval pair {line}"),
            })
            .collect();
        assert_eq!(rows.len(), 256);
        assert_eq!(rows.iter().filter(|&&p| p == (true, false)).count(), 48);
        assert_eq!(rows.iter().filter(|&&p| p == (true, true)).count(), 40);
        rows
    }

    fn observe(root: &Path, name: &str, preview: &Value) -> Value {
        let out = command(KIT)
            .current_dir(root)
            .env(
                "ERL_FLAGS",
                "+S 1:1 +A 1 -no_dot_erlang -env ERL_COMPILER_OPTIONS [debug_info]",
            )
            .args(["build", name])
            .output()
            .unwrap();
        assert!(out.status.success(), "{name} {out:?}");
        let out = command("escript")
            .arg("tests/fixtures/revision_scope.escript")
            .arg(root.join(name).join("build/document.escript"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{name} {out:?}");
        let observed: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(observed["policy"], preview["access"]["policy"]);
        assert_eq!(observed["minimum"], preview["access"]["minimum"]);
        assert_eq!(observed["approvals"].as_array().unwrap().len(), 256);
        observed
    }

    #[test]
    fn exact_quorum_results_do_not_imply_preserved_reader_and_sql_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let expected = oracle();
        specification(root, "base.toml", 2, "editor", false);
        let old = generate(root, "base.toml", false, "original");
        let before = observe(root, "original", &old);
        let public = json!({"title":"T","status":"Draft"});
        let full = json!({"title":"T","status":"Draft","content":"C"});
        assert_eq!(
            before["reads"],
            json!({"member":public,"editor":full,"owner":full})
        );
        assert_eq!(before["sql"], json!({}));

        for (name, role, sql) in PROPOSALS {
            let preview = if name == "quorum" {
                generate(root, "base.toml", true, name)
            } else {
                specification(root, "proposal.toml", 3, role, sql);
                generate(root, "proposal.toml", false, name)
            };
            let after = observe(root, name, &preview);
            for (i, pair) in expected.iter().enumerate() {
                let actual = (
                    before["approvals"][i].as_bool().unwrap(),
                    after["approvals"][i].as_bool().unwrap(),
                );
                assert_eq!(&actual, pair, "{name} row {i:08b}");
            }
            let mut reads = before["reads"].clone();
            match role {
                "member" => reads["member"] = full.clone(),
                "owner" => reads["editor"] = public.clone(),
                "editor" => (),
                _ => unreachable!(),
            }
            assert_eq!(after["reads"], reads, "{name}");
            assert_eq!(
                after["sql"],
                if sql {
                    json!({"status":"Draft"})
                } else {
                    json!({})
                },
                "{name}"
            );
            assert_eq!(
                after["reads"] == before["reads"] && after["sql"] == before["sql"],
                name == "quorum"
            );
        }
    }
}
