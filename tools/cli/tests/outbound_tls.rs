//! Exercise the restricted client against a local TLS provider that misbehaves.
//! These tests open loopback sockets. Run them with `just outbound-check`.
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const SECRET: &str = "synthetic-credential-7f3a";

struct Provider {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    ports: Value,
    dir: TempDir,
}

impl Provider {
    fn start() -> Self {
        let dir = tempdir().unwrap();
        let mut child = Command::new("escript")
            .arg("tests/outbound_tls/double.escript")
            .arg(dir.path().join("roots.pem"))
            .arg(SECRET)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut provider = Self {
            child,
            input,
            output,
            ports: Value::Null,
            dir,
        };
        provider.ports = provider.line();
        provider
    }

    fn line(&mut self) -> Value {
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn report(&mut self) -> Value {
        self.input.write_all(b"report\n").unwrap();
        self.line()
    }

    /// Run a host process with the credential and the disposable roots.
    fn host(&self, command: &mut Command) -> std::process::Output {
        command
            .env("ERL_CRASH_DUMP_SECONDS", "0")
            .env("PAYMENTS_TOKEN", SECRET)
            .env("AIV_OUTBOUND_CA_FILE", self.dir.path().join("roots.pem"))
            .output()
            .unwrap()
    }
}

impl Drop for Provider {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// One destination per transport condition. All share the reply projection.
fn project(root: &Path, ports: &Value) {
    let destinations = [
        ("honest", "localhost", "honest", 10_000, true),
        ("hasty", "localhost", "honest", 3_000, true),
        ("wrong_name", "localhost", "wrong_name", 10_000, true),
        ("expired", "localhost", "expired", 10_000, true),
        ("untrusted", "localhost", "untrusted", 10_000, true),
        ("plain", "localhost", "plain", 10_000, true),
        ("silent", "localhost", "silent", 1_000, true),
        ("local", "localhost", "refused", 10_000, false),
        (
            "loopback",
            "loopback.example.test",
            "refused",
            10_000,
            false,
        ),
        ("private", "private.example.test", "refused", 10_000, false),
        (
            "metadata",
            "metadata.example.test",
            "refused",
            10_000,
            false,
        ),
        ("mixed", "mixed.example.test", "refused", 10_000, false),
        ("public", "public.example.test", "refused", 10_000, true),
        ("unknown", "unknown.example.test", "refused", 10_000, false),
    ];
    let grants: Vec<_> = destinations
        .iter()
        .map(|d| format!("Http<{}>", d.0))
        .collect();
    let mut manifest = format!(
        "edition = 4\nentry = 'main'\n[modules.main]\nexports = ['main']\n[modules.gateway]\nexports = {:?}\ngrants = {grants:?}\n",
        destinations
            .iter()
            .flat_map(|d| [d.0.to_string(), format!("{}_write", d.0)])
            .collect::<Vec<_>>()
    );
    let mut source = String::new();
    for (name, host, port, timeout, loopback) in destinations {
        manifest.push_str(&format!(
            "[outbound.{name}]\nhost = '{host}'\nport = {}\ntimeout_ms = {timeout}\nmax_bytes = 4096\nsecret_env = 'PAYMENTS_TOKEN'\ntest_loopback = {loopback}\n\
             [outbound.{name}.calls.probe]\nmethod = 'GET'\npath = '/v1/{{case}}'\ninputs = ['case:String']\nreply = ['id:String', 'status:String', 'amount:Int']\n\
             [outbound.{name}.calls.send]\nmethod = 'POST'\npath = '/v1/{{case}}'\nheaders = {{ idempotency-key = 'key' }}\ninputs = ['case:String', 'key:String', 'order:String', 'amount:Int']\nreply = ['id:String', 'amount:Int']\n",
            ports[port]
        ));
        source.push_str(&format!(
            "{name} id!Http<{name}> = {name}.probe(id)\n{name}_write id key order amount!Http<{name}> = {name}.send(id,key,order,amount)\n"
        ));
    }
    // `case` is a keyword. The template name must be an ordinary identifier.
    let manifest = manifest
        .replace("{case}", "{target}")
        .replace("case:String", "target:String");
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"), manifest).unwrap();
    fs::write(root.join("src/main.aivl"), "main = 0\n").unwrap();
    fs::write(root.join("src/gateway.aivl"), source).unwrap();
}

fn build(root: &Path, credential: &str) {
    let out = Command::new(KIT)
        .arg("build")
        .arg(root)
        .env("PAYMENTS_TOKEN", credential)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn silent_about_the_credential(out: &std::process::Output) {
    for stream in [&out.stdout, &out.stderr] {
        let text = String::from_utf8_lossy(stream);
        assert!(!text.contains(SECRET), "{text}");
    }
}

#[test]
fn every_refusal_and_failure_is_typed_and_no_request_is_repeated() {
    let mut provider = Provider::start();
    let temp = tempdir().unwrap();
    project(temp.path(), &provider.ports);
    // The artifact names the variable and is independent of its value.
    let artifact = temp.path().join("build/main.escript");
    let other = temp.path().join("other.escript");
    build(temp.path(), "another-synthetic-credential");
    fs::rename(&artifact, &other).unwrap();
    build(temp.path(), SECRET);
    let same = Command::new("escript")
        .args(["tests/outbound_tls/observe.escript", "--same"])
        .args([&artifact, &other])
        .status()
        .unwrap();
    assert!(same.success());

    let paid = json!({"ok":"probe_reply","fields":["ch_1","paid",1200]});
    let sent = json!({"ok":"send_reply","fields":["ch_order-1",1200]});
    let cases = [
        ("honest:ok", paid.clone()),
        ("honest:early", paid.clone()),
        ("honest:chunked", paid.clone()),
        ("honest:until_close", paid.clone()),
        // A value is one encoded segment, even with separators inside it.
        ("honest:spaced%20%2F%3Fkey", paid.clone()),
        ("honest:reflect_undeclared", paid),
        ("honest:redirect", json!({"status":302})),
        ("honest:declined", json!({"status":402})),
        ("honest:missing", json!({"status":404})),
        ("honest:broken", json!({"status":503})),
        ("honest:truncated", json!("invalid")),
        ("honest:large", json!("too_large")),
        ("honest:large_chunked", json!("too_large")),
        ("honest:large_close", json!("too_large")),
        ("honest:both_lengths", json!("invalid")),
        ("honest:two_lengths", json!("invalid")),
        ("honest:many_headers", json!("invalid")),
        ("honest:not_json", json!("invalid")),
        ("honest:trailing", json!("invalid")),
        ("honest:wrong_type", json!("invalid")),
        ("honest:absent_field", json!("invalid")),
        ("honest:repeated_field", json!("invalid")),
        ("honest:reflect", json!("invalid")),
        ("honest:reflect_escaped", json!("invalid")),
        // Inputs that would change the target or the framing.
        ("honest:", json!("denied")),
        ("honest:..", json!("denied")),
        ("honest_write:charges:crlf:order-1:int 5", json!("denied")),
        ("honest_write:charges:key-1:not_utf8:int 5", json!("denied")),
        // Every write below reaches the provider exactly once.
        ("honest_write:charges:key-1:order-1:int 1200", sent),
        ("honest_write:moved:key-2:o:int 1", json!({"status":307})),
        ("honest_write:broken:key-3:o:int 1", json!({"status":503})),
        ("honest_write:drop:key-4:o:int 1", json!("invalid")),
        ("hasty_write:slow:key-5:o:int 1", json!("timeout")),
        ("hasty_write:drip:key-6:o:int 1", json!("timeout")),
        ("wrong_name:ok", json!("tls")),
        ("expired:ok", json!("tls")),
        ("untrusted:ok", json!("tls")),
        ("plain:ok", json!("tls")),
        // No request was sent before the deadline.
        ("silent:ok", json!("unreachable")),
        ("unknown:ok", json!("unreachable")),
        ("local:ok", json!("denied")),
        ("loopback:ok", json!("denied")),
        ("private:ok", json!("denied")),
        ("metadata:ok", json!("denied")),
        ("mixed:ok", json!("denied")),
        ("public:ok", json!("denied")),
    ];
    let observed = provider.host(
        Command::new("escript")
            .arg("tests/outbound_tls/observe.escript")
            .arg(&artifact)
            .args(cases.iter().map(|(name, _)| name)),
    );
    assert!(observed.status.success(), "{observed:?}");
    assert!(observed.stderr.is_empty(), "{observed:?}");
    silent_about_the_credential(&observed);
    let results: Value = serde_json::from_slice(&observed.stdout).unwrap();
    for (name, expected) in &cases {
        assert_eq!(&results[*name], expected, "{name}");
    }

    let seen = provider.report();
    for target in ["charges", "moved", "broken", "drop", "slow", "drip"] {
        assert_eq!(seen[format!("POST /v1/{target}")], 1, "{target}: {seen}");
    }
    assert_eq!(seen["GET /v1/redirected"], Value::Null);
    assert_eq!(seen["POST /v1/redirected"], Value::Null);
    assert_eq!(seen["key /v1/charges"], "key-1");
    assert_eq!(
        seen["body /v1/charges"],
        r#"{"order":"order-1","amount":1200}"#
    );
    // The host authenticated every request that arrived.
    assert_eq!(seen["authorized"], seen["honest requests"], "{seen}");
    // Four of the honest cases were refused before a connection.
    let honest = cases
        .iter()
        .filter(|(name, _)| name.starts_with("honest") || name.starts_with("hasty"))
        .count();
    assert_eq!(seen["honest connections"], honest - 4);
    for (name, connections) in [("wrong_name", 1), ("expired", 1), ("untrusted", 1)] {
        assert_eq!(seen[format!("{name} connections")], connections, "{name}");
        assert_eq!(seen[format!("{name} requests")], Value::Null, "{name}");
    }
    assert_eq!(seen["refused connections"], Value::Null, "{seen}");
}

#[test]
fn the_packaged_example_runs_without_exposing_its_credential() {
    let mut provider = Provider::start();
    let temp = tempdir().unwrap();
    let example = Path::new("../../examples/outbound");
    fs::create_dir(temp.path().join("src")).unwrap();
    for file in ["src/main.aivl", "src/gateway.aivl"] {
        fs::copy(example.join(file), temp.path().join(file)).unwrap();
    }
    let manifest = fs::read_to_string(example.join("aiv.toml")).unwrap();
    let port = format!("port = {}", provider.ports["honest"]);
    fs::write(
        temp.path().join("aiv.toml"),
        manifest.replacen("port = 8443", &port, 1),
    )
    .unwrap();
    let run = |trace: &str| {
        provider.host(
            Command::new(KIT)
                .arg("run")
                .arg(temp.path())
                .env("AIV_TRACE", trace),
        )
    };
    for out in [run("0"), run("1")] {
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "ch_order-1 paid, then ch_order-1 paid\n"
        );
        assert!(out.stderr.is_empty(), "{out:?}");
        silent_about_the_credential(&out);
    }
    // Trust only the operator's roots, and require the credential.
    let untrusted = Command::new(KIT)
        .arg("run")
        .arg(temp.path())
        .env("PAYMENTS_TOKEN", SECRET)
        .env_remove("AIV_OUTBOUND_CA_FILE")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&untrusted.stdout),
        "tls, then tls\n"
    );
    silent_about_the_credential(&untrusted);
    let malformed = Command::new(KIT)
        .arg("run")
        .arg(temp.path())
        .env("PAYMENTS_TOKEN", "synthetic credential\r\nX-Injected: 1")
        .env(
            "AIV_OUTBOUND_CA_FILE",
            provider.dir.path().join("roots.pem"),
        )
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&malformed.stdout),
        "denied, then denied\n"
    );
    let seen = provider.report();
    assert_eq!(seen["POST /v1/charges"], 2, "{seen}");
    assert_eq!(seen["GET /v1/charges/key-1"], 2, "{seen}");
}
