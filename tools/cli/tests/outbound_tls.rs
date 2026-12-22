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
            .env("SHOP_TOKEN", SECRET)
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

/// The same destination as the table below, as filled contract files.
const CONTRACTS: [(&str, &str); 4] = [
    (
        ".form",
        r#"form outbound b6513cd9

sealed
host: lowercase.dns.name = $host
port: 1..65535 = $port
timeout_ms: 1..60000 = $timeout
max_bytes: 1..1048576 = 4096
secret_env: TOKEN_ENV_NAME | none = PAYMENTS_TOKEN
test_loopback: true | false = $loopback
body: json | form = json
fixed: request-header "text", .. | none = none

open
keep: response-header, .. | none = request-id, x-echo
error: Record | none = Problem
"#,
    ),
    (
        ".probe.form",
        r#"form call 5fbcc972

sealed
method: GET | POST | PUT | PATCH | DELETE = GET
path: /segment/{input}?name={input} = /v1/{target}

open
inputs: Record | none = ProbeInput
reply: Record = Charge
accept: 200..299, .. = 200
refuse: 400..599, .. | none = 402
"#,
    ),
    (
        ".send.form",
        r#"form call 5fbcc972

sealed
method: GET | POST | PUT | PATCH | DELETE = POST
path: /segment/{input}?name={input} = /v1/{target}

open
inputs: Record | none = SendInput
reply: Record = Short
accept: 200..299, .. = 200
refuse: 400..599, .. | none = none
"#,
    ),
    (
        ".shape",
        r#"newtype Key String
newtype Order String

set Status
  paid

record Line
  n Int

record Short
  id String
  amount Int

record Problem
  code String at error.code

record Charge
  id String
  status Status
  amount Int
  note Result(String, Nil) at extra.note
  lines List(Line) at extra.lines

record ProbeInput
  target String path

record SendInput
  target String path
  key Key header idempotency-key
  order Order at meta.order
  amount Int
"#,
    ),
];

