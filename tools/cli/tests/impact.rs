//! Exercise the public Kit without compiling or executing user BEAM programs.
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};
const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const BASIC: &str = "entry=\"main\"\n[modules.main]\nexports=[\"main\"]\n";

fn project(manifest: &str, modules: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    for (name, src) in modules {
        fs::write(dir.path().join(format!("src/{name}.aivl")), src).unwrap();
    }
    dir
}

fn basic(source: &str) -> TempDir {
    project(BASIC, &[("main", source)])
}

fn command(old: &Path, new: &Path, json: bool) -> Output {
    let mut cmd = Command::new(KIT);
    cmd.arg("impact").arg(new).arg("--baseline").arg(old);
    if json {
        cmd.arg("--json");
    }
    cmd.output().unwrap()
}

#[track_caller]
fn checked(old: &TempDir, new: &TempDir) -> Value {
    let out = command(old.path(), new.path(), true);
    assert!(out.status.success(), "{out:?}");
    assert!(out.stderr.is_empty());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["ok"], true);
    assert_eq!(report["verification"], "full");
    report
}

#[test]
fn contracts_and_unassigned_bytes_expand_the_review() {
    let old = basic("main = Nil\n");
    let new = basic("main = Nil\n");
    let same = checked(&old, &new);
    assert_eq!(same["scope"], "unchanged");
    assert_eq!(same["selected"], 0);
    let fallback = |reason: &str| {
        let report = checked(&old, &new);
        assert_eq!(report["scope"], "full");
        assert_eq!(report["reason"], reason);
        assert_eq!(report["selected"], report["total"]);
        assert_eq!(report["roots"], json!([]));
        assert_eq!(report["callers"], json!([]));
    };
    fs::write(new.path().join("src/main.aivl"), "main = Nil\n\n").unwrap();
    fallback("declarations");
    fs::write(new.path().join("src/main.aivl"), "main = 0\n").unwrap();
    fallback("interface");
    fs::write(new.path().join("src/main.aivl"), "main = Nil\n").unwrap();
    fs::write(new.path().join("aiv.toml"), format!("{BASIC}\n")).unwrap();
    fallback("manifest");
    fs::write(new.path().join("aiv.toml"), BASIC).unwrap();
    fs::create_dir(new.path().join("infra")).unwrap();
    fs::write(
        new.path().join("infra/entities.aivl"),
        include_str!("../../../examples/entities/infra/entities.aivl"),
    )
    .unwrap();
    fallback("infrastructure");
    fs::write(
        new.path().join("product.toml"),
        include_str!("../../../examples/review/product.toml"),
    )
    .unwrap();
    fallback("product");
}

#[test]
fn private_edits_and_cycles_use_resolved_names() {
    let manifest = "entry=\"main\"\n[modules.main]\nimports=[\"rules\"]\nexports=[\"main\"]\n[modules.rules]\nexports=[\"run\"]\n";
    let main = "main = rules.run(4) + cutoff\ncutoff = 0\n";
    let rules = "cutoff = 3\nwalk n =\n  n > cutoff -> walk(n - 1)\n  _ -> n\nrun n = walk(n)\n";
    let old = project(manifest, &[("main", main), ("rules", rules)]);
    let new = project(
        manifest,
        &[("main", main), ("rules", &rules.replace("3", "1"))],
    );
    let report = checked(&old, &new);
    assert_eq!(report["roots"], json!(["rules.cutoff"]));
    assert_eq!(
        report["callers"],
        json!(["main.main", "rules.run", "rules.walk"])
    );
    assert_eq!(report["selected"], 4);
    assert_eq!(report["total"], 5);
}

