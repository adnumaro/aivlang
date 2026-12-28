#![cfg(feature = "server")]
//! Fail closed before building persistence into a project.
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

mod projects;

fn fixture(name: &str) -> TempDir {
    let dir = projects::example(name);
    let infra = Path::new("../../examples").join(name).join("infra");
    projects::copy(&infra, &dir.path().join("infra"));
    dir
}

fn kit(dir: &TempDir, action: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
    command
        .env_remove("AIV_SECRET")
        .env_remove("AIV_DATABASE_URL")
        .env_remove("AIV_ADMIN_DATABASE_URL")
        .arg(action)
        .arg(dir.path());
    command
}

#[test]
fn transaction_encryption_is_mandatory_and_configuration_is_closed() {
    for name in ["booking", "reservation"] {
        let dir = fixture(name);
        let path = dir.path().join("aiv.toml");
        let text = fs::read_to_string(&path).unwrap();
        let pure = text.split_once("[encryption]").unwrap().0;
        for bad in [
            pure.to_string(),
            text.replace("aes-256-gcm", "none"),
            text.replace("aes-256-gcm", "aes-128-gcm"),
            text.replace("AIV_SECRET", "AIV_ADMIN_DATABASE_URL"),
            text.replace("AIV_SECRET", "AIV_PG_CA_FILE"),
            text.replace("AIV_SECRET", "AIV_PG_KEY_EXCHANGE"),
            text.replace("AIV_SECRET", "HOME"),
            text.replace("AIV_SECRET", "not an environment reference"),
            text.replace("v1", "invalid:key"),
            text.replace("role = \"aiv_", "role = \"pg_"),
            text.replace("role = \"aiv_", "role = \"bad-name-"),
            text.replace("key_env", "key"),
            text.replace(
                "[postgres]",
                "key = 'sensitive_credential_marker'\n[postgres]",
            ),
            format!("{pure}[encryption.visible]\nall='*'"),
        ] {
            fs::write(&path, bad).unwrap();
            let out = kit(&dir, "check").arg("--json").output().unwrap();
            assert!(!out.status.success());
            let err: Value = serde_json::from_slice(&out.stderr).unwrap();
            assert!(err["code"] == "P401" || err["code"] == "A000", "{err}");
            assert!(!err.to_string().contains("sensitive_credential_marker"));
            assert!(!dir.path().join("build").exists());
        }
        fs::write(&path, text).unwrap();
        let out = kit(&dir, "inspect").arg("--json").output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["storage"]["encryption"]["cipher"], "aes-256-gcm");
        assert_eq!(report["storage"]["policy"], "append-only");
        let out = kit(&dir, "audit")
            .args(["--postgres", "test", "--json"])
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
            "P403"
        );
    }
}

#[test]
fn sql_visible_fields_require_individual_approval_and_bind_the_bundle() {
    let dir = fixture("notebook");
    let original = kit(&dir, "generate").output().unwrap();
    assert!(original.status.success(), "{original:?}");
    aivlang::Plans::load(dir.path()).unwrap();
    let form = dir.path().join("contracts/visible/books.aivf");
    let filled = fs::read(&form).unwrap();
    for bad in [None, Some("columns-=id"), Some("columns+=extra")] {
        match bad {
            Some(columns) => projects::fill(dir.path(), "visible/books", &[columns]),
            None => fs::remove_file(&form).unwrap(),
        }
        let out = kit(&dir, "generate").output().unwrap();
        assert!(!out.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
            "P401"
        );
        assert!(aivlang::Plans::load(dir.path()).is_err());
        fs::write(&form, &filled).unwrap();
    }
    let store = dir.path().join("infra/storage.toml");
    fs::write(
        &store,
        fs::read_to_string(&store)
            .unwrap()
            .replace("String id title", "String id title\", \"String? secret"),
    )
    .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&kit(&dir, "check").arg("--json").output().unwrap().stderr)
            .unwrap()["code"],
        "P401"
    );
}

#[cfg(unix)]
#[test]
fn build_tools_and_key_check_receive_only_their_required_inputs() {
    use std::os::unix::fs::PermissionsExt;
    let dir = fixture("booking");
    let manifest = dir.path().join("aiv.toml");
    fs::write(
        &manifest,
        fs::read_to_string(&manifest)
            .unwrap()
            .replace("AIV_SECRET", "BOOKING_PRIVATE_KEY"),
    )
    .unwrap();
    // Check the actual environment at each process boundary, then run OTP.
    let wrapper = r#"#!/bin/sh
set -eu
bin=${0%/*}
tool=${0##*/}
test -z "${OTHER_SERVICE_SECRET+x}${AIV_ADMIN_DATABASE_URL+x}${AIV_DATABASE_URL+x}${AIV_TEST_DATABASE_URL+x}${AIV_PG_CA_FILE+x}"
if [ "${2-}" = "--key-check" ]; then
  test "${#BOOKING_PRIVATE_KEY}" -eq 64
  echo checked > "$bin/key_seen"
else
  test -z "${BOOKING_PRIVATE_KEY+x}"
  echo checked > "$bin/${1##*/}.seen"
fi
PATH=${PATH#*:}
export PATH
exec "$tool" "$@"
"#;
    let path = dir.path().join("escript");
    fs::write(&path, wrapper).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    let out = kit(&dir, "audit")
        .args(["--postgres", "example", "--json"])
        .env(
            "PATH",
            format!(
                "{}:{}",
                dir.path().display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .env("BOOKING_PRIVATE_KEY", "27".repeat(32))
        .env("OTHER_SERVICE_SECRET", "fake")
        .env("AIV_ADMIN_DATABASE_URL", "fake")
        .env("AIV_DATABASE_URL", "fake")
        .env("AIV_TEST_DATABASE_URL", "fake")
        .env("AIV_PG_CA_FILE", "fake")
        .output()
        .unwrap();
    assert!(!out.status.success());
    // The bad URL is checked after compilation and successful key confirmation.
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
        "P402"
    );
    for name in ["compile.escript.seen", "package.escript.seen", "key_seen"] {
        assert!(dir.path().join(name).is_file(), "{name}");
    }
}
