//! Compare a closed Aiv model with the real guarded publication path.
//! A fixed affirmative vote and in-memory records isolate the access policy.
//! Database isolation and revocation during a real insert belong to access_postgres.
#![cfg(unix)]

use std::{io::Write, process::Stdio};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const ORACLE: &str = include_str!("fixtures/access_oracle.aivl");

#[test]
fn offline_authorship_quorum_and_replay_match_the_independent_aiv_model() {
    let mut child = aivlang::beam_command(KIT, &[])
        .arg("single")
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(ORACLE.as_bytes())
        .unwrap();
    let model = child.wait_with_output().unwrap();
    assert!(
        model.status.success(),
        "{}",
        String::from_utf8_lossy(&model.stderr)
    );

    let directory = tempfile::NamedTempFile::new().unwrap();
    let host = aivlang::beam_command("escript", &[])
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .arg("tests/fixtures/access_host.escript")
        .arg(directory.path().canonicalize().unwrap())
        .output()
        .unwrap();
    assert!(
        host.status.success(),
        "{}",
        String::from_utf8_lossy(&host.stderr)
    );
    let expected = String::from_utf8(model.stdout).unwrap();
    let observed = String::from_utf8(host.stdout).unwrap();
    assert_eq!(expected.lines().count(), 4000);
    assert_eq!(observed.lines().count(), 4000);
    assert_eq!(expected.lines().filter(|s| *s == "commit").count(), 856);
    for (n, (want, got)) in expected.lines().zip(observed.lines()).enumerate() {
        assert!(matches!(want, "commit" | "deny"));
        assert_eq!(
            want,
            got,
            "owner={} votes={:05b} publisher={} writer={}",
            n / 800,
            n / 25 % 32,
            n / 5 % 5,
            n % 5
        );
    }
}

/// Two reads of a full directory for each request are most of its cost. What
/// the file said may be kept only while nobody can have changed it.
#[test]
fn a_directory_is_decoded_once_until_its_file_changes() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().canonicalize().unwrap().join("directory");
    std::fs::write(&path, "").unwrap();
    let host = aivlang::beam_command("escript", &[])
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .arg("tests/fixtures/access_host.escript")
        .arg(path)
        .arg("kept")
        .output()
        .unwrap();
    assert!(
        host.status.success(),
        "{}",
        String::from_utf8_lossy(&host.stderr)
    );
    assert_eq!(host.stdout, b"kept");
}
