//! Exercise the actual frame codec offline with synthetic random keys.
mod projects;
use std::process::Command;

#[test]
fn original_document_nonce_can_share_the_page_marker() {
    let output = aivlang::beam_command("escript", &[])
        .arg("tests/fixtures/document_frames.escript")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stdout.is_empty() && output.stderr.is_empty());
}

#[test]
fn request_scoped_indexes_preserve_frame_authentication_and_identity() {
    let output = Command::new("sh")
        .args(["../../bench/postgres/lookups.sh", "--check"])
        .env_remove("ERL_LIBS")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let arms = report["series"].as_array().unwrap();
    assert_eq!(arms.len(), 2);
    for (arm, cipher) in arms.iter().zip(["aes-256-gcm", "chacha20-poly1305"]) {
        assert_eq!(arm["cipher"], cipher);
        assert_eq!(arm["checked"], true);
    }
}

#[test]
#[cfg(feature = "server")]
fn local_provider_probe_uses_no_deployment_inputs() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    std::fs::create_dir(dir.join("src")).unwrap();
    for file in ["src/reserve.aivl", "src/domain.aivl"] {
        std::fs::copy(
            std::path::Path::new("../../examples/booking").join(file),
            dir.join(file),
        )
        .unwrap();
    }
    for cipher in ["aes-256-gcm", "chacha20-poly1305"] {
        projects::modules(&dir, &include_str!("projects/booking.toml").replace("aes-256-gcm", cipher));
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .args(["inspect", "--crypto"])
            .arg(dir)
            .env("AIV_SECRET", "probe-secret-canary")
            .env("AIV_DATABASE_URL", "probe-db-canary")
            .env("ERL_FLAGS", "invalid-probe-canary")
            .output()
            .unwrap();
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        let raw = String::from_utf8(out.stdout).unwrap();
        assert!(!raw.contains("canary") && !raw.contains("AIV_SECRET"));
        let report: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(report["cipher"], cipher);
        assert_eq!(report["round_trip"], true);
        assert_eq!(report["rejected"].as_array().unwrap().len(), 3);
        assert_eq!(report["scope"], "local_storage_codec");
        assert_eq!(report["signatures"], serde_json::json!({"Ed25519": true, "SLH-DSA-SHA2-128s": true}));
        assert!(!report["providers"].as_array().unwrap().is_empty());
        assert!(!dir.join("build").exists());
    }
    // An OTP that cannot check an approval is named, and the storage of records works there.
    #[cfg(unix)]
    {
        let keys = tempfile::tempdir().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
        command.args(["inspect", "--crypto"]).arg(dir);
        let out = command.env("PATH", projects::older_otp(keys.path())).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["signatures"], serde_json::json!({"Ed25519": true, "SLH-DSA-SHA2-128s": false}));
        assert!(report["otp"].is_string() && report["round_trip"] == true, "{report}");
    }
    for (project, code) in [
        (dir, "P423"),
        (std::path::Path::new("../../examples/approval"), "P401"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .args(["inspect", "--crypto"])
            .arg(project)
            .env("PATH", dir)
            .output()
            .unwrap();
        assert!(!out.status.success() && out.stdout.is_empty());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&out.stderr).unwrap()["code"],
            code
        );
    }
}
