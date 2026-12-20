//! Compare structured decisions before any application code or credentials exist.
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, process::Command};
use toml::Table;

const PRIVATE: &str = "private_requirement_for_the_reviewer";

fn profile() -> Table {
    let mut spec: Table =
        toml::from_str(include_str!("../../../examples/review/product.toml")).unwrap();
    spec["requirement"] = PRIVATE.into();
    // Vary read access independently from the SQL projection.
    spec["document"]["status_exp"] = false.into();
    spec
}

fn compare(old: &Table, new: &Table, warnings: &[&str]) -> Value {
    let dir = tempfile::tempdir().unwrap();
    for (name, spec) in [("old.toml", old), ("new.toml", new)] {
        fs::write(dir.path().join(name), toml::to_string(spec).unwrap()).unwrap();
    }
    let review = |strict: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
        cmd.current_dir(dir.path()).env_clear().args([
            "advise",
            "new.toml",
            "--against",
            "old.toml",
            "--json",
        ]);
        if strict {
            cmd.arg("--strict");
        }
        let out = cmd.output().unwrap();
        for stream in [&out.stdout, &out.stderr] {
            assert!(!String::from_utf8_lossy(stream).contains(PRIVATE));
        }
        let blocked = strict && !warnings.is_empty();
        assert_eq!(out.status.success(), !blocked, "{out:?}");
        if blocked {
            let err: Value = serde_json::from_slice(&out.stderr).unwrap();
            assert_eq!(err["code"], "S003");
        } else {
            assert!(out.stderr.is_empty(), "{out:?}");
        }
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["ok"], !blocked);
        let findings = report["findings"].as_array().unwrap();
        assert_eq!(findings.len(), warnings.len(), "{report}");
        let observed: BTreeSet<_> = findings
            .iter()
            .map(|r| {
                assert_eq!(r["level"], "warning");
                r["code"].as_str().unwrap()
            })
            .collect();
        assert_eq!(observed, warnings.iter().copied().collect(), "{report}");
        report
    };
    let normal = review(false);
    let strict = review(true);
    for key in [
        "document_delta",
        "decision_delta",
        "email_delta",
        "removed_sections",
        "findings",
    ] {
        assert_eq!(normal[key], strict[key], "{key}");
    }
    normal
}

#[test]
fn retaining_a_claim_and_changing_its_purpose_need_separate_review() {
    let contact = profile();
    let mut minimal = contact.clone();
    minimal["identity"]["email"] = "omit".into();
    minimal["identity"]["purpose"] = "none".into();
    let mut recovery = contact.clone();
    recovery["identity"]["purpose"] = "recovery".into();
    let report = compare(&minimal, &contact, &["ID13"]);
    assert_eq!(
        report["email_delta"],
        json!({
            "scope":"email_retention_and_purpose","status":"changed",
            "before":{"email":"omit","purpose":"none"},
            "after":{"email":"encrypted","purpose":"contact"}
        })
    );
    let changed = compare(&contact, &recovery, &["ID14"]);
    assert_eq!(changed["email_delta"]["after"]["purpose"], "recovery");
    assert_eq!(changed["decision_delta"]["status"], "same_in_model");
    let reduced = compare(&recovery, &minimal, &[]);
    assert_eq!(reduced["email_delta"]["after"]["email"], "omit");
    assert_eq!(
        compare(&minimal, &minimal, &[])["email_delta"]["status"],
        "same_in_model"
    );
}

#[test]
fn a_lower_approval_threshold_requires_review_even_when_both_profiles_are_valid() {
    let two = profile();
    let mut one = two.clone();
    one["publication"]["minimum"] = 1.into();
    let relaxed = compare(&two, &one, &["PUB07"]);
    let tightened = compare(&one, &two, &[]);
    for (report, direction, after) in [
        (&relaxed, "relaxed", true),
        (&tightened, "tightened", false),
    ] {
        let diff = &report["decision_delta"];
        assert_eq!(diff["direction"], direction);
        assert_eq!(diff["after"], after);
        assert_eq!(diff["witness"]["independent"], 1);
        assert!(diff.get("opposite").is_none());
    }
}

