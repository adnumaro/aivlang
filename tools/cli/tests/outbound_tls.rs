//! Exercise the restricted client against a local TLS provider that misbehaves.
//! These tests open loopback sockets. Run them with `just outbound-check`.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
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
        r#"form outbound

host: $host
port: $port
timeout_ms: $timeout
max_bytes: 4096
secret_env: PAYMENTS_TOKEN
test_loopback: $loopback
body: json
fixed: none
keep: request-id claimed, x-echo claimed
error: Problem
"#,
    ),
    (
        ".probe.form",
        r#"form call

method: GET
path: /v1/{target}
inputs: ProbeInput
reply: Charge
accept: 200 claimed
refuse: 402 claimed
"#,
    ),
    (
        ".send.form",
        r#"form call

method: POST
path: /v1/{target}
inputs: SendInput
reply: Short
accept: 200 claimed
refuse: none
"#,
    ),
    (
        ".shape",
        r#"newtype Key String
newtype Order String

set Status claimed
  paid

record Line claimed
  n Int

record Short claimed
  id String
  amount Int

record Problem claimed
  code String at error.code

record Charge claimed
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

/// `aivk check` reads a recording through a stand-in for the connection. The
/// provider's replies, written down as samples, must land where the same
/// replies landed over TLS, with the same cause. A sample cannot state two
/// headers of one name, an interim response, silence or a deadline.
fn recorded_like_live(root: &Path, live: &Value) {
    let good =
        r#"{"id":"ch_1","status":"paid","amount":1200,"extra":{"lines":[]},"internal":"dropped"}"#;
    let length = |n: usize| format!("content-length = \"{n}\"");
    let sized = |status: u16, body: &str| (status, length(body.len()), body.to_owned());
    let chunked = "transfer-encoding = \"chunked\"";
    let many: Vec<_> = (1..=80).map(|n| format!("x-{n} = \"a\"")).collect();
    let replies = [
        ("ok", sized(200, good)),
        ("chunked", (200, chunked.into(), good.into())),
        ("until_close", (200, String::new(), good.into())),
        ("created", sized(201, good)),
        ("redirect", sized(302, "")),
        ("missing", sized(404, "")),
        (
            "declined",
            sized(
                402,
                r#"{"error":{"type":"card_error","code":"card_declined"}}"#,
            ),
        ),
        ("declined_page", sized(402, "")),
        (
            "other_status",
            sized(200, r#"{"id":"ch_1","status":"mystery","amount":1200}"#),
        ),
        ("truncated", (200, length(400), good.into())),
        ("large", (200, length(4097), String::new())),
        (
            "large_chunked",
            (200, chunked.into(), " ".repeat(4096) + good),
        ),
        (
            "large_close",
            (200, String::new(), good.to_owned() + &" ".repeat(8192)),
        ),
        (
            "both_lengths",
            (
                200,
                format!("{}, {chunked}", length(good.len())),
                good.into(),
            ),
        ),
        ("many_headers", (200, many.join(", "), good.into())),
        ("not_json", sized(200, "<html></html>")),
        ("trailing", sized(200, &format!("{good}{{}}"))),
        (
            "wrong_type",
            sized(200, r#"{"id":7,"status":"paid","amount":1200}"#),
        ),
        (
            "absent_field",
            sized(200, r#"{"id":"ch_1","status":"paid"}"#),
        ),
        (
            "repeated_field",
            sized(
                200,
                r#"{"id":"ch_1","id":"ch_2","status":"paid","amount":1200}"#,
            ),
        ),
    ];
    let mut samples = String::new();
    let mut landed = Vec::new();
    for (name, (status, headers, body)) in &replies {
        let result = &live[format!("honest:{name}")];
        let outcome = match &result["unknown"] {
            Value::Null if result.get("answered").is_some() => "Answered".into(),
            Value::Null => "Refused".into(),
            Value::Number(status) => format!("Unknown(Status({status}))"),
            cause => match cause.as_str().unwrap() {
                "too_large" => "Unknown(TooLarge)".into(),
                "interrupted" => "Unknown(Interrupted)".into(),
                "unexpected" => "Unknown(Unexpected)".into(),
                other => panic!("{other}"),
            },
        };
        // State another outcome, so that the report shows each one with its cause.
        let expect = if outcome == "Answered" {
            "Unknown"
        } else {
            "Answered"
        };
        samples += &format!(
            "[probe.{name}]\nexpect = \"{expect}\"\nstatus = {status}\nheaders = {{ {headers} }}\nbody = {}\n",
            json!(body)
        );
        landed.push(format!(
            "samples/honest.toml · probe.{name} · expected {expect}, the host decodes {outcome}."
        ));
    }
    landed.sort();
    let digest: String = Sha256::digest(samples.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let manifest = fs::read_to_string(root.join("aiv.toml")).unwrap();
    let stated = manifest.replacen(
        "[outbound.honest]\n",
        &format!("[outbound.honest]\nsamples = '{digest}'\n"),
        1,
    );
    fs::write(root.join("aiv.toml"), stated).unwrap();
    fs::create_dir(root.join("samples")).unwrap();
    fs::write(root.join("samples/honest.toml"), samples).unwrap();
    let out = Command::new(KIT)
        .args(["check", "--json"])
        .arg(root)
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&out.stderr).unwrap();
    let message = report["message"].as_str().unwrap();
    let lines: Vec<_> = message.lines().collect();
    assert_eq!(lines.len(), landed.len(), "{message}");
    for (line, expected) in lines.iter().zip(&landed) {
        assert!(line.starts_with(expected), "{expected}\n{line}");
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
    recorded_like_live(temp.path(), &results);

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
    for dir in ["src", "samples"] {
        fs::create_dir(temp.path().join(dir)).unwrap();
    }
    for file in ["src/main.aivl", "src/orders.aivl", "samples/shop.toml"] {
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
