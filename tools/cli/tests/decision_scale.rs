//! Offline scale control. A single elapsed preview per size includes process
//! startup, project checks, compilation and execution. Exclude ticketing and
//! writing the final project. Report tokens describe stdout only.
mod projects;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command, time::Instant};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const OP: &str = "main.visible";
const HEADER: &str = "main = Nil\nvisible owner role Role paused = ";
// The generated body matches role, so its header needs no type.
const SHORT: &str = "main = Nil\nvisible owner role paused = ";
const OLD: &str = "owner && !paused";
const TAIL: &str = "\nneighbor n = n + 1\n";

fn success(cmd: &mut Command) -> String {
    let out = cmd.env("ERL_FLAGS", "+S 1:1 +A 1").output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn fixture(root: &Path, unrelated: usize) -> Vec<(String, String)> {
    let mut manifest = "entry='main'\n[modules.main]\nexports=['main','visible']\nimports=['domain']\ncalls=[]\n[modules.domain]\nexports=[]\n".to_string();
    let mut files = vec![
        ("src/main.aivl".into(), format!("{HEADER}{OLD}{TAIL}")),
        (
            "src/domain.aivl".into(),
            "Role = Guest | Member | Editor\n".into(),
        ),
    ];
    for i in 0..unrelated {
        manifest.push_str(&format!("[modules.extra_{i:02}]\nexports=['add']\n"));
        files.push((
            format!("src/extra_{i:02}.aivl"),
            format!("add n = n + {i}\n"),
        ));
    }
    files.push(("aiv.toml".into(), manifest));
    fs::create_dir_all(root.join("src")).unwrap();
    for (name, source) in &files {
        projects::write(root, name, source);
    }
    // The Kit writes what is left of it, beside a form for each module.
    files.last_mut().unwrap().1 = "entry='main'\n".into();
    files
}

fn measure(unrelated: usize) -> (Value, String) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("old");
    let output = temp.path().join("new");
    let file = temp.path().join("review.json");
    let files = fixture(&root, unrelated);
    let ticket: Value =
        serde_json::from_str(&success(Command::new(KIT).args(["ticket", OP]).arg(&root))).unwrap();
    let review = json!({
        "operation":OP, "parameters":["owner","role","paused"], "baseline_base":ticket["base"],
        "allow":[[false,"Editor",false]], "deny":[]
    });
    fs::write(&file, review.to_string()).unwrap();
    let decide = || {
        let mut cmd = Command::new(KIT);
        cmd.args(["decide", OP, "--from"])
            .arg(&root)
            .arg("--expect")
            .arg(&file);
        cmd
    };
    let start = Instant::now();
    let raw = success(&mut decide());
    let elapsed = start.elapsed();
    let mut report: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(report["phase"], "preview");
    assert_eq!(report["baseline_base"], ticket["base"]);
    assert_eq!(report["compiled"], true);
    assert_eq!(report["cases"], 12);
    assert_eq!(report["changed"], 1);
    assert_eq!(report["allowed"], 4);
    let brief = success(decide().arg("--brief"));
    let summary: Value = serde_json::from_str(&brief).unwrap();
    assert_eq!(
        summary,
        json!({"ok":true,"phase":"preview","cases":12,"allowed":4,"changed":1,"protected_cases":0})
    );

    let generated = success(
        decide()
            .arg("--revision")
            .arg(report["revision"].as_str().unwrap())
            .arg("--output")
            .arg(&output),
    );
    let made: Value = serde_json::from_str(&generated).unwrap();
    assert_eq!(made["phase"], "generated");
    assert_eq!(made["artifact_base"], report["artifact_base"]);
    assert_eq!(fs::read_dir(&output).unwrap().count(), 3);
    let mut candidate = String::new();
    assert_eq!(
        fs::read_dir(output.join("src")).unwrap().count(),
        unrelated + 2
    );
    for (name, original) in &files {
        assert_eq!(&fs::read_to_string(root.join(name)).unwrap(), original);
        let emitted = fs::read_to_string(output.join(name)).unwrap();
        if name == "src/main.aivl" {
            let body = emitted
                .strip_prefix(SHORT)
                .unwrap()
                .strip_suffix(TAIL)
                .unwrap();
            assert_ne!(body, OLD);
            candidate = emitted;
        } else {
            assert_eq!(&emitted, original, "{name}");
        }
    }
    // Keep the exact stdout serialization, including the final newline.
    // Only the four project-specific digests may change between reports.
    assert_eq!(raw, format!("{report}\n"));
    for key in [
        "baseline_base",
        "artifact_base",
        "revision",
        "source_sha256",
    ] {
        assert_eq!(report[key].as_str().unwrap().len(), 64);
        report[key] = "<sha256>".into();
    }
    let masked = format!("{report}\n");
    let bytes = files.iter().map(|(_, text)| text.len()).sum::<usize>();
    let o = tiktoken_rs::o200k_base_singleton();
    let c = tiktoken_rs::cl100k_base_singleton();
    println!(
        "unrelated modules {unrelated} | {bytes} input bytes including manifest | preview {:.1} ms",
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(o.encode_ordinary(&brief).len() <= 36);
    for (label, text) in [("raw", raw), ("masked", masked), ("brief", brief)] {
        println!(
            "{label} | {} bytes, {} o200k_base, {} cl100k_base",
            text.len(),
            o.encode_ordinary(&text).len(),
            c.encode_ordinary(&text).len()
        );
    }

    // Even an unused module is checked before a stale pin can be considered.
    fs::write(root.join("src/extra_00.aivl"), "add n = n + True\n").unwrap();
    let err = decide().arg("--brief").output().unwrap();
    assert!(!err.status.success() && err.stdout.is_empty(), "{err:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&err.stderr).unwrap()["code"],
        "T001"
    );
    (report, candidate)
}

#[test]
fn unrelated_modules_keep_the_same_report_and_body_but_still_require_checking() {
    assert_eq!(measure(1), measure(65));
}
