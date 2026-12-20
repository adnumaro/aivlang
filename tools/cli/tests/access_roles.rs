//! Independently written approvals, frozen applications and complete author costs.
//! These are compiler replays. No model, network, driver or credentials are used.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const TASK: &str = "member = [\"title\", \"status\", \"effort\"]\nowner = [\"notes\"]\n";
const SHIPMENT: &str = "member = [\"reference\", \"origin\", \"destination\", \"weight\", \"size\", \"fragile\", \"priority\", \"events\", \"delivery\"]\nowner = [\"notes\"]\n";
const PROJECT: &str = "member = [\"title\", \"sheets\", \"flows\", \"nodes\", \"connections\", \"scenes\", \"layers\", \"pins\"]\nowner = [\"notes\"]\n";

fn kit(path: &Path, args: &[&str], ok: bool) -> String {
    let result = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .env_clear()
        .current_dir(path)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(result.status.success(), ok, "{args:?} {result:?}");
    let (main, other) = if ok {
        (result.stdout, result.stderr)
    } else {
        (result.stderr, result.stdout)
    };
    assert!(other.is_empty());
    String::from_utf8(main).unwrap()
}

fn materialize(name: &str, root: &Path) -> String {
    if name == "tasks" {
        kit(root, &["new", "tasks", "--web"], true);
    } else {
        let src = root.join(name).join("src");
        fs::create_dir_all(&src).unwrap();
        for entry in fs::read_dir(format!("../../examples/{name}/src")).unwrap() {
            let file = entry.unwrap();
            fs::copy(file.path(), src.join(file.file_name())).unwrap();
        }
    }
    let flat = fs::read_to_string(format!("../../examples/{name}/aiv.toml")).unwrap();
    if name != "tasks" {
        return flat;
    }
    let generated = fs::read_to_string(root.join("tasks/aiv.toml")).unwrap();
    let line = flat
        .lines()
        .find(|line| line.starts_with("read = "))
        .unwrap();
    assert!(generated.contains(TASK));
    generated.replace(TASK, &format!("{line}\n"))
}

fn access(config: &str, fields: &str) -> String {
    let (before, rest) = config.split_once("[access]\n").unwrap();
    let (_, after) = rest.split_once("\n[web]").unwrap();
    format!("{before}[access]\n{fields}\n[web]{after}")
}

fn tokens(text: &str) -> [usize; 2] {
    [
        tiktoken_rs::o200k_base_singleton(),
        tiktoken_rs::cl100k_base_singleton(),
    ]
    .map(|encoder| encoder.encode_ordinary(text).len())
}

fn invalid(path: &Path, config: &str, code: &str) -> String {
    fs::write(path.join("aiv.toml"), config).unwrap();
    let error = kit(path, &["check", "--json"], false);
    assert_eq!(
        serde_json::from_str::<Value>(&error).unwrap()["code"],
        code,
        "{error}"
    );
    assert!(!error.contains("private_marker"));
    error
}

#[test]
fn charge_full_contracts_and_conflicting_edits_on_both_encoders() {
    for (name, module, lists) in [
        ("tasks", "task", TASK),
        ("shipments", "shipment", SHIPMENT),
        ("narrative", "project", PROJECT),
        ("documents", "project", PROJECT),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let flat = materialize(name, dir.path());
        let path = dir.path().join(name);
        let grouped = access(&flat, lists);
        let domain = fs::read_to_string(path.join("src/domain.aivl")).unwrap();
        let code = fs::read_to_string(path.join(format!("src/{module}.aivl"))).unwrap();
        let project = |config: &str| tokens(&format!("{config}{domain}{code}"));
        let policy = |config: &str| {
            let (_, rest) = config.split_once("[access]\n").unwrap();
            let (fields, _) = rest.split_once("\n[web]").unwrap();
            format!("[access]\n{fields}")
        };
        let report = |config: &str| {
            fs::write(path.join("aiv.toml"), config).unwrap();
            let expanded = aiv_transition::manifest(config).unwrap().access.unwrap();
            let signature = format!("{module}.main");
            (
                serde_json::to_string(&expanded).unwrap(),
                kit(&path, &["inspect", "--json"], true),
                kit(&path, &["inspect", "--web"], true),
                kit(&path, &["describe", &signature, "--json"], true),
            )
        };
        let approved = report(&flat);
        assert_eq!(approved, report(&grouped), "{name}");
        let policies = [&flat, &grouped].map(|s| tokens(&policy(s)));
        let programs = [&flat, &grouped].map(|s| project(s));
        let expected = match name {
            "tasks" => [[325, 325], [318, 318]],
            "shipments" => [[507, 506], [488, 487]],
            "narrative" => [[1218, 1211], [1202, 1193]],
            "documents" => [[739, 730], [723, 712]],
            _ => unreachable!(),
        };
        assert_eq!(programs, expected);
        // Control for whitespace. None of these names contains spaces.
        let compact = [&flat, &grouped].map(|s| {
            let text = policy(s).replace(' ', "").replace('"', "'");
            tokens(&text)
        });
        println!(
            "{name}: policy {policies:?}, compact {compact:?}, project {programs:?}, expanded JSON {:?}, report {:?}, OpenAPI {:?}",
            tokens(&approved.0),
            tokens(&approved.1),
            tokens(&approved.2)
        );
        for i in 0..2 {
            assert!(programs[1][i] < programs[0][i]);
            assert!(compact[1][i] < compact[0][i]);
            assert_eq!(
                programs[0][i] - programs[1][i],
                policies[0][i] - policies[1][i]
            );
        }
        // Keep the owner approval in both attempts. Repair by restoring
        // exactly the affected line, including its terminating newline.
        for (config, prefix, insert, reason) in [
            (&flat, "read = { ", "notes = \"member\", ", "A000"),
            (&grouped, "member = [", "\"notes\", ", "P427"),
        ] {
            let bad = config.replacen(prefix, &format!("{prefix}{insert}"), 1);
            let error = invalid(&path, &bad, reason);
            if reason == "P427" {
                assert!(error.contains("access.owner") && error.contains("access.member"));
            }
            let line = config.lines().find(|s| s.starts_with(prefix)).unwrap();
            let rejected = project(&bad);
            let diagnostic = tokens(&error);
            let repair = tokens(&format!("{line}\n"));
            let total = [0, 1].map(|i| rejected[i] + diagnostic[i] + repair[i]);
            println!(
                "{name} {reason}: rejected {rejected:?} error {diagnostic:?} repair {repair:?} total {total:?}"
            );
        }
    }
}

