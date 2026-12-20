//! IO, comparison and token accounting only. Both case generators and all
//! expected outcomes live in separately hashed Aiv programs.
use serde_json::{Value, json};
use std::{
    fs,
    io::{Seek, Write},
    path::Path,
    process::{Command, Output, Stdio},
};
use tempfile::{tempdir, tempfile};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
fn read(path: impl AsRef<Path>) -> String {
    fs::read_to_string(path).unwrap()
}
fn tokens(s: &str) -> usize {
    tiktoken_rs::o200k_base_singleton().encode_ordinary(s).len()
}
fn ok(out: Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn run(cmd: &mut Command, input: &[u8]) -> String {
    let mut pipe = tempfile().unwrap();
    pipe.write_all(input).unwrap();
    pipe.rewind().unwrap();
    ok(cmd
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .stdin(Stdio::from(pipe))
        .output()
        .unwrap())
}
fn cases(root: &Path, count: usize) -> (Vec<u8>, Vec<Value>) {
    let requests = (0..count)
        .map(|n| format!("{{\"n\":{n}}}\n"))
        .collect::<String>();
    let replies = run(
        Command::new(KIT).arg("run").arg(root.join("oracle")),
        requests.as_bytes(),
    );
    let mut input = vec![];
    let mut expected = vec![];
    for line in replies.lines() {
        let v: Value = serde_json::from_str(line).unwrap();
        assert!(v["result"].is_string() && v["input"].is_object());
        writeln!(input, "{}", v["input"]).unwrap();
        expected.push(json!({"result":v["result"]}));
    }
    assert_eq!(expected.len(), count);
    (input, expected)
}

fn copy(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name == "build" || name == "manifest.toml" {
            continue;
        }
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &dst.join(name));
        } else {
            fs::copy(entry.path(), dst.join(name)).unwrap();
        }
    }
}

fn evaluate(root: &Path, lang: &str, answer: &str, data: &[u8], expected: &[Value]) -> Value {
    let dir = tempdir().unwrap();
    let tmp = dir.path();
    let matched = lang.starts_with('m');
    let lang = lang.strip_prefix('m').unwrap_or(lang);
    let (base, file, header) = match lang {
        "go" => (
            "controls/go",
            "main.go",
            "func route(crate Crate, limits Limits) string {",
        ),
        "gleam" => (
            "controls/gleam",
            "src/main.gleam",
            "pub fn route(crate: domain.Crate, limits: domain.Limits) -> String {",
        ),
        _ => (
            "project",
            "src/main.aivl",
            if root.ends_with("absence") {
                "assess reading baseline limits ="
            } else {
                "route crate limits ="
            },
        ),
    };
    if answer.lines().next() != Some(header)
        || answer.contains("//")
        || answer.contains("```")
        || answer
            .lines()
            .skip(1)
            .any(|l| !l.is_empty() && !l.starts_with(char::is_whitespace) && l != "}")
    {
        return json!({"status":"format"});
    }
    copy(&root.join(base), tmp);
    let original = read(tmp.join(file));
    let head = original.split_once(header).unwrap().0;
    fs::write(tmp.join(file), format!("{head}{answer}")).unwrap();
    if matched && lang == "gleam" {
        // The frozen, unseen helper used parentheses for grouping. Correct only the
        // trusted control fixture. None of the authors' programs or prompts change.
        let helpers = read(root.join("matched/gleam/measure.gleam")).replace(
            "2 * (c.length + c.width + c.height - longest(c))",
            "2 * { c.length + c.width + c.height - longest(c) }",
        );
        fs::write(tmp.join("src/measure.gleam"), helpers).unwrap();
        let config = read(tmp.join("aiv.toml")).replace("\"aiv/json\"", "\"aiv/json\",\"measure\"");
        fs::write(
            tmp.join("aiv.toml"),
            config
                + r#"
[modules.measure]
imports=["domain"]
exports=["longest","shortest","girth","span","volume"]
[modules.measure.effects]
longest=[]
shortest=[]
girth=[]
span=[]
volume=[]
"#,
        )
        .unwrap();
        fs::write(tmp.join(file), format!("import measure\n{head}{answer}")).unwrap();
    }
    let mut cmd = match lang {
        "go" => {
            let mut build = Command::new("go");
            build
                .current_dir(tmp)
                .args(["build", "-buildvcs=false", "-o", "worker", "main.go"]);
            if matched {
                fs::copy(root.join("matched/go/helpers.go"), tmp.join("helpers.go")).unwrap();
                build.arg("helpers.go");
            }
            let out = build.output().unwrap();
            if !out.status.success() {
                eprintln!("{}", String::from_utf8_lossy(&out.stderr));
                return json!({"status":"compile"});
            }
            Command::new(tmp.join("worker"))
        }
        "gleam" => {
            fs::create_dir(tmp.join("src/aiv")).unwrap();
            fs::copy(
                "../../packages/json/json.gleam",
                tmp.join("src/aiv/json.gleam"),
            )
            .unwrap();
            let check = Command::new(KIT)
                .arg("check-gleam")
                .arg(tmp)
                .output()
                .unwrap();
            if !check.status.success() {
                let diag = serde_json::from_slice::<Value>(&check.stderr).unwrap();
                assert_eq!(diag["file"], "src/main.gleam", "control failure: {diag}");
                return json!({"status":"check","code":diag["code"]});
            }
            fs::copy(
                "../../packages/json/aiv_json.erl",
                tmp.join("src/aiv_json.erl"),
            )
            .unwrap();
            let build = Command::new("gleam")
                .current_dir(tmp)
                .args(["build", "--target", "erlang"])
                .output()
                .unwrap();
            if !build.status.success() {
                eprintln!("{}", String::from_utf8_lossy(&build.stderr));
                return json!({"status":"compile"});
            }
            let worker = read("../../runtime/beam/worker.erl")
                .replace("-module(aiv_entry).", "")
                .replace("-export([main/1]).", "")
                .replace("$args", "[]")
                .replace("$invoke", "invoke(Input) -> main:main(Input).");
            fs::write(tmp.join("worker"),format!("#!/usr/bin/env escript\n%%! -pa build/dev/erlang/parcel_trial/ebin\n-mode(compile).\n{worker}")).unwrap();
            let mut cmd = Command::new("escript");
            cmd.current_dir(tmp).arg("worker");
            cmd
        }
        _ => {
            let check = Command::new(KIT)
                .arg("inspect")
                .arg(tmp)
                .arg("--json")
                .output()
                .unwrap();
            if !check.status.success() {
                let diag = serde_json::from_slice::<Value>(&check.stderr)
                    .or_else(|_| serde_json::from_slice(&check.stdout))
                    .unwrap();
                eprintln!("{diag}");
                return json!({"status":"check","code":diag["code"]});
            }
            let report: Value = serde_json::from_slice(&check.stdout).unwrap();
            assert!(
                report["effects"]
                    .as_object()
                    .unwrap()
                    .values()
                    .all(|e| e == &json!([]))
            );
            let mut cmd = Command::new(KIT);
            cmd.arg("run").arg(tmp);
            cmd
        }
    };
    let responses = run(&mut cmd, data);
    let actual = responses
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap_or_default())
        .collect::<Vec<_>>();
    let wrong = actual.iter().zip(expected).filter(|(a, b)| a != b).count()
        + actual.len().abs_diff(expected.len());
    json!({"status":if wrong==0{"pass"}else{"mismatch"},"wrong":wrong})
}