#[test]
fn callbacks_in_flow_and_inspect_are_dependencies() {
    let stream = |s: &str| {
        project(
            include_str!("../../../examples/stream/aiv.toml"),
            &[("main", s)],
        )
    };
    let src = include_str!("../../../examples/stream/src/main.aivl");
    let report = checked(
        &stream(src),
        &stream(&src.replace("stock >= 50", "stock >= 51")),
    );
    assert_eq!(report["roots"], json!(["main.gate"]));
    assert_eq!(report["callers"], json!(["main.main"]));
    let reserve = |s: &str| {
        project(
            include_str!("../../../examples/protocol/aiv.toml"),
            &[
                (
                    "domain",
                    include_str!("../../../examples/protocol/src/domain.aivl"),
                ),
                ("reserve", s),
            ],
        )
    };
    let src = include_str!("../../../examples/protocol/src/reserve.aivl");
    let report = checked(&reserve(src), &reserve(&src.replace("<= 8", "<= 9")));
    assert_eq!(report["roots"], json!(["reserve.valid"]));
    assert_eq!(report["callers"], json!(["reserve.main"]));
}

// Only for old editions. The one syntax has no function without a name.
#[test]
fn gone_an_anonymous_callback_of_inspect_is_a_dependency() {
    let reserve = |s: &str| {
        project(
            include_str!("../../../examples/protocol/aiv.toml"),
            &[
                (
                    "domain",
                    include_str!("../../../examples/protocol/src/domain.aivl"),
                ),
                ("reserve", s),
            ],
        )
    };
    let source = include_str!("../../../examples/protocol/src/reserve.aivl");
    let src = source.replace("inspect(t,valid)", "inspect(t,fn(r){ valid(r) })");
    let report = checked(&reserve(&src), &reserve(&src.replace("<= 8", "<= 9")));
    assert_eq!(report["roots"], json!(["reserve.valid"]));
    assert_eq!(report["callers"], json!(["reserve.main"]));
}

#[test]
fn case_rows_and_tuple_reads_are_edges() {
    let manifest = format!("{BASIC}grants=['Abort']\n");
    let make = |s: &str| project(&manifest, &[("main", s)]);
    let src = r#"main = case sample.0
  Ok(value) -> value
  Error(Nil) -> message
sample = #(Ok("one"), Nil)
message = "Missing sample""#;
    let old = make(src);
    for (before, after, operation) in [
        ("Ok(\"one\")", "Ok(\"two\")", "main.sample"),
        ("Missing sample", "Empty", "main.message"),
    ] {
        let report = checked(&old, &make(&src.replace(before, after)));
        assert_eq!(report["roots"], json!([operation]));
        assert_eq!(report["callers"], json!(["main.main"]));
    }
}

// Only for old editions. The one syntax has no import lines and no assert.
#[test]
fn gone_import_aliases_and_assert_messages_are_edges() {
    let manifest = "entry=\"main\"\n[modules.main]\nimports=[\"rules\"]\nexports=[\"main\"]\n[modules.rules]\nexports=[\"run\"]\n";
    let main = "import rules as r\nfn cutoff() { 0 }\npub pure main() { r.run(4) + cutoff() }\n";
    let rules = "fn cutoff() { 3 }\nfn walk(n) { case n > cutoff() { True -> walk(n-1) False -> n } }\npub pure run(n) { walk(n) }\n";
    let make = |rules: &str| project(manifest, &[("main", main), ("rules", rules)]);
    let report = checked(&make(rules), &make(&rules.replace("3", "1")));
    assert_eq!(report["roots"], json!(["rules.cutoff"]));
    assert_eq!(
        report["callers"],
        json!(["main.main", "rules.run", "rules.walk"])
    );

    let manifest = format!("{BASIC}grants=['Abort']\n");
    let make = |s: &str| project(&manifest, &[("main", s)]);
    let src = r#"main!Abort = {
  let assert Ok(value) = sample().0 as message()
  value
}
sample = #(Ok(1), Nil)
message = "Missing sample""#;
    let report = checked(&make(src), &make(&src.replace("Missing sample", "Empty")));
    assert_eq!(report["roots"], json!(["main.message"]));
    assert_eq!(report["callers"], json!(["main.main"]));
}