#[test]
fn all_four_field_policies_preserve_each_approval_even_for_role_named_fields() {
    use std::collections::BTreeMap;
    // Omitted, or one of three explicit roles with or without a SQL copy.
    // These are parser inputs only. The typed checks run on the services above.
    let fields = ["owner", "editor", "member", "sql_plaintext"];
    let manifest = |declaration: &str| {
        let input = format!("edition=4\nentry='app'\n[modules.app]\n[access]\n{declaration}");
        aiv_transition::manifest(&input)
            .unwrap()
            .access
            .unwrap()
            .read
    };
    for mut n in 0..7_usize.pow(4) {
        let mut expected = BTreeMap::new();
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for field in fields {
            let choice = n % 7;
            n /= 7;
            if choice == 0 {
                continue;
            }
            let role = ["owner", "editor", "member"][(choice - 1) % 3];
            groups.entry(role).or_default().push(field);
            let mut label = role.to_owned();
            if choice > 3 {
                groups.entry("sql_plaintext").or_default().push(field);
                label.push_str(" Exp");
            }
            expected.insert(field.to_owned(), label);
        }
        let flat = format!("[access.read]\n{}", toml::to_string(&expected).unwrap());
        let grouped = toml::to_string(&groups).unwrap();
        assert_eq!(manifest(&flat), expected);
        assert_eq!(manifest(&grouped), expected, "{grouped}");
    }
}

#[test]
fn refuse_overlaps_unknowns_and_implicit_disclosure() {
    let dir = tempfile::tempdir().unwrap();
    let flat = materialize("tasks", dir.path());
    let path = dir.path().join("tasks");
    for (fields, code) in [
        ("member = []", "P427"),
        ("member = ['title', 'title']", "P427"),
        (
            "member = ['private_marker']\nowner = ['private_marker']",
            "P427",
        ),
        ("member = ['title']\neditor = ['title']", "P427"),
        ("editor = ['title']\nowner = ['title']", "P427"),
        ("member = ['*']", "P427"),
        ("member = ['task/title']", "P427"),
        ("member = ['title Exp']", "P427"),
        ("read = {}\nmember = ['status']", "P427"),
        ("read = { title='member' }\nsql_plaintext=['title']", "P427"),
        ("member = ['status']\nsql_plaintext = []", "P427"),
        ("sql_plaintext = ['notes']", "P427"),
        ("member = ['status']\nsql_plaintext = ['title']", "P427"),
        (
            "member = ['title']\nsql_plaintext = ['title','title']",
            "P427",
        ),
        ("owner = ['private_marker']", "P420"),
        ("visitor = ['private_marker']", "A000"),
        ("member = 'private_marker'", "A000"),
        ("member = ['status']\nmember = ['private_marker']", "A000"),
        ("write = 'private_marker'", "H004"),
        // An actual field read by the handler cannot supply the missing approval.
        ("member = ['effort']\neditor = ['status']", "H002"),
        ("", "H002"),
    ] {
        invalid(&path, &access(&flat, &format!("{fields}\n")), code);
    }
    invalid(
        &path,
        &access(&flat, TASK)
            .replace("edition = 4", "edition = 3")
            .replace("queries.estimate = [\"effort\", \"status\"]", ""),
        "P427",
    );
    let shipments = materialize("shipments", dir.path());
    invalid(
        &dir.path().join("shipments"),
        &access(
            &shipments,
            &format!("{SHIPMENT}sql_plaintext = ['origin']\n"),
        ),
        "P420",
    );
}

