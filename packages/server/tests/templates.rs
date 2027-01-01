// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

use aiv_server::*;
use std::{fs, path::Path};

#[test]
fn inventory_matches_the_package_sources_exactly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".hrl"))
        .collect();
    files.sort();
    let names: Vec<_> = TEMPLATES.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, files);
    for &(name, source) in TEMPLATES {
        let path = root.join(name);
        assert!(path.is_file() && !path.is_symlink(), "{name}");
        assert!(
            !source.is_empty() && source.as_bytes() == fs::read(path).unwrap(),
            "{name}"
        );
        for marker in ["-----BEGIN ", "postgresql://", "postgres://"] {
            assert!(
                !source.contains(marker),
                "Unexpected deployment material in {name}"
            );
        }
    }
}

#[test]
fn transaction_workers_keep_their_distinct_call_contracts() {
    assert!(TRANSACTION.contains("'$entry':main(Intent, State)"));
    assert!(TYPED.contains("typed_invoke(Input, aiv_schema(), fun aiv_vote/3)"));
    assert!(LEDGER.contains("gate_transact(Input,State)"));
    assert!(GATE.contains("gate_transact(Input, State) ->"));
    // Each of the two places for the people opens a request in its own way.
    for own in [ACCESS, PEOPLE] {
        assert!(own.contains("record_action(") && own.contains("gate_start("));
    }
    assert!(ACCESS.contains("pg_authorize(Conn,Storage,Fingerprint)"));
    assert!(POSTGRES.contains("pg_authorize(Conn, {Schema, Seal}, Fingerprint) ->"));
}

#[test]
fn deployment_values_are_resolved_by_the_host() {
    assert!(ACCESS.contains(r#"os:getenv("AIV_IDENTITY_FILE")"#));
    assert!(SEAL.contains(r#"os:getenv("AIV_KEY_FILE", "")"#));
    assert!(POSTGRES.contains("os:getenv(Env)"));
}