#[test]
fn generated_transition_positions_never_select_a_subset() {
    let inventory = include_str!("../../../examples/transfer/src/inventory.aivl");
    let make = |body: &str| {
        project(
            include_str!("../../../examples/transfer/aiv.toml"),
            &[
                (
                    "main",
                    include_str!("../../../examples/transfer/src/main.aivl"),
                ),
                ("inventory", body),
            ],
        )
    };
    let report = checked(
        &make(inventory),
        &make(&inventory.replace("stop 11", "stop 14")),
    );
    assert_eq!(report["scope"], "full");
    assert_eq!(report["reason"], "generated");
}

#[test]
fn generated_trace_offsets_move_even_with_identical_source_in_the_traced_body() {
    let manifest = format!("{BASIC}imports=[\"aiv/observe\"]\ngrants=[\"Trace\"]\n");
    let make = |s: &str| project(&manifest, &[("main", s)]);
    let src = "other = 1\nmain!Trace = trace(42)\n";
    let report = checked(&make(src), &make(&src.replace("1", "100")));
    assert_eq!(report["roots"], json!(["main.main", "main.other"]));
    assert_eq!(report["callers"], json!([]));
}

#[test]
fn invalid_inputs_fail_without_source_paths_literals_or_diagnostic_excerpts() {
    let private_text = "unpublished_test_value";
    let valid = basic("main = \"ok\"\n");
    let invalid = basic(&format!("main = {private_text}()\n"));
    let revised = basic(&format!("main = \"{private_text}\"\n"));
    for machine in [false, true] {
        let good = command(valid.path(), revised.path(), machine);
        assert!(good.status.success());
        assert!(!String::from_utf8_lossy(&good.stdout).contains(private_text));
        for (old, new) in [(&valid, &invalid), (&invalid, &valid)] {
            let failed = command(old.path(), new.path(), machine);
            assert!(!failed.status.success());
            assert!(failed.stdout.is_empty());
            let err = String::from_utf8(failed.stderr).unwrap();
            assert!(err.contains("D005"), "{err}");
            assert!(!err.contains(private_text));
            assert!(!err.contains(invalid.path().to_str().unwrap()));
            if machine {
                assert_eq!(serde_json::from_str::<Value>(&err).unwrap()["ok"], false);
            }
        }
    }
}

#[test]
fn identical_generated_code_can_represent_a_revised_decision() {
    let deploy = |source: &str| {
        let directory = tempdir().unwrap();
        let file = directory.path().join("input.toml");
        fs::write(&file, source).unwrap();
        let dest = directory.path().join("service");
        let preview = Command::new(KIT).arg("derive").arg(&file).output().unwrap();
        assert!(preview.status.success(), "{preview:?}");
        let result: Value = serde_json::from_slice(&preview.stdout).unwrap();
        let generated = Command::new(KIT)
            .arg("derive")
            .arg(&file)
            .args([
                "--revision",
                result["revision"].as_str().unwrap(),
                "--output",
            ])
            .arg(&dest)
            .output()
            .unwrap();
        assert!(generated.status.success(), "{generated:?}");
        (directory, dest)
    };
    let product = include_str!("../../../examples/review/product.toml");
    let (_old, a) = deploy(product);
    let (_new, b) = deploy(&product.replace("Only publish", "Please only publish"));
    let compare = || {
        let out = command(&a, &b, true);
        assert!(out.status.success(), "{out:?}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["scope"], "full");
        assert_eq!(report["reason"], "decision");
    };
    compare();
    fs::remove_file(b.join("decision.json")).unwrap();
    compare();
}

#[test]
fn reject_oversized_or_linked_decisions_without_reading_them_as_source() {
    let old = basic("main = Nil\n");
    let new = basic("main = Nil\n");
    let file = new.path().join("decision.json");
    fs::write(&file, format!("{{}}{}", " ".repeat(4095))).unwrap();
    let rejected = || {
        let out = command(old.path(), new.path(), true);
        assert!(!out.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stderr).unwrap()["code"],
            "D005"
        );
    };
    rejected();
    #[cfg(unix)]
    {
        fs::remove_file(&file).unwrap();
        let target = old.path().join("decision.json");
        fs::write(&target, "{}").unwrap();
        std::os::unix::fs::symlink(target, file).unwrap();
        rejected();
    }
}