#[test]
fn implicit_owner_and_sql_exposure_are_separate_decisions() {
    let dir = tempfile::tempdir().unwrap();
    let flat = materialize("tasks", dir.path());
    let path = dir.path().join("tasks");
    let report = |fields: &str| {
        fs::write(path.join("aiv.toml"), access(&flat, fields)).unwrap();
        serde_json::from_str::<Value>(&kit(&path, &["inspect", "--json"], true)).unwrap()
    };
    let approved = report(TASK);
    let implicit = report("member = ['title','status','effort']\n");
    assert_eq!(approved["access"]["read"], implicit["access"]["read"]);
    assert_ne!(approved["access"]["policy"], implicit["access"]["policy"]);
    assert_eq!(implicit["storage"]["sql_plaintext"], json!([]));
    let exposed = report(
        "editor=['title']\nowner=['notes']\nmember=['effort','status']\nsql_plaintext=['notes','title','status']\n",
    );
    assert_eq!(
        exposed,
        report("read={title='editor Exp',status='member Exp',effort='member',notes='owner Exp'}\n")
    );
    let sealed = report("editor=['title']\nowner=['notes']\nmember=['effort','status']\n");
    assert_eq!(sealed["access"]["read"], exposed["access"]["read"]);
    assert_eq!(sealed["web"], exposed["web"]);
    assert_ne!(sealed["access"]["policy"], exposed["access"]["policy"]);
    assert_eq!(
        exposed["storage"]["sql_plaintext"],
        json!(["title", "status", "notes"])
    );
    let single = [
        "[access]\nread = { title = \"member Exp\" }\n",
        "[access]\nmember = [\"title\"]\nsql_plaintext = [\"title\"]\n",
    ];
    assert_eq!(single.map(tokens), [[13, 13], [15, 16]]);
}

#[test]
fn grouping_changes_the_ticket_but_preserves_collection_and_owner_scope() {
    let dir = tempfile::tempdir().unwrap();
    let flat = materialize("tasks", dir.path());
    let path = dir.path().join("tasks");
    for settings in ["collection=true", "collection=true\nowned=2"] {
        let config = flat.replace("[web]", &format!("[web]\n{settings}"));
        let inspect = |config: &str| {
            fs::write(path.join("aiv.toml"), config).unwrap();
            let ticket: Value =
                serde_json::from_str(&kit(&path, &["ticket", "task.estimate"], true)).unwrap();
            let api = kit(&path, &["inspect", "--web"], true);
            let report = kit(&path, &["inspect", "--json"], true);
            (ticket, api, report)
        };
        let (old, api, report) = inspect(&config);
        let (new, grouped_api, grouped_report) = inspect(&access(&config, TASK));
        assert_eq!(report, grouped_report);
        assert_eq!(api, grouped_api);
        assert_eq!(old["markdown"], new["markdown"]);
        assert_ne!(old["base"], new["base"]);
    }
    let owned = flat.replace("[web]", "[web]\ncollection=true\nowned=2");
    invalid(
        &path,
        &access(&owned, &format!("{TASK}sql_plaintext=['notes']\n")),
        "H001",
    );
}

#[test]
fn the_access_lesson_preserves_publication_and_the_independent_sql_selection() {
    let dir = tempfile::tempdir().unwrap();
    let flat = materialize("review", dir.path()).replace("edition = 3", "edition = 4");
    let path = dir.path().join("review");
    let before = "[access]\npublish='status'\nminimum=2\nread={status='member Exp',title='member',content='editor'}\nOwner writes. Omitted fields owner only. Exp is SQL plaintext. Publish by id, key, version, publish:true.\n";
    let lesson = kit(&path, &["teach", "--access"], true);
    let access = lesson.split_once("\nOwner writes.").unwrap().0;
    let input = format!("{}{access}\n", flat.split_once("[access]").unwrap().0);
    let report = |config: &str| {
        fs::write(path.join("aiv.toml"), config).unwrap();
        kit(&path, &["inspect", "--json"], true)
    };
    assert_eq!(report(&flat), report(&input));
    invalid(&path, &input.replace("minimum=2", ""), "P420");
    println!(
        "access lesson {:?} -> {:?}",
        tokens(before),
        tokens(&lesson)
    );
    for (old, new) in tokens(before).into_iter().zip(tokens(&lesson)) {
        assert!(new < old + 7);
    }
}
