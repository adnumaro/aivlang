#![cfg(feature = "server")]
//! Exercise the task vote and its generated record decoder without HTTP or storage.
mod projects;
use serde_json::{Value, json};
use std::{fs, io::Write, process::Stdio};

const DOMAIN: &str = include_str!("../../../examples/tasks/src/domain.aivl");
const TASK: &str = include_str!("../../../examples/tasks/src/task.aivl");

fn votes(domain: &str, task: &str, cases: &[Value]) -> Vec<Value> {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("domain.aivl"), domain).unwrap();
    fs::write(src.join("task.aivl"), task).unwrap();
    // The guarded service has no raw vote channel. Without its forms the program
    // has the local typed transaction adapter.
    let example = std::path::Path::new("../../examples/tasks");
    let config = fs::read_to_string(example.join("aiv.toml")).unwrap();
    fs::write(dir.path().join("aiv.toml"), format!("entry = \"task\"\n{config}")).unwrap();
    let modules = "contracts/modules";
    projects::copy(&example.join(modules), &dir.path().join(modules));

    let mut child = aivlang::beam_command(env!("CARGO_BIN_EXE_aivk"), &[])
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .current_dir(dir.path())
        .arg("run")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for case in cases {
        writeln!(input, "{case}").unwrap();
    }
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let rows: Vec<_> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), cases.len());
    rows
}

fn update(old: &Value, next: &Value) -> Value {
    json!({"intent":{"id":"finish","key":"task","version":1,"value":next},"state":old})
}

#[test]
fn finishing_a_task_preserves_even_fields_added_after_the_vote_was_written() {
    let enumerated = TASK.replace(
        "next == Task(..old, status: Done)",
        "next.status == Done && old.title == next.title && old.notes == next.notes && old.effort == next.effort",
    );
    assert_ne!(TASK, enumerated);
    let commit = json!({"commit":true});
    let reject = json!({"reject":"bad_transition"});
    let mut old = json!({"title":"Write","status":"Open","effort":3,"notes":"private"});
    let mut next = old.clone();
    next["status"] = json!("Done");

    // Both statuses on each side and every subset of changes to the other fields.
    let mut cases = vec![];
    let mut expected = vec![];
    for prior in [&old, &next] {
        for status in ["Open", "Done"] {
            for mask in 0..8 {
                let proposal = json!({
                    "status":status,
                    "title":if mask & 1 == 0 { "Write" } else { "Read" },
                    "effort":if mask & 2 == 0 { 3 } else { 4 },
                    "notes":if mask & 4 == 0 { "private" } else { "changed" }
                });
                cases.push(update(prior, &proposal));
                let allowed = prior["status"] == "Open" && status == "Done" && mask == 0;
                expected.push(if allowed {
                    commit.clone()
                } else {
                    reject.clone()
                });
            }
        }
    }
    assert_eq!(votes(DOMAIN, &enumerated, &cases), expected);
    assert_eq!(votes(DOMAIN, TASK, &cases), expected);

    // The old comparison still compiles and passed every original case above.
    let extended = DOMAIN.replace("notes String", "notes String, audit String");
    old["audit"] = json!("original");
    next["audit"] = json!("original");
    let unchanged = update(&old, &next);
    next["audit"] = json!("tampered");
    let probes = [unchanged, update(&old, &next)];
    assert_eq!(
        votes(&extended, &enumerated, &probes),
        [commit.clone(), commit.clone()]
    );
    assert_eq!(votes(&extended, TASK, &probes), [commit, reject]);
}