#[test]
fn malformed_metadata_never_falls_back_to_an_empty_report() {
    let old = basic("main = Nil\n");
    for path in ["product.toml", "infra/entities.aivl", "decision.json"] {
        let new = basic("main = Nil\n");
        let file = new.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "unpublished_test_value").unwrap();
        let out = command(old.path(), new.path(), true);
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        let error = String::from_utf8(out.stderr).unwrap();
        assert!(!error.contains("unpublished_test_value"));
        assert_eq!(
            serde_json::from_str::<Value>(&error).unwrap()["code"],
            "D005"
        );
    }
}

#[test]
fn overflow_requests_full_review_instead_of_truncating_the_callers() {
    let src = format!(
        "main = step\nstep = 1\n{}",
        (0..32)
            .map(|i| format!("review{i} = step\n"))
            .collect::<String>()
    );
    let report = checked(&basic(&src), &basic(&src.replace("step = 1", "step = 2")));
    assert_eq!(report["scope"], "full");
    assert_eq!(report["reason"], "limit");
    assert_eq!(report["selected"], 34);
    assert_eq!(report["callers"], json!([]));
}

// The synthetic project in the research note has 32 functions with the
// same signature, two policy sources, a caller and a JSON observation entry.
const RULES: &str = r#"minimum = 2
title_enabled = True
evaluate f = visible(f)
can_read f Facts = f.owner || f.editor || f.member
can_preview f Facts = f.editor || f.owner
can_edit f Facts = f.owner && current(f)
can_review f Facts = f.editor && !f.owner
current f Facts = f.current
can_vote f = can_review(f) && current(f)
approved f Facts = f.count >= minimum
ready f = approved(f) && can_vote(f)
recover f = can_review(f) && f.receipt
commit f = ready(f) && !f.receipt
visible f = commit(f) || recover(f)
pending f = commit(f) && f.follower
dispatch f = pending(f) && !f.optout
backlog f = pending(f) && f.optout
notify_owner f = dispatch(f) && f.owner
private_address f Facts = f.owner
editor_content f = can_preview(f) && current(f)
title f = can_read(f) && title_enabled || f.owner
subject f = title(f) && f.follower
title_export f = title(f) && f.editor
edition_badge f = can_read(f) && !current(f)
read_receipt f = recover(f) || f.owner && f.receipt
revoked f = !can_read(f) && f.receipt
subscribe f = can_read(f) && !f.follower
unsubscribe f Facts = f.follower && can_read(f)
remove f Facts = f.owner && !f.current && !f.receipt
archivable f Facts = f.receipt && current(f)
can_report f = can_read(f) && !f.owner
show_votes f = can_review(f) || f.owner
eligible_follower f Facts = f.follower && !f.optout && can_read(f)
late_reply f Facts = f.receipt && !f.current
needs_review f = current(f) && f.count == 0
"#;

fn graph(rules: &str) -> TempDir {
    let exported = rules
        .lines()
        .skip(2)
        .map(|s| s.split_once(' ').unwrap().0)
        .collect::<Vec<_>>();
    let manifest = format!(
        r#"entry = "main"
[modules.main]
exports = ["main"]
imports = ["aiv/json","domain","review"]
[modules.review]
exports = {}
imports = ["domain"]
[modules.domain]
exports = []
"#,
        json!(exported)
    );
    let domain = "Facts(count Int, owner Bool, editor Bool, member Bool, receipt Bool, current Bool, follower Bool, optout Bool)\n";
    let mut driver = "main r =\n  let i = r@n(0)\n  let x = Facts(count: i % 5".to_string();
    let flags = [
        "owner", "editor", "member", "receipt", "current", "follower", "optout",
    ];
    for (shift, flag) in flags.iter().enumerate() {
        driver.push_str(&format!(", {flag}: i / {} % 2 == 1", 5 << shift));
    }
    let calls = exported[1..]
        .iter()
        .map(|op| format!("{op}:review.{op}(x)"));
    let calls = calls.collect::<Vec<_>>().join(",");
    driver.push_str(&format!(")\n  #{{{calls}}}\n"));
    project(
        &manifest,
        &[("domain", domain), ("main", &driver), ("review", rules)],
    )
}