/// One destination per transport condition. All share the reply projection.
/// Edition 4 declares them in aiv.toml. Contract files declare the same.
fn project(root: &Path, ports: &Value, contracts: bool) {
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
    if contracts {
        fs::create_dir(root.join("contracts")).unwrap();
    }
    for (name, host, port, timeout, loopback) in destinations {
        // The shape gives the two texts a type each. The provider sees no change.
        let (key, order) = if contracts {
            (format!("{name}.Key(key)"), format!("{name}.Order(order)"))
        } else {
            ("key".into(), "order".into())
        };
        source.push_str(&format!(
            "{name} id!Http<{name}> = {name}.probe(id)\n{name}_write id key order amount!Http<{name}> = {name}.send(id,{key},{order},amount)\n"
        ));
        if contracts {
            for (file, text) in CONTRACTS {
                let filled = text
                    .replace("$host", host)
                    .replace("$port", &ports[port].to_string())
                    .replace("$timeout", &timeout.to_string())
                    .replace("$loopback", &loopback.to_string());
                fs::write(root.join(format!("contracts/{name}{file}")), filled).unwrap();
            }
            continue;
        }
        manifest.push_str(&format!(
            "[outbound.{name}]\nhost = '{host}'\nport = {}\ntimeout_ms = {timeout}\nmax_bytes = 4096\nsecret_env = 'PAYMENTS_TOKEN'\ntest_loopback = {loopback}\nkeep = ['request-id', 'x-echo']\nerror = 'Problem'\n\
             [outbound.{name}.types]\nStatus = ['paid']\nLine = ['n:Int']\nShort = ['id:String', 'amount:Int']\nProblem = ['code:String@error.code']\nCharge = ['id:String', 'status:Status', 'amount:Int', 'note:String?@extra.note', 'lines:List(Line)@extra.lines']\n\
             [outbound.{name}.calls.probe]\nmethod = 'GET'\npath = '/v1/{{target}}'\ninputs = ['target:String']\nreply = 'Charge'\nrefuse = [402]\n\
             [outbound.{name}.calls.send]\nmethod = 'POST'\npath = '/v1/{{target}}'\nheaders = {{ idempotency-key = 'key' }}\ninputs = ['target:String', 'key:String', 'order:String@meta.order', 'amount:Int']\nreply = 'Short'\n",
            ports[port]
        ));
    }
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"), manifest).unwrap();
    for (name, ..) in destinations.iter().filter(|_| contracts) {
        let out = Command::new(KIT)
            .args(["contract", "seal", name])
            .arg(root)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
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
    exact(false);
}

/// The same outcomes when each destination is a set of contract files.
#[test]
fn contract_files_give_the_same_outcomes() {
    exact(true);
}

fn exact(contracts: bool) {
    let mut provider = Provider::start();
    let temp = tempdir().unwrap();
    project(temp.path(), &provider.ports, contracts);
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

    // Every response carries a request identifier, whatever its outcome.
    let traced = json!({"request-id":"req_1"});
    let answer = |note: Value, lines: Value| json!({"answered":["ch_1","paid",1200,note,lines],"kept":traced});
    let unknown = |cause: Value| json!({"unknown":cause,"kept":traced});
    // Without a response there is nothing to keep.
    let silent = |cause: &str| json!({"unknown":cause,"kept":{}});
    let unsent = |reason: &str| json!({"unsent":reason});
    let paid = answer(Value::Null, json!([]));
    let sent = json!({"answered":["ch_1",1200],"kept":traced});
    let cases = [
        ("honest:ok", paid.clone()),
        ("honest:early", paid.clone()),
        ("honest:chunked", paid.clone()),
        ("honest:until_close", paid.clone()),
        // A value is one encoded segment, even with separators inside it.
        ("honest:spaced%20%2F%3Fkey", paid.clone()),
        // An undeclared field and a header that reflect the credential vanish.
        ("honest:reflect_undeclared", paid),
        ("honest:nested", answer(json!("n"), json!([[1], [2]]))),
        ("honest:null_note", answer(Value::Null, json!([]))),
        // Only a declared status with the declared body is a refusal.
        (
            "honest:declined",
            json!({"refused":402,"with":["card_declined"],"kept":traced}),
        ),
        ("honest:declined_page", unknown(json!("unexpected"))),
        ("honest:created", unknown(json!(201))),
        ("honest:redirect", unknown(json!(302))),
        ("honest:missing", unknown(json!(404))),
        ("honest:broken", unknown(json!(503))),
        // A text outside its declared set, or an optional field of another type.
        ("honest:other_status", unknown(json!("unexpected"))),
        ("honest:wrong_note", unknown(json!("unexpected"))),
        ("honest:truncated", unknown(json!("interrupted"))),
        ("honest:large", unknown(json!("too_large"))),
        ("honest:large_chunked", unknown(json!("too_large"))),
        ("honest:large_close", unknown(json!("too_large"))),
        ("honest:both_lengths", unknown(json!("unexpected"))),
        ("honest:two_lengths", unknown(json!("unexpected"))),
        ("honest:many_headers", silent("unexpected")),
        ("honest:not_json", unknown(json!("unexpected"))),
        ("honest:trailing", unknown(json!("unexpected"))),
        ("honest:wrong_type", unknown(json!("unexpected"))),
        ("honest:absent_field", unknown(json!("unexpected"))),
        ("honest:repeated_field", unknown(json!("unexpected"))),
        ("honest:reflect", unknown(json!("unexpected"))),
        ("honest:reflect_escaped", unknown(json!("unexpected"))),
        // Inputs that would change the target or the framing.
        ("honest:", unsent("denied")),
        ("honest:..", unsent("denied")),
        ("honest_write:write_ok:crlf:order-1:int 5", unsent("denied")),
        (
            "honest_write:write_ok:key-1:not_utf8:int 5",
            unsent("denied"),
        ),
        // Every write below reaches the provider exactly once.
        ("honest_write:write_ok:key-1:order-1:int 1200", sent),
        ("honest_write:moved:key-2:o:int 1", unknown(json!(307))),
        ("honest_write:broken:key-3:o:int 1", unknown(json!(503))),
        ("honest_write:drop:key-4:o:int 1", silent("interrupted")),
        ("hasty_write:slow:key-5:o:int 1", silent("timeout")),
        ("hasty_write:drip:key-6:o:int 1", silent("timeout")),
        ("wrong_name:ok", unsent("tls")),
        ("expired:ok", unsent("tls")),
        ("untrusted:ok", unsent("tls")),
        ("plain:ok", unsent("tls")),
        // No request was sent before the deadline.
        ("silent:ok", unsent("unreachable")),
        ("unknown:ok", unsent("unreachable")),
        ("local:ok", unsent("denied")),
        ("loopback:ok", unsent("denied")),
        ("private:ok", unsent("denied")),
        ("metadata:ok", unsent("denied")),
        ("mixed:ok", unsent("denied")),
        ("public:ok", unsent("denied")),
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
    for target in ["write_ok", "moved", "broken", "drop", "slow", "drip"] {
        assert_eq!(seen[format!("POST /v1/{target}")], 1, "{target}: {seen}");
    }
    assert_eq!(seen["GET /v1/redirected"], Value::Null);
    assert_eq!(seen["POST /v1/redirected"], Value::Null);
    assert_eq!(seen["key /v1/write_ok"], "key-1");
    assert_eq!(
        seen["body /v1/write_ok"],
        r#"{"amount":1200,"meta":{"order":"order-1"}}"#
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
    for file in ["src/main.aivl", "src/orders.aivl"] {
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
            "order ord-key-1, then order ord-key-1\n"
        );
        assert!(out.stderr.is_empty(), "{out:?}");
        silent_about_the_credential(&out);
    }
    // Trust only the operator's roots, and require the credential.
    let untrusted = Command::new(KIT)
        .arg("run")
        .arg(temp.path())
        .env("SHOP_TOKEN", SECRET)
        .env_remove("AIV_OUTBOUND_CA_FILE")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&untrusted.stdout),
        "not sent, then not sent\n"
    );
    silent_about_the_credential(&untrusted);
    let malformed = Command::new(KIT)
        .arg("run")
        .arg(temp.path())
        .env("SHOP_TOKEN", "synthetic credential\r\nX-Injected: 1")
        .env(
            "AIV_OUTBOUND_CA_FILE",
            provider.dir.path().join("roots.pem"),
        )
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&malformed.stdout),
        "not sent, then not sent\n"
    );
    let seen = provider.report();
    assert_eq!(seen["POST /v1/orders"], 2, "{seen}");
    assert_eq!(seen["GET /v1/orders/key-1"], 2, "{seen}");
}
