//! One definition of a checked project. Every command that reads a project
//! must refuse a tree that `aivk check` refuses. The rows below are compared
//! with `aivk help`, so a new command needs a row before this suite passes.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");

/// Arguments of each command that reads a project. PROJECT is the tree, OTHER
/// a second tree, FILE a small JSON file and FRESH a path that is not there.
const COVERED: &[&str] = &[
    "check PROJECT",
    "check PROJECT --json",
    "repair PROJECT",
    "suggest PROJECT",
    "evidence PROJECT",
    "inspect PROJECT",
    "inspect PROJECT --json",
    "inspect PROJECT --web",
    "inspect PROJECT --crypto",
    "inspect PROJECT --samples",
    "context adapter PROJECT --json",
    "describe adapter.charge PROJECT --json",
    "discover adapter.charge PROJECT --json",
    "teach adapter.charge PROJECT",
    "focus adapter.charge PROJECT",
    "fill adapter.charge PROJECT",
    "ticket adapter.charge PROJECT",
    "compose PROJECT --allow adapter.charge",
    "impact PROJECT --baseline OTHER",
    "impact OTHER --baseline PROJECT",
    "protocol PROJECT --json",
    "witness adapter.charge PROJECT --against PROJECT",
    "check-rule PROJECT --cases FILE",
    "check-targets PROJECT --cases FILE",
    "decide adapter.charge --from PROJECT --expect FILE",
    "generate PROJECT",
    "prepare PROJECT --plan",
    "build PROJECT",
    "bundle PROJECT --out FRESH",
    "run PROJECT",
    "serve PROJECT",
    "dev PROJECT",
    "deploy PROJECT --postgres pay --dry-run",
    "grants PROJECT --postgres pay --expect 1",
    "migrate PROJECT --postgres pay --from FILE",
    "rebalance PROJECT --postgres pay",
    "placement PROJECT --postgres pay --key k",
    "provision PROJECT --postgres pay",
    "repartition PROJECT OTHER --postgres pay --into docs --expect 1",
    "dispatch PROJECT --postgres pay",
];

/// An operator looks at, prepares or stops what is deployed. These send
/// nothing and say nothing about the tree, so a failing sample lets them go on.
const OPERATOR: &[&str] = &[
    "audit PROJECT --postgres pay",
    "grants PROJECT --postgres pay --expect 1 --disable",
    "dispatch PROJECT --postgres pay --status",
    "dispatch PROJECT --postgres pay --stage-only",
    "dispatch PROJECT --postgres pay --install aiv_sender",
    "dispatch PROJECT --postgres pay --cancel aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
];

/// These read no Aiv project, so there is no tree to call fine.
const OUTSIDE: &[(&str, &str)] = &[
    ("advise", "a product specification"),
    (
        "derive",
        "a specification and the project generated from it",
    ),
    ("reading", "a request and its replies"),
    ("single", "one module on stdin"),
    ("new", "nothing, it writes a new project"),
    (
        "check-gleam",
        "Gleam sources, which declare no outbound call",
    ),
    ("help", "nothing"),
];

/// The payments example with one recorded reply that names a field.
fn tree(field: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let example = Path::new("../../examples/payments");
    for name in ["src", "samples"] {
        fs::create_dir(dir.path().join(name)).unwrap();
    }
    for entry in fs::read_dir(example.join("src")).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), dir.path().join("src").join(entry.file_name())).unwrap();
    }
    let recorded = fs::read_to_string(example.join("samples/gateway.toml")).unwrap();
    let samples = recorded.replace(
        "\"status\":\"succeeded\"",
        &format!("\"{field}\":\"succeeded\""),
    );
    assert_eq!(samples == recorded, field == "status");
    let replies = samples.matches("\nexpect = ").count();
    let digest: String = Sha256::digest(samples.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let manifest: String = fs::read_to_string(example.join("aiv.toml"))
        .unwrap()
        .lines()
        .map(|line| match line.starts_with("samples = ") {
            true => {
                format!("samples = {{ replies = {replies}, sha256 = \"{digest}\" }}\n")
            }
            false => format!("{line}\n"),
        })
        .collect();
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    fs::write(dir.path().join("samples/gateway.toml"), samples).unwrap();
    dir
}

