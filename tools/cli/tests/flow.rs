use std::{fs, process::Command};

const SOURCE: &str = include_str!("../../../examples/stream/src/main.aivl");
const MANIFEST: &str = include_str!("../../../examples/stream/aiv.toml");

fn check(source: &str, manifest: &str, code: &str) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/main.aivl"), source).unwrap();
    fs::write(root.join("aiv.toml"), manifest).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["check", "--json"])
        .arg(root)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(json["code"], code, "{json}");
}

#[test]
fn ordered_partitioned_results_and_retries_execute_on_beam() {
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["run", "../../examples/stream"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"10 observations matched.\n");
}

#[test]
fn effectful_steps_are_rejected_even_when_the_entry_allows_printing() {
    let s = SOURCE.replace(
        "fn key(event) {",
        "fn record() { console.println(\"leak\") }\nfn key(event) { record()",
    );
    check(&s, MANIFEST, "E207");
    check(
        &s.replace("import aiv/flow", "import aiv/flow as f")
            .replace("flow.", "f."),
        MANIFEST,
        "E207",
    );
    check(
        &SOURCE.replace(
            "fn render(stock, revision, status) {",
            "fn render(stock, revision, status) { console.println(\"leak\")",
        ),
        MANIFEST,
        "E207",
    );
}

#[test]
fn restricted_call_sites_do_not_open_the_general_callback_boundary() {
    check(
        &SOURCE.replace("0, key, gate", "0, fn(e) { key(e) }, gate"),
        MANIFEST,
        "E203",
    );
    check(
        &SOURCE.replace("let first =", "let _other = key\n  let first ="),
        MANIFEST,
        "E203",
    );
    check(
        &SOURCE.replace("let first =", "let _other = flow.run\n  let first ="),
        MANIFEST,
        "E203",
    );
    check(SOURCE, &MANIFEST.replace(", \"aiv/flow\"", ""), "A002");
    check(
        &SOURCE.replace("Ok(stock + quantity)", "Ok(\"wrong\")"),
        MANIFEST,
        "T001",
    );
}

#[test]
fn named_steps_do_not_bypass_the_callers_list_of_permitted_calls() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("src/main.aivl"),
        SOURCE
            .replace("import aiv/console", "import provider\nimport aiv/console")
            .replace(
                "apply, render, flow.Codes",
                "apply, provider.show, flow.Codes",
            ),
    )
    .unwrap();
    fs::write(
        root.join("src/provider.aivl"),
        "pub pure show(a,b,c) { #(c,b,a) }",
    )
    .unwrap();
    let policy = MANIFEST.replace("imports = [", "calls = []\nimports = [\"provider\", ")
        + "\n[modules.provider]\nexports=['show']\n";
    for pass in [false, true] {
        let manifest = if pass {
            policy.replace("calls = []", "calls = ['provider.show']")
        } else {
            policy.clone()
        };
        fs::write(root.join("aiv.toml"), manifest).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .arg("check")
            .arg(root)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), pass, "{out:?}");
        if !pass {
            assert!(String::from_utf8_lossy(&out.stderr).contains("A010"))
        }
    }
}
