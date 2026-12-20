//! Offline replay of the archived first answer. Behavioral acceptance needs
//! a frozen deployment and separate PostgreSQL observations.
#![cfg(feature = "server")]

use sha2::{Digest, Sha256};
use std::{fs, process::Command};

#[test]
fn first_submission_checks_against_the_frozen_contract() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path();
    fs::create_dir(app.join("src")).unwrap();
    let brief = include_str!("../../../bench/acceptance-020/brief.txt");
    let vote = include_str!("../../../bench/acceptance-020/submission.aivl");
    let tokens = |s: &str| tiktoken_rs::o200k_base_singleton().encode_ordinary(s).len();
    println!(
        "o200k_base brief {} submitted source {}",
        tokens(brief),
        tokens(vote)
    );
    for (name, bytes, expected) in [
        (
            "aiv.toml",
            include_str!("../../../examples/review/aiv.toml"),
            "91bec4e13a911d5160c230aa74c81ee3407b7f4b4de838799a6f3f96162943f8",
        ),
        (
            "src/domain.aivl",
            include_str!("../../../examples/review/src/domain.aivl"),
            "7e881148a75e4c060bbef273ef64e27f1d56999520cfa0ee14aa54ec250ad048",
        ),
        (
            "src/review.aivl",
            vote,
            "a743ec3fadbf815ad4c0e500abe0472bb3b4a9fb06009141e9da91060e90963b",
        ),
    ] {
        assert_eq!(
            Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>(),
            expected,
            "{name}"
        );
        fs::write(app.join(name), bytes).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("check")
        .arg(app)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}
