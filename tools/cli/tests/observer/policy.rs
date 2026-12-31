//! The observer owns the approved contract. Never derive it from a candidate.
use super::Error;
use serde_json::{Value, json};

pub(super) fn approved() -> Value {
    serde_json::from_slice(include_bytes!("../../../../bench/observer/policy.json"))
        .expect("invalid approved review contract")
}

pub(super) fn check(actual: &Value) -> Result<(), Error> {
    if actual != &approved() {
        return Err(Error::Mismatch);
    }
    Ok(())
}

pub(super) fn audit(report: &Value, ns: &str, epoch: u64, rows: usize) -> Result<(), Error> {
    let contract = approved();
    let storage = &contract["storage"];
    let expected = json!({
        "ok": true,
        "namespace": ns,
        "role": storage["role"],
        "cipher": storage["encryption"]["cipher"],
        "key_id": storage["encryption"]["key_id"],
        "issues": [],
        "history_rows": rows,
        "scope": "transaction ledger",
        "storage_format": 1,
        "storage": storage,
        "key_exchange": "none",
        "grants": {"epoch": epoch, "enabled": true},
        "active_directory_match": true
    });
    if report != &expected {
        return Err(Error::Mismatch);
    }
    Ok(())
}

// Offline inspection of the public edition 3 profile. No sockets or database.
#[test]
fn the_approved_readers_pass_and_extra_disclosure_fails() {
    let inspect = |values: &[&str]| {
        let dir = crate::projects::example("review");
        let root = dir.path();
        crate::projects::fill(root, "access/document", values);
        let actual = super::output(
            aivlang::beam_command(super::KIT, &[])
                .arg("inspect")
                .arg(root)
                .arg("--json"),
            true,
        );
        check(&actual)
    };
    assert_eq!(inspect(&[]), Ok(()));
    assert_eq!(inspect(&["title=member", "status=member"]), Ok(()));
    for widened in ["content=member", "sql.plaintext=status, title"] {
        assert_eq!(inspect(&[widened]), Err(Error::Mismatch));
    }
}

#[test]
fn the_complete_contract_is_required_even_with_a_matching_policy_digest() {
    for (path, replacement) in [
        ("/access/policy", json!("other")),
        ("/access/minimum", json!(1)),
        ("/access/read/content", json!("member")),
        ("/access/sql_plaintext", json!(["status", "title"])),
        ("/storage/sql_plaintext", json!(["status", "title"])),
        ("/transaction/namespace_shape", json!("other")),
        ("/required_storage_format", json!(2)),
        ("/effects/document.main", json!(["External"])),
        ("/modules/document/grants", json!(["External"])),
    ] {
        let mut candidate = approved();
        *candidate.pointer_mut(path).unwrap() = replacement;
        assert_eq!(check(&candidate), Err(Error::Mismatch), "{path}");
    }
    let mut extra = approved();
    extra["web"] = json!({"base": "/reviews"});
    assert_eq!(check(&extra), Err(Error::Mismatch));
}

#[test]
fn an_active_audit_must_match_the_observed_ledger_and_approved_storage() {
    let report = json!({
        "ok": true, "namespace": "review", "scope": "transaction ledger",
        "storage_format": 1,
        "role": "aiv_review", "cipher": "aes-256-gcm", "key_id": "v1",
        "issues": [], "history_rows": 2, "storage": approved()["storage"], "key_exchange": "none",
        "grants": {"epoch": 3, "enabled": true}, "active_directory_match": true
    });
    assert_eq!(audit(&report, "review", 3, 2), Ok(()));
    assert_eq!(audit(&report, "other", 3, 2), Err(Error::Mismatch));
    assert_eq!(audit(&report, "review", 4, 2), Err(Error::Mismatch));
    assert_eq!(audit(&report, "review", 3, 1), Err(Error::Mismatch));
    for (path, replacement) in [
        ("/active_directory_match", json!(false)),
        ("/grants/enabled", json!(false)),
        ("/issues", json!(["unexpected grant"])),
        ("/history_rows", Value::Null),
        ("/storage_format", json!(2)),
        ("/storage/sql_plaintext", json!(["status", "content"])),
    ] {
        let mut changed = report.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        assert_eq!(
            audit(&changed, "review", 3, 2),
            Err(Error::Mismatch),
            "{path}"
        );
    }
}
