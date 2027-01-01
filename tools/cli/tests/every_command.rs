//! A project goes through every command of this Kit, and each one ends as its step says.
//! A new command fails here until it has a step. `cargo test` runs this for the features of one Kit, so
//! the console, server, native and JavaScript Kits each have their own list.
mod projects;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::tempdir;

const POLICY: &str = "entry = 'main'
[modules.main]
exports = ['main', 'allow']
imports = ['aiv/console', 'domain']
calls = []
grants = ['Print']
[modules.domain]
exports = []
";
const SOURCES: (&str, &str) = (
    "Role = Owner | Guest\n",
    "main!Print = Owner,False |> allow name print\nname ok =\n  ok -> \"yes\"\n  _ -> \"no\"\nallow role paid = case role\n  Owner -> True\n  Guest -> paid\n",
);

fn kit(root: &Path, args: &[&str], input: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
    // Nothing here reaches a database, a socket or a container.
    for name in ["AIV_DATABASE_URL", "AIV_KEY_FILE"] {
        command.env_remove(name);
    }
    let bin = root.join("../bin");
    let path = std::env::var("PATH").unwrap();
    let mut child = command
        .current_dir(root)
        .args(args)
        .env("ERL_FLAGS", "+S 1")
        // A declaration, so that bundle, deploy and evidence go on.
        .env("AIV_PRIVATE_TERMS", "none")
        .env("PATH", format!("{}:{path}", bin.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let _ = stdin.write_all(input.as_bytes());
    drop(stdin);
    child.wait_with_output().unwrap()
}

/// How a command ended, without the text that follows the edition.
fn ended(out: &Output) -> String {
    // Clap refuses wrong arguments with 2, which would prove nothing.
    assert_ne!(out.status.code(), Some(2), "{out:?}");
    if out.status.success() {
        return "ok".into();
    }
    let said = String::from_utf8_lossy(&out.stderr);
    match serde_json::from_str::<Value>(&said) {
        Ok(d) => d["code"].as_str().unwrap_or("no code").to_owned(),
        Err(_) => said.split(' ').next().unwrap_or_default().to_owned(),
    }
}

/// Each command with its arguments and its input, and how it ends without a database.
type Step<'a> = (&'a str, &'a [&'a str], &'a str, &'a str);

const CONSOLE: &[Step] = &[
    ("check", &[], "", "ok"),
    ("check-gleam", &[], "", "A004"),
    ("check-private", &["src"], "", "ok"),
    ("context", &["main", "--types"], "", "ok"),
    ("describe", &["main.allow"], "", "ok"),
    ("discover", &["main.allow", "--all"], "", "ok"),
    ("discover", &["main.allow", "--name", "Owner"], "", "ok"),
    ("teach", &["main.allow"], "", "ok"),
    ("focus", &["main.allow"], "", "ok"),
    ("ticket", &["main.allow"], "", "ok"),
    ("fill", &["main.allow"], "paid", "ok"),
    ("inspect", &["--json"], "", "ok"),
    ("impact", &["--against", "."], "", "ok"),
    ("protocol", &[], "", "L001"),
    ("repair", &[], "", "ok"),
    ("generate", &[], "", "I000"),
    ("prepare", &["--plan"], "", "ok"),
    ("build", &[], "", "ok"),
    ("run", &[], "", "ok"),
    // The program has no page.
    ("judge", &[], "", "Y010"),
    ("walk", &[], "", "Y010"),
    // A folder without a design. No browser starts for it.
    ("compare", &["src"], "", "Y023"),
    ("dev", &[], "", "P425"),
    ("evidence", &["."], "", "ok"),
    // No project here has contracts, so one lists a new form and the other finds none.
    ("form", &["outbound/shop"], "", "ok"),
    ("contract", &["fill", "shop"], "", "U013"),
    ("witness", &["main.allow", "--against", "."], "", "ok"),
];

const SERVICE: &[Step] = &[
    ("check", &[], "", "ok"),
    ("teach", &["project.create"], "", "ok"),
    ("inspect", &["--web"], "", "ok"),
    ("prepare", &["--plan"], "", "ok"),
    ("deploy", &["--postgres", "twin", "--dry-run"], "", "ok"),
    ("dispatch", &["--postgres", "twin"], "", "Q501"),
    (
        "grants",
        &["--postgres", "twin", "--expect", "1"],
        "",
        "P403",
    ),
    (
        "people",
        &["remove", "bob", "--postgres", "twin"],
        "",
        "P430",
    ),
    ("audit", &["--postgres", "twin"], "", "P403"),
    (
        "repartition",
        &[".", ".", "--postgres", "a", "--into", "b", "--expect", "1"],
        "",
        "P426",
    ),
    ("rebalance", &["--postgres", "twin"], "", "P401"),
    (
        "placement",
        &["--postgres", "twin", "--key", "k"],
        "",
        "P401",
    ),
    (
        "migrate",
        &["--postgres", "twin"],
        "",
        "P402",
    ),
    ("key", &["new", "../root.key", "--postgres", "twin"], "", "ok"),
    ("serve", &["--postgres", "twin"], "", "I004"),
    ("provision", &["--postgres", "twin"], "{}", "P410"),
    ("bundle", &["--out", "dist"], "", "ok"),
    (
        "check-rule",
        &["--cases", "../cases.json", "--against", "../approved"],
        "",
        "ok",
    ),
    ("check-targets", &["--cases", "../cases.json"], "", "N007"),
];

