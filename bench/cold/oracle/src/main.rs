//! IO, limits and scoring for two Aiv references. Business rules live in cases/.
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{Read, Seek, Write},
    os::unix::process::ExitStatusExt,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::{tempdir, tempfile};

fn tokens(s: &str) -> usize {
    tiktoken_rs::o200k_base_singleton().encode_ordinary(s).len()
}
fn file(base: &Path, rel: &str, src: &str) {
    fs::write(base.join(rel), src).unwrap()
}
/// A program has 60 seconds of processor time, so a busy machine changes no result.
fn command(name: &str) -> Command {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", r#"ulimit -t 60 && exec "$0" "$@""#, name])
        .env_clear()
        .env("PATH", env::var("PATH").unwrap())
        .env("LANG", "en_US.UTF-8")
        .env("ERL_FLAGS", "+S 1:1 +A 1 +SDcpu 1 +SDio 1");
    cmd
}
fn kit() -> String {
    env::var("AIVK").unwrap_or_else(|_| "aivk".into())
}
fn launch(mut cmd: Command, source: &[u8]) -> Result<Vec<u8>, String> {
    let mut input = tempfile().unwrap();
    input.write_all(source).unwrap();
    input.rewind().unwrap();
    let mut output = tempfile().unwrap();
    let mut errors = tempfile().unwrap();
    let mut proc = cmd
        .stdin(Stdio::from(input))
        .stdout(Stdio::from(output.try_clone().unwrap()))
        .stderr(Stdio::from(errors.try_clone().unwrap()))
        .spawn()
        .unwrap();
    // Only a program that waits without working gets here.
    let deadline = Instant::now() + Duration::from_secs(1800);
    loop {
        if let Some(status) = proc.try_wait().unwrap() {
            // SIGXCPU has this number on macOS and Linux.
            if status.signal() == Some(24) {
                return Err("limit".into());
            }
            errors.rewind().unwrap();
            let mut err = String::new();
            errors
                .take(2048)
                .read_to_string(&mut err)
                .unwrap_or_default();
            if !status.success() || !err.is_empty() {
                return Err(serde_json::from_str::<Value>(&err)
                    .ok()
                    .and_then(|v| v.get("code")?.as_str().map(str::to_owned))
                    .unwrap_or_else(|| "process".to_owned()));
            }
            break;
        }
        if Instant::now() >= deadline || output.metadata().unwrap().len() > 16_777_216 {
            let _ = proc.kill();
            let _ = proc.wait();
            return Err("limit".into());
        }
        thread::sleep(Duration::from_millis(10))
    }
    output.rewind().unwrap();
    let mut bytes = vec![];
    output.take(16_777_217).read_to_end(&mut bytes).unwrap();
    if bytes.len() > 16_777_216 {
        return Err("output".into());
    }
    Ok(bytes)
}
fn run(kind: &str, body: &str, inputs: &[u8]) -> Result<Vec<Value>, String> {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("src")).unwrap();
    let candidate = "candidate exports=main imports=domain,aiv/tx";
    let domain = "domain exports=none";
    let (manifest, entry, forms) = match kind {
        "reference" => (
            include_str!("../config/oracle.toml"),
            "main",
            vec!["main exports=main imports=aiv/json"],
        ),
        "a" => (
            include_str!("../config/a.toml"),
            "bridge",
            vec![
                "bridge exports=main imports=candidate,aiv/json calls=candidate.window",
                "candidate exports=window",
            ],
        ),
        "b" => (
            include_str!("../config/b.toml"),
            "candidate",
            vec![candidate, domain],
        ),
        "empty" => (
            include_str!("../config/empty.toml"),
            "bridge",
            vec![
                candidate,
                "bridge exports=main imports=domain,candidate calls=candidate.main",
                domain,
            ],
        ),
        _ => unreachable!(),
    };
    file(root, "aiv.toml", manifest);
    for form in forms {
        let mut fill = command(&kit());
        fill.arg("form").args(format!("modules/{form}").split(' '));
        fill.arg("--project").arg(root);
        launch(fill, &[])?;
    }
    if kind == "reference" {
        file(root, "src/main.aivl", body)
    } else {
        file(root, "src/candidate.aivl", body)
    }
    if kind == "a" {
        file(root, "src/bridge.aivl", include_str!("../config/a.aivl"))
    }
    if kind == "empty" {
        file(
            root,
            "src/bridge.aivl",
            include_str!("../config/empty.aivl"),
        )
    }
    let tx = kind == "b" || kind == "empty";
    if tx {
        file(
            root,
            "src/domain.aivl",
            include_str!("../config/domain.aivl"),
        )
    }
    let mut check = command(&kit());
    check.args(["check", "--json"]).arg(root);
    launch(check, &[])?;
    let mut build = command(&kit());
    build.arg("build").arg(root);
    launch(build, &[])?;
    let mut runner = command("escript");
    runner
        .current_dir(root)
        .arg(root.join(format!("build/{entry}.escript")));
    if tx {
        runner.arg("--transaction");
    }
    let bytes = launch(runner, inputs)?;
    let rows = std::str::from_utf8(&bytes).map_err(|_| "encoding")?;
    rows.lines()
        .map(|line| serde_json::from_str(line).map_err(|_| "frame".to_owned()))
        .collect()
}
struct Batch {
    mode: &'static str,
    data: Vec<u8>,
    expected: Vec<Value>,
}
fn dataset(task: &str) -> Vec<Batch> {
    let a = task == "a";
    let (source, n) = if a {
        (include_str!("../cases/a.aivl"), 13usize.pow(4))
    } else {
        (include_str!("../cases/b.aivl"), 7488)
    };
    let data = (0..n)
        .map(|i| format!("{{\"n\":{i}}}\n"))
        .collect::<String>();
    let rows = run("reference", source, data.as_bytes()).expect("Aiv reference failed");
    assert_eq!(rows.len(), n);
    let modes: &[&str] = if a { &["a"] } else { &["b", "empty"] };
    let mut batches = modes
        .iter()
        .map(|mode| Batch {
            mode,
            data: vec![],
            expected: vec![],
        })
        .collect::<Vec<_>>();
    for (i, row) in rows.into_iter().enumerate() {
        let (part, input, want) = if a {
            assert!(row["input"].is_object() && row["result"].is_i64());
            (0, row["input"].clone(), json!({"result":row["result"]}))
        } else {
            let part = row["empty"].as_bool().unwrap() as usize;
            let stored = row["existing"].as_bool().unwrap();
            let prior = if stored {
                row["prior"].clone()
            } else {
                json!({})
            };
            let payload = json!({"intent":{"id":format!("request{i}"),"key":"r","version":stored as u8,"value":row["next"]},"state":prior});
            let verdict = match row["result"].as_str().unwrap() {
                "commit" => json!({"commit":true}),
                reason @ ("invalid" | "transition") => json!({"reject":reason}),
                _ => panic!("invalid reference"),
            };
            (part, payload, verdict)
        };
        let batch = &mut batches[part];
        writeln!(&mut batch.data, "{input}").unwrap();
        batch.expected.push(want);
    }
    for batch in &batches {
        assert_eq!(batch.expected.len(), if a { n } else { n / 2 });
    }
    batches
}
fn score(task: &str, body: &str, batches: &[Batch]) -> Value {
    let header = if task == "a" {
        "window duration start stop resume ="
    } else {
        "main key next Document prior ="
    };
    let compact = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let declarations = body
        .lines()
        .filter(|l| {
            !l.trim().is_empty()
                && !l.starts_with(char::is_whitespace)
                && !l.starts_with("//")
                && *l != "}"
        })
        .collect::<Vec<_>>();
    if body.len() > 65_536
        || body.contains("```")
        || !declarations
            .iter()
            .any(|line| compact(line).starts_with(&compact(header)))
        || task == "a" && declarations.len() != 1
    {
        return json!({"status":"format"});
    }
    let mut mismatches = 0;
    let mut n = 0;
    for batch in batches {
        let rows = match run(batch.mode, body, &batch.data) {
            Ok(v) => v,
            Err(e) => return json!({"status":"error","code":e}),
        };
        if rows.len() != batch.expected.len() {
            return json!({"status":"frames"});
        }
        mismatches += rows
            .iter()
            .zip(&batch.expected)
            .filter(|(x, y)| x != y)
            .count();
        n += rows.len();
    }
    json!({"status":if mismatches==0{"pass"}else{"mismatch"},"cases":n,"wrong":mismatches})
}
fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    assert!(
        args.len() == 2 && matches!(args[0].as_str(), "a" | "b"),
        "aiv_eval a|b <source.aivl>"
    );
    let task = &args[0];
    let body = fs::read_to_string(&args[1]).unwrap();
    let result = score(task, &body, &dataset(task));
    println!(
        "{}",
        json!({"task":task,"output_tokens":tokens(&body),"assessment":result})
    );
    if result["status"] != "pass" {
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calibration() {
        for (task, good, mutation) in [
            (
                "a",
                include_str!("../config/good_a.aivl"),
                ("resume >= stop", "resume > stop"),
            ),
            (
                "b",
                include_str!("../config/good_b.aivl"),
                ("key == \"\" || ", ""),
            ),
        ] {
            let rows = dataset(task);
            let accepted = score(task, good, &rows);
            assert_eq!(accepted["status"], "pass", "{accepted:?}");
            let wrong = score(task, &good.replace(mutation.0, mutation.1), &rows);
            assert_eq!(wrong["status"], "mismatch", "{wrong:?}");
            eprintln!("{task} valid {accepted} mutant {wrong}");
            let broken = score(task, &good.replace(" -> ", " -> undefined + "), &rows);
            assert!(broken["status"] == "error", "{broken:?}");
        }
    }
}
