use std::{fs, process::Command};

const SOURCE: &str = include_str!("../../../examples/stream/src/main.aivl");
const MANIFEST: &str = include_str!("../../../examples/stream/aiv.toml");

fn check(source: &str, manifest: &str, code: &str) -> serde_json::Value {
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
    json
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
    let printing_key = SOURCE.replace(
        "key event = case event",
        "record!Print = print(\"leak\")\n\nkey event!Print =\n  let _ = record()\n  route(event)\n\nroute event = case event",
    );
    check(&printing_key, MANIFEST, "E207");
    check(
        &SOURCE.replace(
            "render stock revision status =",
            "render stock revision status!Print =\n  let _ = print(\"leak\")\n ",
        ),
        MANIFEST,
        "E207",
    );
}

#[test]
fn restricted_call_sites_do_not_open_the_general_callback_boundary() {
    check(
        &SOURCE.replace("let first =", "let other = key\n  let first ="),
        MANIFEST,
        "E203",
    );
    check(
        &SOURCE.replace("let first =", "let other = flow.run\n  let first ="),
        MANIFEST,
        "E203",
    );
    let unapproved = check(SOURCE, &MANIFEST.replace(", \"aiv/flow\"", ""), "T001");
    assert!(
        unapproved["message"]
            .as_str()
            .unwrap()
            .contains("main has no module flow. It has console."),
        "{unapproved}"
    );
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
        SOURCE.replace("apply,render,Codes", "apply,provider.show,Codes"),
    )
    .unwrap();
    fs::write(root.join("src/provider.aivl"), "show a b c = #(c,b,a)").unwrap();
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

// These hold spellings that the language no longer has: an import alias and a
// function without a name. They keep the expectations of that time.
#[test]
fn an_import_alias_keeps_the_old_code() {
    let s = SOURCE.replace(
        "key event = case event",
        "record!Print = print(\"leak\")\n\nkey event!Print =\n  let _ = record()\n  route(event)\n\nroute event = case event",
    );
    check(
        &s.replace("import aiv/flow", "import aiv/flow as f")
            .replace("flow.", "f."),
        MANIFEST,
        "E207",
    );
}

#[test]
fn an_unnamed_step_keeps_the_old_code() {
    check(
        &SOURCE.replace("0,key,gate", "0,fn(e) { key(e) },gate"),
        MANIFEST,
        "E203",
    );
}