/// These read no project, or a test below gives them one.
const OTHERS: &[&str] = &[
    "advise", "derive", "reading", "help", "new", "single", "decide", "compose", "skeleton",
];

fn commands() -> BTreeSet<String> {
    let dir = tempdir().unwrap();
    let help = kit(dir.path(), &["--help"], "").stdout;
    let help = String::from_utf8(help).unwrap();
    let (_, list) = help.split_once("Commands:\n").unwrap();
    let (list, _) = list.split_once("\n\n").unwrap();
    let names = list
        .lines()
        .filter_map(|line| line.split_whitespace().next());
    names.map(str::to_owned).collect()
}

fn project(kind: &str) -> tempfile::TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("bin")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/usr/bin/false", dir.path().join("bin/docker")).unwrap();
    fs::copy(
        "tests/fixtures/rule_records.json",
        dir.path().join("cases.json"),
    )
    .unwrap();
    let root = dir.path().join("app");
    if kind == "records" {
        let out = kit(&dir.path().join("bin"), &["new", "app", "--records"], "");
        assert!(out.status.success(), "{out:?}");
        fs::rename(dir.path().join("bin/app"), &root).unwrap();
        // The rule is compared with a separate copy of the approved project.
        let approved = dir.path().join("approved");
        fs::create_dir_all(approved.join("src")).unwrap();
        for file in ["aiv.toml", "src/domain.aivl", "src/project.aivl"] {
            fs::copy(root.join(file), approved.join(file)).unwrap();
        }
        projects::copy(&root.join("contracts"), &approved.join("contracts"));
        return dir;
    }
    let (domain, main) = SOURCES;
    fs::create_dir_all(root.join("src")).unwrap();
    projects::modules(&root, &POLICY);
    fs::write(root.join("src/domain.aivl"), domain).unwrap();
    fs::write(root.join("src/main.aivl"), main).unwrap();
    dir
}

#[test]
fn every_command_ends_as_its_step_says() {
    let known = commands();
    let mut covered: BTreeSet<_> = OTHERS.iter().map(|name| name.to_string()).collect();
    let mut wrong = Vec::new();
    for (kind, steps) in [("console", CONSOLE), ("records", SERVICE)] {
        let dir = project(kind);
        let root = dir.path().join("app");
        for (command, args, input, expected) in steps {
            if !known.contains(*command) {
                continue;
            }
            covered.insert((*command).to_owned());
            let end = ended(&kit(&root, &[&[*command], *args].concat(), input));
            // Only the server Kit holds the server.
            let server = cfg!(feature = "server") || end != "X107";
            if server && end != *expected {
                wrong.push(format!("{command} {args:?} · {end} · {expected}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let missing: Vec<_> = known.difference(&covered).collect();
    assert!(missing.is_empty(), "no step for {missing:?}");
}

#[test]
fn what_a_command_writes_checks_as_it_stands() {
    let dir = project("console");
    let root = dir.path().join("app");
    let base = kit(&root, &["ticket", "main.allow"], "").stdout;
    let base = serde_json::from_slice::<Value>(&base).unwrap()["base"].clone();
    let review = json!({"operation":"main.allow","baseline_base":base,"parameters":["role","paid"],"allow":[],"deny":[["Guest", true]]});
    fs::write(root.join("review.json"), review.to_string()).unwrap();
    let args = [
        "decide",
        "main.allow",
        "--from",
        ".",
        "--expect",
        "review.json",
    ];
    let preview = kit(&root, &args, "");
    assert!(preview.status.success(), "{preview:?}");
    let preview: Value = serde_json::from_slice(&preview.stdout).unwrap();
    let pin = preview["revision"].as_str().unwrap();
    let next = "../next";
    let out = kit(
        &root,
        &[&args[..], &["--revision", pin, "--output", next]].concat(),
        "",
    );
    assert!(out.status.success(), "{out:?}");
    let next = root.join(next);
    let out = kit(&next, &["check"], "");
    assert!(out.status.success(), "{out:?}");
    let edits = json!([{"operation":"main.allow","base":base,"body":"paid"}]);
    let out = kit(
        &root,
        &["compose", "--allow", "main.allow"],
        &edits.to_string(),
    );
    assert!(out.status.success(), "{out:?}");
    let modules: Value = serde_json::from_slice(&out.stdout).unwrap();
    let main = modules["modules"]["main"].as_str().unwrap();
    fs::write(root.join("src/main.aivl"), main).unwrap();
    let out = kit(&root, &["check"], "");
    assert!(out.status.success(), "{main}\n{out:?}");
}
