//! An Edition 5 project goes through every command of this Kit, and each one ends as it
//! does for the Edition 4 twin. `cargo test` runs this for the features of one Kit, so
//! the console, server, native and JavaScript Kits each have their own list.
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
    thread,
};
use tempfile::tempdir;

const POLICY: &str = "entry = 'main'
[modules.main]
exports = ['main', 'allow']
imports = ['aiv/console', 'domain']
grants = ['Print']
[modules.domain]
exports = []
";
const FOUR: (&str, &str) = (
    "pub type Role { Owner Guest }\n",
    "main!Print = domain.Owner,False |> allow name ~p\nname ok:Bool =\n  ok -> \"yes\"\n  _ -> \"no\"\nallow role:domain.Role paid:Bool = case role\n  domain.Owner -> True\n  domain.Guest -> paid\n",
);
const FIVE: (&str, &str) = (
    "Role = Owner | Guest\n",
    "main!Print = Owner,False |> allow name print\nname ok =\n  ok -> \"yes\"\n  _ -> \"no\"\nallow role paid = case role\n  Owner -> True\n  Guest -> paid\n",
);

fn kit(root: &Path, args: &[&str], input: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
    // Nothing here reaches a database, a socket or a container.
    for name in ["AIV_DATABASE_URL", "AIV_RECORDS_KEY", "AIV_TASKS_KEY"] {
        command.env_remove(name);
    }
    let bin = root.join("../bin");
    let path = std::env::var("PATH").unwrap();
    let mut child = command
        .current_dir(root)
        .args(args)
        .env("ERL_FLAGS", "+S 1")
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
    ("context", &["main", "--types"], "", "ok"),
    ("describe", &["main.allow"], "", "ok"),
    ("discover", &["main.allow", "--all"], "", "ok"),
    ("discover", &["main.allow", "--name", "Owner"], "", "ok"),
    ("teach", &["main.allow"], "", "ok"),
    ("focus", &["main.allow"], "", "ok"),
    ("ticket", &["main.allow"], "", "ok"),
    ("fill", &["main.allow"], "paid", "ok"),
    ("inspect", &["--json"], "", "ok"),
    ("impact", &["--baseline", "."], "", "ok"),
    ("protocol", &[], "", "L001"),
    ("suggest", &[], "", "ok"),
    ("repair", &[], "", "ok"),
    ("generate", &[], "", "I000"),
    ("prepare", &["--plan"], "", "ok"),
    ("build", &[], "", "ok"),
    ("run", &[], "", "ok"),
    ("dev", &[], "", "P425"),
    ("evidence", &["."], "", "ok"),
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
        &["--postgres", "twin", "--from", "aiv.toml"],
        "",
        "P401",
    ),
    ("serve", &["--postgres", "twin"], "", "I004"),
    ("provision", &["--postgres", "twin"], "{}", "P410"),
    ("bundle", &["--out", "dist"], "", "ok"),
    (
        "check-rule",
        &["--cases", "../cases.json", "--against", "../approved-NAME"],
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

fn twins(kind: &str) -> tempfile::TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("bin")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/usr/bin/false", dir.path().join("bin/docker")).unwrap();
    fs::copy(
        "tests/fixtures/rule_records.json",
        dir.path().join("cases.json"),
    )
    .unwrap();
    for (name, edition, (domain, main)) in [("four", "4", FOUR), ("five", "5", FIVE)] {
        if kind == "records" {
            let args = ["new", name, "--records", "--edition", edition];
            let out = kit(&dir.path().join("bin"), &args, "");
            assert!(out.status.success(), "{out:?}");
            let root = dir.path().join(name);
            fs::rename(dir.path().join("bin").join(name), &root).unwrap();
            // The rule is compared with a separate copy of the approved project.
            let approved = dir.path().join(format!("approved-{name}"));
            fs::create_dir_all(approved.join("src")).unwrap();
            for file in ["aiv.toml", "src/domain.aivl", "src/project.aivl"] {
                fs::copy(root.join(file), approved.join(file)).unwrap();
            }
            continue;
        }
        let root = dir.path().join(name);
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(
            root.join("aiv.toml"),
            format!("edition = {edition}\n{POLICY}"),
        )
        .unwrap();
        fs::write(root.join("src/domain.aivl"), domain).unwrap();
        fs::write(root.join("src/main.aivl"), main).unwrap();
    }
    dir
}

#[test]
fn every_command_ends_as_it_does_for_the_edition_4_twin() {
    let known = commands();
    let mut covered: BTreeSet<_> = OTHERS.iter().map(|name| name.to_string()).collect();
    let mut wrong = Vec::new();
    for (kind, steps) in [("console", CONSOLE), ("records", SERVICE)] {
        let dir = twins(kind);
        let steps: Vec<_> = steps.iter().filter(|step| known.contains(step.0)).collect();
        covered.extend(steps.iter().map(|step| step.0.to_owned()));
        // One command after the other in each project. Both projects at the same time.
        let run = |name: &str| -> Vec<String> {
            let root = dir.path().join(name);
            let run = |step: &&Step| {
                let args = step.1.iter().map(|arg| arg.replace("NAME", name));
                let args: Vec<_> = std::iter::once(step.0.to_owned()).chain(args).collect();
                let args: Vec<_> = args.iter().map(String::as_str).collect();
                ended(&kit(&root, &args, step.2))
            };
            steps.iter().map(run).collect()
        };
        let (four, five) = thread::scope(|scope| {
            let four = scope.spawn(|| run("four"));
            let five = scope.spawn(|| run("five"));
            (four.join().unwrap(), five.join().unwrap())
        });
        for (step, (four, five)) in steps.iter().zip(four.iter().zip(&five)) {
            // Only the server Kit holds the server.
            let server = cfg!(feature = "server") || four != "X107";
            if four != five || server && four != step.3 {
                wrong.push(format!("{} {:?} · {four} · {five}", step.0, step.1));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let missing: Vec<_> = known.difference(&covered).collect();
    assert!(missing.is_empty(), "no step for {missing:?}");
}

#[test]
fn what_a_command_writes_checks_in_the_edition_of_the_project() {
    let dir = twins("console");
    for name in ["four", "five"] {
        let root = dir.path().join(name);
        let edition = if name == "four" {
            "edition = 4"
        } else {
            "edition = 5"
        };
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
        assert!(preview.status.success(), "{name} {preview:?}");
        let preview: Value = serde_json::from_slice(&preview.stdout).unwrap();
        let pin = preview["revision"].as_str().unwrap();
        let next = format!("../next-{name}");
        let next = next.as_str();
        let out = kit(
            &root,
            &[&args[..], &["--revision", pin, "--output", next]].concat(),
            "",
        );
        assert!(out.status.success(), "{name} {out:?}");
        let next = root.join(next);
        assert!(
            fs::read_to_string(next.join("aiv.toml"))
                .unwrap()
                .contains(edition)
        );
        let out = kit(&next, &["check"], "");
        assert!(out.status.success(), "{name} {out:?}");
        let edits = json!([{"operation":"main.allow","base":base,"body":"paid"}]);
        let out = kit(
            &root,
            &["compose", "--allow", "main.allow"],
            &edits.to_string(),
        );
        assert!(out.status.success(), "{name} {out:?}");
        let modules: Value = serde_json::from_slice(&out.stdout).unwrap();
        let main = modules["modules"]["main"].as_str().unwrap();
        fs::write(root.join("src/main.aivl"), main).unwrap();
        let out = kit(&root, &["check"], "");
        assert!(out.status.success(), "{name}\n{main}\n{out:?}");
    }
}
