//! What the service stores, offline and with random keys.
mod projects;
use std::process::Command;

/// The published answers of the cipher, and every way in which a sealed value refuses to open.
#[test]
fn the_stored_format_holds() {
    let output = aivlang::beam_command("escript", &[])
        .arg("tests/fixtures/seal.escript")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success() && said.is_empty(), "{said}");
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
    projects::modules(&dir, include_str!("projects/booking.toml"));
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
    assert_eq!(report["cipher"], "xaes-256-gcm");
    assert_eq!((&report["known_answers"], &report["round_trip"]), (&true.into(), &true.into()));
    assert_eq!(report["rejected"].as_array().unwrap().len(), 4);
    assert_eq!(report["scope"], "local_storage_codec");
    assert!(!report["providers"].as_array().unwrap().is_empty());
    assert!(!dir.join("build").exists());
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