/// Exit status and both streams of one row.
fn output(row: &str, project: &Path, other: &Path) -> (bool, String, String) {
    let scratch = tempdir().unwrap();
    let file = scratch.path().join("input.json");
    fs::write(&file, "[]").unwrap();
    let args = row.split(' ').map(|arg| match arg {
        "PROJECT" => project.into(),
        "OTHER" => other.into(),
        "FILE" => file.clone(),
        "FRESH" => scratch.path().join("fresh"),
        _ => arg.into(),
    });
    let mut command = Command::new(KIT);
    command.args(args);
    for name in [
        "GATEWAY_KEY",
        "AIV_DATABASE_URL",
        "AIV_ADMIN_DATABASE_URL",
        "AIV_DISPATCH_DATABASE_URL",
        "AIV_PAYMENTS_KEY",
        "AIV_DISPATCH_KEY",
    ] {
        command.env_remove(name);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Only compose needs the fingerprint that repair prints for any tree.
    let input = if row.starts_with("compose") {
        let (_, report, _) = output("repair PROJECT", project, other);
        let report: Value = serde_json::from_str(&report).unwrap();
        format!(
            r#"[{{"operation":"adapter.charge","base":{},"body":"p"}}]"#,
            report["base"]
        )
    } else {
        "p".into()
    };
    // A command that refuses first may close its input.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let out = child.wait_with_output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into(),
        String::from_utf8_lossy(&out.stderr).into(),
    )
}

fn commands() -> BTreeSet<String> {
    let out = Command::new(KIT).arg("help").output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let list = text.split("Commands:\n").nth(1).unwrap();
    list.lines()
        .take_while(|line| line.starts_with("  "))
        .filter(|line| !line.starts_with("   "))
        .map(|line| line.split_whitespace().next().unwrap().into())
        .collect()
}

fn command(row: &str) -> &str {
    row.split(' ').next().unwrap()
}

/// Run the rows on a few threads and collect what is wrong with each.
fn wrong(rows: &[&str], judge: impl Fn(&str) -> Option<String> + Sync) -> Vec<String> {
    let known = commands();
    let rows: Vec<_> = rows
        .iter()
        .filter(|row| known.contains(command(row)))
        .collect();
    std::thread::scope(|scope| {
        let judge = &judge;
        let running: Vec<_> = rows
            .chunks(rows.len().div_ceil(4))
            .map(|part| scope.spawn(move || part.iter().filter_map(|row| judge(row)).collect()))
            .collect();
        running
            .into_iter()
            .flat_map(|part| -> Vec<String> { part.join().unwrap() })
            .collect()
    })
}

#[test]
fn every_command_has_a_row() {
    let rows: BTreeSet<String> = COVERED
        .iter()
        .chain(OPERATOR)
        .map(|row| command(row).into())
        .chain(OUTSIDE.iter().map(|(name, _)| (*name).into()))
        .collect();
    let missing: Vec<_> = commands().difference(&rows).cloned().collect();
    assert!(
        missing.is_empty(),
        "Add a row for {missing:?}. A command that reads a project belongs in COVERED."
    );
}

/// `impact` keeps the content of both trees out of its report and says only
/// that one of them does not check.
fn names_it(text: &str) -> bool {
    text.contains("N104") || text.contains("D005")
}

#[test]
fn no_command_accepts_a_tree_that_check_refuses() {
    let (failing, passing) = (tree("state"), tree("status"));
    let accepted = wrong(COVERED, |row| {
        let (ok, out, err) = output(row, failing.path(), passing.path());
        let fine = out.contains("\"ok\":true") || out.starts_with("OK");
        (ok || fine || !names_it(&(out + &err))).then(|| format!("{row} · {err}"))
    });
    assert!(accepted.is_empty(), "{}", accepted.join("\n"));
    // The rows reach their command: only the sample stopped them.
    let stopped = wrong(COVERED, |row| {
        let (_, out, err) = output(row, passing.path(), passing.path());
        names_it(&(out + &err)).then(|| row.into())
    });
    assert!(stopped.is_empty(), "{}", stopped.join("\n"));
}

#[test]
fn a_failing_sample_does_not_lock_an_operator_out() {
    let (failing, passing) = (tree("state"), tree("status"));
    let wrong = wrong(OPERATOR, |row| {
        let (ok, out, err) = output(row, failing.path(), passing.path());
        // Without a database each one stops there, and says so.
        (ok || (out + &err).contains("N104")).then(|| format!("{row} · {err}"))
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