#[test]
fn a_higher_threshold_can_still_permit_previously_denied_drafts() {
    let mut previous = profile();
    let mut current = previous.clone();
    previous["publication"]["minimum"] = 1.into();
    current["publication"]["current"] = false.into();
    // The standalone check rejects a stale vote. Comparison must retain
    // the witness in each direction even when review has already failed.
    let dir = tempfile::tempdir().unwrap();
    for (name, spec) in [("old.toml", previous), ("new.toml", current)] {
        fs::write(dir.path().join(name), toml::to_string(&spec).unwrap()).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .env_clear()
        .current_dir(dir.path())
        .args(["advise", "new.toml", "--against", "old.toml", "--json"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let diff = &report["decision_delta"];
    assert_eq!(diff["direction"], "mixed");
    assert_eq!(diff["after"], false);
    assert_eq!(diff["witness"]["independent"], 1);
    assert_eq!(diff["witness"]["current"], true);
    assert_eq!(diff["opposite"]["after"], true);
    assert_eq!(diff["opposite"]["witness"]["independent"], 2);
    assert_eq!(diff["opposite"]["witness"]["current"], false);
    assert!(
        report["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["code"] == "PUB07")
    );
}

fn witnesses(report: &Value, expected: &[Value]) {
    let delta = &report["document_delta"];
    assert_eq!(delta["scope"], "document_fields");
    assert_eq!(
        delta["status"],
        if expected.is_empty() {
            "same_in_model"
        } else {
            "changed"
        }
    );
    let found = delta["witnesses"].as_array().unwrap();
    assert_eq!(found.len(), expected.len(), "{delta}");
    for witness in expected {
        assert!(found.contains(witness), "missing {witness} in {delta}");
    }
}

#[test]
fn read_witnesses_identify_each_new_or_excluded_reader_on_each_field() {
    for field in ["title", "content", "status"] {
        for (narrow, wide, readers) in [
            ("owner", "editor", &["editor"][..]),
            ("editor", "member", &["member"]),
            ("owner", "member", &["member", "editor"]),
        ] {
            let mut private = profile();
            private["document"][field] = narrow.into();
            let mut shared = private.clone();
            shared["document"][field] = wide.into();
            for (old, new, widening) in [(&private, &shared, true), (&shared, &private, false)] {
                let report = compare(old, new, if widening { &["DOC03"] } else { &[] });
                assert_eq!(report["decision_delta"]["status"], "same_in_model");
                let expected: Vec<_> = readers.iter().map(|reader| json!({
                    "surface":"read", "field":field, "input":reader, "before":!widening, "after":widening
                })).collect();
                witnesses(&report, &expected);
            }
        }
    }
}

#[test]
fn sql_exposure_is_a_change_even_if_members_may_already_read_status() {
    let hidden = profile();
    assert_eq!(hidden["document"]["status"].as_str(), Some("member"));
    let mut visible = hidden.clone();
    visible["document"]["status_exp"] = true.into();
    for (old, new, exposed) in [(&hidden, &visible, true), (&visible, &hidden, false)] {
        let report = compare(old, new, if exposed { &["DOC04"] } else { &[] });
        witnesses(
            &report,
            &[
                json!({"surface":"sql_plaintext","field":"status","input":"sql",
                                  "before":!exposed,"after":exposed}),
            ],
        );
    }
    witnesses(&compare(&visible, &visible, &[]), &[]);
}

#[test]
fn blank_and_empty_witnesses_are_distinct_and_local_to_the_selected_field() {
    let nonempty = profile();
    for field in ["title", "content"] {
        let mut nonblank = nonempty.clone();
        nonblank["document"]
            .as_table_mut()
            .unwrap()
            .insert("reject_blank".into(), vec![field].into());
        let mut optional = nonempty.clone();
        optional["document"][format!("nonempty_{field}").as_str()] = false.into();
        for (old, new, input, before) in [
            (&nonempty, &nonblank, " ", true),
            (&nonblank, &nonempty, " ", false),
            (&optional, &nonempty, "", true),
        ] {
            let report = compare(old, new, &[]);
            assert_eq!(report["decision_delta"]["status"], "same_in_model");
            witnesses(
                &report,
                &[json!({"surface":"text","field":field,"input":input,
                                      "before":before,"after":!before})],
            );
        }
        let both = ["", " "].map(|input| {
            json!({"surface":"text","field":field,"input":input,"before":true,"after":false})
        });
        witnesses(&compare(&optional, &nonblank, &[]), &both);
    }
}

#[test]
fn publication_and_document_changes_survive_the_same_comparison() {
    let mut old = profile();
    old["document"]["content"] = "owner".into();
    let mut new = old.clone();
    new["publication"]["minimum"] = 3.into();
    new["document"]["content"] = "editor".into();
    new["document"]["status_exp"] = true.into();
    let report = compare(&old, &new, &["DOC03", "DOC04"]);
    assert_eq!(report["decision_delta"]["scope"], "approval_only");
    assert_eq!(report["decision_delta"]["status"], "changed");
    assert_eq!(report["decision_delta"]["witness"]["independent"], 2);
    witnesses(
        &report,
        &[
            json!({"surface":"read","field":"content","input":"editor","before":false,"after":true}),
            json!({"surface":"sql_plaintext","field":"status","input":"sql","before":false,"after":true}),
        ],
    );
}

#[test]
fn missing_sections_limit_evidence_and_only_removal_warns() {
    let full = profile();
    let mut no_doc = full.clone();
    no_doc.remove("document");
    // Isolate removal of publication from the separate DOC01 inbox requirement.
    for (base, section) in [
        (&full, "identity"),
        (&full, "document"),
        (&no_doc, "publication"),
    ] {
        let mut reduced = base.clone();
        reduced.remove(section);
        let removal = compare(base, &reduced, &["SPEC01"]);
        assert_eq!(removal["removed_sections"], json!([section]));
        let addition = compare(&reduced, base, &[]);
        assert_eq!(addition["removed_sections"], json!([]));
        for report in [removal, addition] {
            match section {
                "document" => assert_eq!(report["document_delta"]["status"], "insufficient"),
                "publication" => {
                    assert!(report["document_delta"].is_null());
                    assert_eq!(report["decision_delta"]["status"], "insufficient");
                }
                "identity" => {
                    witnesses(&report, &[]);
                    assert_eq!(report["email_delta"]["status"], "insufficient");
                }
                _ => unreachable!(),
            }
        }
    }
    let mut identity_only = no_doc.clone();
    identity_only.remove("publication");
    let report = compare(&full, &identity_only, &["SPEC01"]);
    let removed: BTreeSet<_> = report["removed_sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect();
    assert_eq!(removed, BTreeSet::from(["document", "publication"]));
}