fn answers(dir: &TempDir) -> Vec<Value> {
    use std::{io::Write, process::Stdio};
    // A regular file keeps the observer independent of OS pipe capacity.
    let mut input = tempfile::NamedTempFile::new().unwrap();
    for n in 0..640 {
        writeln!(input, "{}", json!({"n":n})).unwrap();
    }
    let out = Command::new(KIT)
        .arg("run")
        .arg(dir.path())
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .stdin(Stdio::from(input.reopen().unwrap()))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let rows = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 640);
    assert!(rows.iter().all(|r| r.as_object().unwrap().len() == 32));
    rows
}

#[test]
fn the_32_call_experiment_keeps_every_observed_difference_including_unrelated_edits() {
    use std::collections::BTreeSet;
    let token_count = |s: &str| tiktoken_rs::o200k_base_singleton().encode_ordinary(s).len();
    let before = graph(RULES);
    let discovered = Command::new(KIT)
        .args(["discover", "review.evaluate"])
        .arg(before.path())
        .args(["--args", "f", "--to", "Bool"])
        .output()
        .unwrap();
    assert!(discovered.status.success(), "{discovered:?}");
    let inventory = String::from_utf8(discovered.stdout).unwrap();
    assert_eq!(inventory.lines().count(), 32);
    let full = token_count(&inventory);
    assert_eq!(full, 214);
    let reference = answers(&before);
    let quorum = RULES.replace("minimum = 2", "minimum = 3");
    let restrict = |s: &str| s.replace("title_enabled = True", "title_enabled = False");
    let drift = quorum.replace("f.receipt && !f.current", "f.receipt || !f.current");
    for (name, src, selected, changed, differences) in [
        ("quorum", quorum.clone(), 8, 7, 168),
        ("title", restrict(RULES), 3, 3, 520),
        ("both", restrict(&quorum), 11, 10, 688),
        ("drift", drift, 9, 8, 488),
    ] {
        let after = graph(&src);
        let report = checked(&before, &after);
        assert_eq!(report["scope"], "callers", "{report}");
        assert_eq!(report["total"], 36);
        let chosen = report["roots"]
            .as_array()
            .unwrap()
            .iter()
            .chain(report["callers"].as_array().unwrap())
            .map(|s| s.as_str().unwrap())
            .collect::<BTreeSet<_>>();
        let mut compact = String::new();
        let mut observed = BTreeSet::new();
        let mut count = 0;
        let actual = answers(&after);
        for line in inventory.lines() {
            let op = line.split_once('(').unwrap().0;
            let key = format!("review.{op}");
            if chosen.contains(key.as_str()) {
                compact.push_str(line);
                compact.push('\n');
            }
            for (r, s) in reference.iter().zip(&actual) {
                assert!(r[op].is_boolean() && s[op].is_boolean());
                if r[op] != s[op] {
                    assert!(chosen.contains(key.as_str()), "missed {key} under {name}");
                    observed.insert(op);
                    count += 1;
                }
            }
        }
        assert_eq!(compact.lines().count(), selected);
        assert_eq!(observed.len(), changed);
        assert_eq!(count, differences);
        let text = command(before.path(), after.path(), false);
        assert!(text.status.success());
        let human = token_count(std::str::from_utf8(&text.stdout).unwrap());
        let machine = token_count(&format!("{report}\n"));
        eprintln!(
            "{name} candidates={selected}/32 changed={changed} answers={count} signatures={}/{} text={human} json={machine}",
            token_count(&compact),
            full
        );
    }
}
