// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

use aiv_http::*;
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
fn web_routes_require_the_guarded_host_and_keep_the_codec_hooks() {
    assert!(WEB.contains("-ifndef(AIV_GATED).\n-error("));
    assert!(WEB_ANSWER.contains("http_request(Socket, Owner, _, Request, _) ->"));
    // Each layout answers the router in its own way.
    for own in [WEB, KINDS] {
        assert!(own.contains("web_request(Socket, Owner, "));
        assert!(own.contains("web_owns("));
    }
    assert!(WEB_CODEC.contains("web_project("));
    assert!(WEB_CODEC.contains("web_encode("));
}

#[test]
fn listener_reads_deployment_files_at_runtime() {
    assert!(HTTPS.contains("https_listener(File) ->"));
    assert!(HTTPS.contains("https_config(File, Uid)"));
    assert!(HTTPS.contains("https_pem(CertFile, Uid)"));
    assert!(HTTPS.contains("https_pem(KeyFile, Uid)"));
}
