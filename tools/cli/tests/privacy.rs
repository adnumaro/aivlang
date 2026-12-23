//! Check the protected entry and its storage contract without a database or secrets.
use serde_json::Value;
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const HEADER: &str = "main viewer:privacy.Principal email:privacy.Email";
const REPLY: &str = "privacy.reply(viewer,email)";
const SEAL: &str = "[encryption]\ncipher='aes-256-gcm'\nkey_id='v1'\nkey_env='AIV_SECRET'\n";
const LOGIN: &str = "[postgres]\nrole='aiv_reader'\n";

fn project(source: &str, imports: &[&str], grants: &[&str]) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let mut allowed = vec!["aiv/privacy"];
    allowed.extend_from_slice(imports);
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/main.aivl"), source).unwrap();
    fs::write(
        root.join("aiv.toml"),
        format!("entry='main'\n[modules.main]\nexports=['main']\nimports={allowed:?}\ngrants={grants:?}\n{SEAL}{LOGIN}"),
    )
    .unwrap();
    dir
}

fn kit(dir: &TempDir, action: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
    cmd.arg(action)
        .arg(dir.path())
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .env_remove("AIV_SECRET")
        .env_remove("AIV_DATABASE_URL")
        .env_remove("AIV_TEST_DATABASE_URL")
        .env_remove("AIV_ADMIN_DATABASE_URL")
        .env_remove("AIV_IDENTITY_FILE")
        .env_remove("AIV_TRACE");
    cmd
}

#[track_caller]
fn reject(source: &str, imports: &[&str], grants: &[&str], codes: &[&str]) {
    let dir = project(source, imports, grants);
    let out = kit(&dir, "check").arg("--json").output().unwrap();
    assert!(
        !out.status.success() && out.stdout.is_empty(),
        "{source}: {out:?}"
    );
    let report: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(report["ok"], false);
    assert!(
        codes.contains(&report["code"].as_str().unwrap()),
        "{source}: {report}"
    );
}

#[test]
fn protected_entries_require_both_encryption_and_a_postgres_login() {
    let dir = project(&format!("{HEADER} = {REPLY}"), &[], &[]);
    let path = dir.path().join("aiv.toml");
    let manifest = fs::read_to_string(&path).unwrap();
    let base = manifest.split_once("[encryption]").unwrap().0;
    for incomplete in ["", SEAL, LOGIN, "[encryption.visible]\nsubjects='email'\n"] {
        fs::write(&path, format!("{base}{incomplete}")).unwrap();
        let out = kit(&dir, "check").arg("--json").output().unwrap();
        assert!(
            !out.status.success() && out.stdout.is_empty(),
            "{incomplete}: {out:?}"
        );
        let report: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(report["code"], "P401", "{report}");
    }
}

#[test]
fn only_the_protected_signature_can_authorize_release() {
    for source in [
        format!("{HEADER} = email"),
        format!(r#"{HEADER} = "public""#),
        "main viewer String email privacy.Email = privacy.deny()".into(),
        "main viewer:privacy.Principal email:String = privacy.deny()".into(),
        "main = privacy.deny()".into(),
    ] {
        reject(&source, &[], &[], &["P410", "A009"]);
    }
    reject(
        "main v:json.Value = { let _ = privacy.deny() v }",
        &["aiv/json"],
        &[],
        &["P410", "A009"],
    );
}

#[test]
fn aliases_and_private_helpers_preserve_the_protected_nominal_signature() {
    let source = "import aiv/privacy as p
pub pure main(viewer:p.Principal, email:p.Email) -> p.Reply { decide(viewer,email) }
pure decide(v:p.Principal, e:p.Email) -> p.Reply { p.reply(v,e) }";
    let dir = project(source, &[], &[]);
    let out = kit(&dir, "check").arg("--json").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    reject(
        "import aiv/privacy as p
import aiv/console.{println as log}
pub fn main(viewer:p.Principal, email:p.Email) -> p.Reply ! {Print} {
  log(\"constant\")
  p.reply(viewer,email)
}",
        &["aiv/console"],
        &["Print"],
        &["P410"],
    );
}

#[test]
fn opaque_values_cannot_be_forged_swapped_or_serialized() {
    for forged in [
        r#"privacy.reply(privacy.Principal("alice"),email)"#,
        r#"privacy.reply(viewer,privacy.Email("alice","a@x"))"#,
        r#"privacy.reply("alice",email)"#,
        r#"privacy.reply(viewer,"a@x")"#,
        "privacy.reply(email,viewer)",
        r#"privacy.Reply("alice","alice","a@x")"#,
    ] {
        reject(&format!("{HEADER} = {forged}"), &[], &[], &["P410", "T001"]);
    }
    for value in ["email", "viewer", REPLY] {
        reject(
            &format!("{HEADER} = {{ let _ = json.value({value}) privacy.deny() }}"),
            &["aiv/json"],
            &[],
            &["P410", "T003", "E203"],
        );
    }
}

#[test]
fn protected_projects_reject_effects_even_when_granted() {
    for (effect, imports, expr) in [
        ("Trace", &["aiv/observe"][..], "trace(email)"),
        ("Trace", &["aiv/observe"], "trace([email])"),
        ("Trace", &["aiv/observe"], "viewer,email |> privacy.reply trace"),
        ("Print", &["aiv/console"], r#"print("constant")"#),
        ("Print", &[], "echo email"),
        ("Clock", &["aiv/clock"], "clock.now()"),
        ("Write", &["aiv/store"], r#"store.put("k","v")"#),
        (
            "Read",
            &["aiv/store"],
            r#"case store.get("k") { Ok(_) -> 1 Error(_) -> 0 }"#,
        ),
        ("Abort", &[], "case True { True -> panic False -> 0 }"),
    ] {
        let source = format!("{HEADER}!{effect} = {{ let _ = {expr} {REPLY} }}");
        reject(&source, imports, &[effect], &["P410", "A009", "E203"]);
    }
    reject(
        &format!(
            "{HEADER}!Trace = privacy.reply(viewer,pass(email))\npass value!Trace = ~t(value)"
        ),
        &["aiv/observe"],
        &["Trace"],
        &["P410", "A009", "E203"],
    );
    reject(
        &format!(
            r#"{HEADER} = {REPLY}
unused!Print = ~p"constant""#
        ),
        &["aiv/console"],
        &["Print"],
        &["P410", "E203"],
    );
    reject(
        &format!("{HEADER} = {REPLY}\nunused!Print = Nil"),
        &[],
        &["Print"],
        &["P410"],
    );
    reject(
        &format!("{HEADER}!Abort = {{ assert True {REPLY} }}"),
        &[],
        &["Abort"],
        &["P410"],
    );
}
