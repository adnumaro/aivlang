#![cfg(feature = "server")]
//! Fail closed before building persistence into a project.
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

fn fixture(example: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let src = Path::new("../../examples").join(example);
    for sub in ["src", "infra"] {
        if let Ok(files) = fs::read_dir(src.join(sub)) {
            let dest = dir.path().join(sub);
            fs::create_dir(&dest).unwrap();
            for entry in files {
                let f = entry.unwrap();
                fs::copy(f.path(), dest.join(f.file_name())).unwrap();
            }
        }
    }
    fs::copy(src.join("aiv.toml"), dir.path().join("aiv.toml")).unwrap();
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
    let path = dir.path().join("aiv.toml");
    let text = fs::read_to_string(&path).unwrap();
    let original = kit(&dir, "generate").output().unwrap();
    assert!(original.status.success(), "{original:?}");
    aivlang::Plans::load(dir.path()).unwrap();
    for bad in [
        text.split_once("[encryption.visible]")
            .unwrap()
            .0
            .to_string(),
        text.replace("id title", "*"),
        text.replace("id title", "id title title"),
        text.replace("id title", "title"),
        text.replace("id title", "id title extra"),
    ] {
        fs::write(&path, bad).unwrap();
        let out = kit(&dir, "generate").output().unwrap();
        assert!(!out.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
            "P401"
        );
        assert!(aivlang::Plans::load(dir.path()).is_err());
    }
    fs::write(&path, text).unwrap();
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
  echo checked > "$bin/$tool.seen"
fi
PATH=${PATH#*:}
export PATH
exec "$tool" "$@"
"#;
    for tool in ["erlc", "escript"] {
        let path = dir.path().join(tool);
        fs::write(&path, wrapper).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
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
    for name in ["erlc.seen", "escript.seen", "key_seen"] {
        assert!(dir.path().join(name).is_file(), "{name}");
    }
}
