//! A program can be unfinished on purpose. The Kit writes what is known, the author
//! fills the holes, and nothing with a hole is ever built.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::{TempDir, tempdir};

const POLICY: &str = "edition = 5
entry = \"main\"
[modules.main]
exports = [\"main\", \"label\"]
imports = [\"aiv/console\", \"domain\"]
grants = [\"Print\"]
[modules.domain]
";
const DOMAIN: &str = "Order(id String, stage Stage)
Stage = Paid | Held(String) | Late(days Int, fee Int)
Item(cost Int)
";
const TYPES: &str = "main!Print = Order(id: \"a\", stage: Paid) |> label print
";

fn project(manifest: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    if manifest.contains("[modules.domain]") {
        fs::write(dir.path().join("src/domain.aivl"), DOMAIN).unwrap();
    }
    for (name, source) in files {
        fs::write(dir.path().join(format!("src/{name}.aivl")), source).unwrap();
    }
    dir
}

fn kit(root: &Path, args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .env("ERL_FLAGS", "+S 1")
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

#[track_caller]
fn written(dir: &TempDir, args: &[&str]) -> String {
    let out = kit(dir.path(), args, "");
    assert!(out.status.success(), "{args:?} {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[track_caller]
fn refused(dir: &TempDir, args: &[&str]) -> Value {
    let out = kit(dir.path(), args, "");
    assert!(!out.status.success(), "{args:?} {out:?}");
    serde_json::from_slice(&out.stderr).unwrap_or_else(|_| {
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        json!({"code":text.split(' ').next(), "message":text})
    })
}

const OPEN: &str = "label o Order = case o.stage
  Paid -> ?
  Held(why) -> o.id <> ?
  Late(days, fee) if days + fee > 9 -> ?
  _ -> \"late\"
";

#[test]
fn a_hole_says_what_its_place_needs_and_what_is_in_scope() {
    let dir = project(POLICY, &[("main", &format!("{TYPES}{OPEN}"))]);
    let d = refused(&dir, &["check", "--json"]);
    assert_eq!(d["code"], "P011", "{d}");
    assert_eq!(
        d["message"],
        "3 holes are left.
  3: ? String from o Order
  4: ? String from o Order, why String
  5: ? String from o Order, days Int, fee Int"
    );
    let last = &d["details"]["holes"][2];
    assert_eq!(
        (&last["line"], &last["type"]),
        (&json!(5), &json!("String"))
    );
    assert_eq!(last["scope"][1], json!({"name":"days","type":"Int"}));
    // Another fault comes first, because it can change what a hole needs.
    let wrong = format!("{TYPES}{OPEN}other = 1 + \"a\"\n");
    let dir = project(POLICY, &[("main", &wrong)]);
    assert_eq!(refused(&dir, &["check", "--json"])["code"], "T001");
}

/// Every command that could let an unfinished program out goes through one gate.
#[test]
fn nothing_with_a_hole_is_built_or_run() {
    let dir = project(POLICY, &[("main", &format!("{TYPES}{OPEN}"))]);
    let mut commands = vec![
        vec!["check"],
        vec!["build"],
        vec!["run"],
        vec!["inspect", "--json"],
        vec!["prepare", "--plan"],
        vec!["generate", "."],
        vec!["impact", ".", "--baseline", "."],
        vec!["witness", "main.label"],
    ];
    #[cfg(feature = "server")]
    commands.extend([
        vec!["bundle", "--out", "dist"],
        vec!["deploy", "--postgres", "x", "--dry-run"],
        vec!["serve"],
        vec!["audit", "--postgres", "x"],
    ]);
    for args in &commands {
        let out = kit(dir.path(), args, "");
        assert!(!out.status.success(), "{args:?} {out:?}");
        assert!(out.stdout.is_empty(), "{args:?} {out:?}");
    }
    for args in [["check"], ["build"], ["run"]] {
        let d = refused(&dir, &args);
        assert_eq!(d["code"], "P011", "{args:?} {d}");
    }
    for name in ["build", "dist"] {
        assert!(!dir.path().join(name).exists(), "{name}");
    }
    for args in [
        &["single", "--edition", "5"][..],
        &["single", "--edition", "5", "--check"],
    ] {
        let out = kit(dir.path(), args, "main!Print = print(?)\n");
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    }
    // Edition 4 has no holes, in the same words as before.
    let four = "edition = 4\nentry = \"main\"\n[modules.main]\nexports = [\"main\"]\n";
    let dir = project(four, &[("main", "main = ?\n")]);
    let d = refused(&dir, &["check", "--json"]);
    assert_eq!(d["code"], "P001");
    assert!(
        d["message"].as_str().unwrap().contains("UnrecognizedToken"),
        "{d}"
    );
}

#[test]
fn the_commands_that_help_to_fill_a_hole_accept_one() {
    let source = format!("{TYPES}{OPEN}");
    let dir = project(POLICY, &[("main", &source)]);
    assert!(written(&dir, &["teach", "main.label"]).contains("label o Order->String"));
    written(&dir, &["discover", "main.label", "--to", "String"]);
    written(&dir, &["describe", "main.label"]);
    written(&dir, &["context", "main"]);
    let ticket: Value = serde_json::from_str(&written(&dir, &["ticket", "main.label"])).unwrap();
    assert!(ticket["base"].is_string());
    // One body can still leave a hole for later.
    for body in ["case o.stage\n  Paid -> \"paid\"\n  _ -> ?", "o.id"] {
        let out = kit(dir.path(), &["fill", "main.label"], body);
        assert!(out.status.success(), "{body} {out:?}");
    }
    // While one is open, no annotation of the program is needless.
    let typed = format!("{TYPES}label o Order = o.id\nlate n Int = ?\nmore n Int = n + 1\n");
    let dir = project(POLICY, &[("main", &typed)]);
    assert_eq!(refused(&dir, &["check", "--json"])["code"], "P011");
}

#[test]
fn a_word_for_missing_code_and_a_hole_in_a_guard_are_explained() {
    for (main, code, says) in [
        ("main = f(1)\nf x = todo\n", "P003", "Write f x = ?"),
        (
            "main = f(1)\nf x = case x\n  n if ? -> n\n  _ -> 0\n",
            "T001",
            "A guard cannot have a hole",
        ),
    ] {
        let dir = project(&POLICY.replace(", \"label\"", ""), &[("main", main)]);
        let d = refused(&dir, &["check", "--json"]);
        assert_eq!(d["code"], code, "{d}");
        assert!(d["message"].as_str().unwrap().contains(says), "{d}");
    }
}

/// The text of a skeleton is source. In its place only holes are left.
#[track_caller]
fn fits(manifest: &str, files: &[(&str, &str)], target: &str, args: &[&str], expected: &str) {
    let dir = project(manifest, files);
    let text = written(&dir, &[&["skeleton", target], args].concat());
    assert_eq!(text, format!("{expected}\n"), "{target}");
    let module = target.split('.').next().unwrap();
    let source = files.iter().find(|(name, _)| *name == module).unwrap().1;
    let name = expected.split([' ', '!']).next().unwrap();
    let mut rows: Vec<&str> = Vec::new();
    let mut own = false;
    for row in source.lines() {
        own = match row.starts_with(' ') {
            true => own,
            false => row.split([' ', '!']).next() == Some(name),
        };
        if !own {
            rows.push(row);
        }
    }
    let path = dir.path().join(format!("src/{module}.aivl"));
    fs::write(path, format!("{}\n{text}", rows.join("\n"))).unwrap();
    let d = refused(&dir, &["check", "--json"]);
    assert_eq!(d["code"], "P011", "{d}");
}

#[test]
fn a_skeleton_writes_what_the_project_already_says() {
    let main = |rest: &str| format!("{TYPES}{rest}");
    // From a call, with the type that reading a field needs.
    fits(
        POLICY,
        &[("main", &main(""))],
        "main.label",
        &[],
        "label order Order = ?",
    );
    let calls = main("label o Order = o.id <> state(o.stage)\n");
    let state = "state stage = case stage
  Paid -> ?
  Held(text) -> ?
  Late(days, fee) -> ?";
    fits(POLICY, &[("main", &calls)], "main.state", &[], state);
    // A field with the name of the equation is no call. The caller names the parameter.
    let same = "main!Print =
  let bills = [Item(2)]
  bills |> stage print
label = \"\"
";
    let bills = "stage bills List(Item) = case bills\n  [] -> ?\n  [bill, ..rest] -> ?";
    fits(POLICY, &[("main", same)], "main.stage", &[], bills);
    let field = main("label o Order = stage(o.stage)\n");
    let rows = state.replace("state stage", "stage stage");
    fits(POLICY, &[("main", &field)], "main.stage", &[], &rows);
    // The whole module at once.
    let dir = project(POLICY, &[("main", &calls)]);
    assert_eq!(written(&dir, &["skeleton", "main"]), format!("{state}\n"));
    // From a header, whatever its body holds.
    let body = main("label o Order = o.id <> state(o.stage)\nstate s = nothing(\"like\", this)\n");
    fits(
        POLICY,
        &[("main", &body)],
        "main.state",
        &[],
        &state.replace("stage", "s"),
    );
    // A list, a decision and a result.
    let lists = "main!Print =
  let items = [Item(2)]
  let all = sum(items,0)
  let known = parse(\"a\")
  all > 3,known |> show print
label = \"\"
parse s =
  s == \"\" -> Error(\"empty\")
  _ -> Ok(3)
";
    let without_sum = format!("{lists}show _flag _known = \"\"\n");
    let without_show = format!("{lists}sum _items _n = 1\n");
    let sum = "sum items List(Item) n = case items\n  [] -> ?\n  [item, ..rest] -> ?";
    fits(POLICY, &[("main", &without_sum)], "main.sum", &[], sum);
    let show = "show flag known =\n  flag -> ?\n  _ -> ?";
    fits(POLICY, &[("main", &without_show)], "main.show", &[], show);
    let known = "show flag known = case known\n  Ok(n) -> ?\n  Error(reason) -> ?";
    fits(
        POLICY,
        &[("main", &without_show)],
        "main.show",
        &["--case", "known"],
        known,
    );
}

#[test]
fn a_skeleton_follows_the_contracts_of_the_manifest() {
    let manifest = "edition = 5
entry = \"main\"
[modules.main]
exports = [\"main\", \"allowed\"]
imports = [\"domain\"]
[modules.domain]
[inputs]
\"main.allowed\" = [\"chapter:domain.Chapter\", \"policy:domain.Policy\"]
";
    let domain = (
        "domain",
        "Chapter = Draft | Final(n Int)\nPolicy(minimum Int)\n",
    );
    let files = [("main", "main = 1\n"), domain];
    let text = "allowed chapter policy = case chapter\n  Draft -> ?\n  Final(n) -> ?";
    fits(manifest, &files, "main.allowed", &[], text);
    let dir = project(
        POLICY,
        &[("main", "main!Print = print(\"a\")\nlabel = 1\n")],
    );
    for (args, says) in [
        (
            &["skeleton", "main.other"][..],
            "Nothing determines main.other yet",
        ),
        (
            &["skeleton", "main"],
            "Every equation that main calls exists",
        ),
        (
            &["skeleton", "main.label", "--case", "x"],
            "has no parameter x",
        ),
    ] {
        let d = refused(&dir, args);
        assert!(d["message"].as_str().unwrap().contains(says), "{d}");
    }
    // It never writes a file.
    let before = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
    assert_eq!(before, "main!Print = print(\"a\")\nlabel = 1\n");
}

#[test]
fn a_missing_equation_or_row_names_what_to_write() {
    let dir = project(POLICY, &[("main", TYPES)]);
    let d = refused(&dir, &["check", "--json"]);
    assert!(
        d["message"]
            .as_str()
            .unwrap()
            .contains("aivk skeleton main.label writes it"),
        "{d}"
    );
    let rows = format!("{TYPES}label o Order = case o.stage\n  Paid -> \"\"\n");
    let dir = project(POLICY, &[("main", &rows)]);
    let d = refused(&dir, &["check", "--json"]);
    assert_eq!(
        d["message"],
        "This case lacks rows. Add\n  Held(_) -> ?\n  Late(days, fee) -> ?"
    );
}