#[test]
#[ignore = "full cross-language replay with local Go, Gleam and OTP"]
fn held_out_trials() {
    for (name, count, arms) in [
        (
            "discovery",
            32768,
            &[
                "bare",
                "focused",
                "reference",
                "gleam",
                "go",
                "mgleam",
                "mgo",
            ][..],
        ),
        ("absence", 11200, &["bare", "focused"][..]),
    ] {
        let root = &Path::new("../../bench").join(name);
        let op = if name == "absence" {
            "main.assess"
        } else {
            "main.route"
        };
        for (arm, args) in [
            (
                "focused",
                if name == "absence" {
                    vec!["--args", "Int", "--to", "Int"]
                } else {
                    vec!["--from", "crate"]
                },
            ),
            ("reference", vec!["--all"]),
        ] {
            if name == "absence" && arm == "reference" {
                continue;
            }
            let actual = ok(Command::new(KIT)
                .args(["discover", op])
                .arg(root.join("project"))
                .args(&args)
                .output()
                .unwrap());
            assert_eq!(actual, read(root.join(format!("{arm}.txt"))));
            assert!(read(root.join(format!("{arm}.brief.txt"))).contains(&actual));
        }
        let (input, expected) = cases(root, count);
        let mut results = vec![];
        if name == "discovery" {
            for solution in ["direct.aivl", "calls.aivl"] {
                let answer = read(root.join(solution));
                assert_eq!(
                    evaluate(root, "aiv", &answer, &input, &expected)["status"],
                    "pass"
                );
            }
            let mutant = read(root.join("calls.aivl")).replace("measure.girth", "measure.span");
            let score = evaluate(root, "aiv", &mutant, &input, &expected);
            assert_eq!(score["status"], "mismatch");
            eprintln!("Wrong helper: {score}");
        }
        for &arm in arms {
            let brief = read(root.join(if let Some(lang) = arm.strip_prefix('m') {
                format!("matched/{lang}/brief.txt")
            } else if matches!(arm, "go" | "gleam") {
                format!("controls/{arm}/brief.txt")
            } else {
                format!("{arm}.brief.txt")
            }));
            let query = match (name, arm) {
                ("discovery", "focused") => "aivk discover main.route --from crate",
                ("discovery", "reference") => "aivk discover main.route --all",
                _ => "",
            };
            for i in 1..=3 {
                let file = root.join(format!("submissions/{arm}{i}"));
                let prediction = read(file.with_extension("prediction"));
                let answer = read(file.with_extension("txt"));
                let score = evaluate(root, arm, &answer, &input, &expected);
                let current = if name == "absence" { "hold" } else { "manual" };
                let correct =
                    serde_json::from_str::<String>(&prediction).is_ok_and(|s| s == current);
                let row = json!({"arm":arm,"trial":i,"prediction":correct,"solution":score,
                    "input":tokens(&brief)+tokens(query),"output":tokens(&prediction)+tokens(&answer)});
                eprintln!("{row}");
                results.push(row);
            }
        }
        let report = serde_json::to_string_pretty(&json!({"frames":count,"results":results}))
            .unwrap()
            + "\n";
        let path = root.join("results.json");
        if std::env::var("AIV_RECORD_DISCOVERY").as_deref() == Ok("1") {
            fs::write(&path, &report).unwrap();
        }
        assert_eq!(read(path), report);
    }
}
