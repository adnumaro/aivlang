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
/// A credential that a reply can repeat as a number.
const DIGITS: &str = "902107712340";
/// What the Kit makes up for a contract that nobody approved.
const DOUBLE: &str = "aiv-test-credential";

struct Provider {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    ports: Value,
    dir: TempDir,
}

impl Provider {
    fn expecting(credential: &str) -> Self {
        let dir = tempdir().unwrap();
        let mut child = Command::new("escript")
            .arg("tests/outbound_tls/double.escript")
            .arg(dir.path().join("roots.pem"))
            .arg(credential)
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
        for name in ["PAYMENTS_TOKEN", "SHOP_TOKEN"] {
            // A case can give another value.
            if !command.get_envs().any(|(key, _)| key == name) {
                command.env(name, SECRET);
            }
        }
        command
            .env("ERL_CRASH_DUMP_SECONDS", "0")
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

/// Fill a form through the Kit, which alone writes one. `text` has a line for
/// each field. One with ? stays open.
fn fill_form(root: &Path, name: &str, text: &str) {
    let (name, part) = match name.split_once('.') {
        Some((name, part)) => (name, format!("{part}.")),
        None => (name, String::new()),
    };
    let given = text.lines().filter_map(|line| {
        let (field, value) = line.split_once(": ")?;
        (!value.starts_with('?')).then(|| format!("{part}{field}={value}"))
    });
    let mut command = Command::new(KIT);
    command.args(["form", &format!("outbound/{name}")]).args(given);
    let out = command.arg("--project").arg(root).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// The same destination as the table below, as filled contract files.
const CONTRACTS: [(&str, &str); 7] = [
    (
        "",
        r#"host: $host
port: $port
timeout_ms: $timeout
max_bytes: 4096
secret_env: PAYMENTS_TOKEN
test_loopback: $loopback
body: json
fixed: none
keep: request-id, x-echo
error: Problem
"#,
    ),
    (
        ".probe",
        r#"method: GET
path: /v1/{target}
reply: Charge
accept: 200
refuse: 402
"#,
    ),
    (
        ".send",
        r#"method: POST
path: /v1/{target}
reply: Short
accept: 200
refuse: none
"#,
    ),
    (
        ".aivl",
        r#"Key(String)
Order(String)

Status = Paid
Line(n Int)
Short(id String, amount Int)
Problem(code String)
Charge(id String, status Status, amount Int, note Result(String, Nil), lines List(Line))

ProbeInput(target String)
SendInput(target String, key Key, order Order, amount Int)
"#,
    ),
    (".Problem", "code: error.code\n"),
    (".Charge", "note: extra.note\nlines: extra.lines\n"),
    (
        ".SendInput",
        "key: header idempotency-key\norder: meta.order\n",
    ),
];

/// One destination per transport condition. All share the reply projection.
/// aiv.toml declares those of the test double. Contract files declare the same
/// and the real places, which only an approval reaches.
fn project(root: &Path, ports: &Value, contracts: bool) {
    let destinations = [
        ("honest", "localhost", "honest", 10_000, true),
        ("hasty", "localhost", "honest", 3_000, true),
        ("wrong_name", "localhost", "wrong_name", 10_000, true),
        ("expired", "localhost", "expired", 10_000, true),
        ("untrusted", "localhost", "untrusted", 10_000, true),
        ("plain", "localhost", "plain", 10_000, true),
        ("silent", "localhost", "silent", 1_000, true),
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
        ("unknown", "unknown.example.test", "refused", 10_000, false),
    ];
    let destinations = destinations.into_iter().filter(|d| contracts || d.4);
    let destinations: Vec<_> = destinations.collect();
    let grants: Vec<_> = destinations
        .iter()
        .map(|d| format!("Http<{}>", d.0))
        .collect();
    let mut manifest = format!(
        "entry = 'main'\n[modules.main]\nexports = ['main']\n[modules.gateway]\nexports = {:?}\ngrants = {grants:?}\n",
        destinations
            .iter()
            .flat_map(|d| [d.0.to_string(), format!("{}_write", d.0)])
            .collect::<Vec<_>>()
    );
    let mut source = String::new();
    if contracts {
        fs::create_dir_all(root.join("contracts/outbound")).unwrap();
    }
    for (name, host, port, timeout, loopback) in destinations.iter().copied() {
        // The types give the two texts one each. The provider sees no change.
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
                if file == ".aivl" {
                    let to = root.join(format!("contracts/outbound/{name}{file}"));
                    fs::write(to, filled).unwrap();
                } else {
                    fill_form(root, &format!("{name}{file}"), &filled);
                }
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

/// Keys that the project cannot reach, and the trust file that lists them.
struct Operator {
    dir: TempDir,
}

impl Operator {
    fn new(project: &str) -> Self {
        let operator = Self {
            dir: tempdir().unwrap(),
        };
        let mut trust = format!("project {project}\n");
        for (role, name) in [("approver", "alice"), ("recorder", "rita")] {
            let out = Command::new(KIT)
                .args(["contract", "key", name, "--key", &operator.file(name)])
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            let said = String::from_utf8(out.stdout).unwrap();
            let public = said.trim_end().rsplit(' ').next().unwrap();
            trust += &format!("{role} {name} {public}\n");
        }
        fs::write(operator.file("trust"), trust).unwrap();
        operator
    }

    /// One that has approved every destination of `project`.
    fn of_all(root: &Path) -> Self {
        let operator = Self::new("outcomes");
        let approver = &operator;
        let folder = fs::read_dir(root.join("contracts/outbound")).unwrap();
        let names = folder.filter_map(|entry| {
            let file = entry.unwrap().file_name().into_string().unwrap();
            file.strip_suffix(".aivf").map(str::to_owned)
        });
        let names: Vec<_> = names.collect();
        assert_eq!(names.len(), 12);
        // Each approval is of its own contract and of the same program.
        for some in names.chunks(3) {
            std::thread::scope(|scope| {
                for name in some {
                    scope.spawn(move || approver.approve(root, name));
                }
            });
        }
        operator
    }

    fn file(&self, name: &str) -> String {
        self.dir.path().join(name).to_str().unwrap().into()
    }

    /// Read what the key would sign, and sign that.
    fn approve(&self, root: &Path, name: &str) -> String {
        let seal = |more: &[&str]| {
            let out = Command::new(KIT)
                .args(["contract", "seal", name])
                .arg(root)
                .args(["--key", &self.file("alice")])
                .args(more)
                .env("AIV_TRUST_FILE", self.file("trust"))
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        let review = seal(&[]);
        assert!(review.contains("Nothing is signed."), "{review}");
        let expect = review.split("--expect ").last().unwrap().trim();
        let said = seal(&["--expect", expect]);
        assert!(
            said.starts_with("Signed ") && said.contains(" · alice"),
            "{said}"
        );
        review
    }
}

fn build(root: &Path, credential: &str, trust: Option<&Operator>) {
    let mut command = Command::new(KIT);
    if let Some(operator) = trust {
        command.env("AIV_TRUST_FILE", operator.file("trust"));
    }
    let out = command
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
    // A contract says of each reply that nobody recorded it.
    let origin = match root.join("contracts").exists() {
        true => "origin = \"written\"\n",
        false => "",
    };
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
            "[probe.{name}]\n{origin}expect = \"{expect}\"\nstatus = {status}\nheaders = {{ {headers} }}\nbody = {}\n",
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
        &format!(
            "[outbound.honest]\nsamples = {{ replies = {}, sha256 = '{digest}' }}\n",
            replies.len()
        ),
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
    // The report also lists fields that none of these replies fills.
    let lines: Vec<_> = message
        .lines()
        .filter(|line| line.contains(" · probe."))
        .collect();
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
    // Nobody can sign for a table, so the host makes a credential up.
    let mut provider = Provider::expecting(if contracts { SECRET } else { DOUBLE });
    let temp = tempdir().unwrap();
    project(temp.path(), &provider.ports, contracts);
    // The artifact names the variable and is independent of its value.
    let artifact = temp.path().join("build/main.escript");
    let other = temp.path().join("other.escript");
    let operator = contracts.then(|| {
        // Some of these destinations are real places. Without an approval there
        // is no program that could reach them.
        for command in ["run", "build"] {
            let out = Command::new(KIT)
                .arg(command)
                .arg(temp.path())
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stderr).to_string();
            assert!(!out.status.success() && said.contains("U011"), "{said}");
        }
        assert!(!artifact.exists());
        Operator::of_all(temp.path())
    });
    build(
        temp.path(),
        "another-synthetic-credential",
        operator.as_ref(),
    );
    fs::rename(&artifact, &other).unwrap();
    build(temp.path(), SECRET, operator.as_ref());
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
        ("loopback:ok", unsent("denied")),
        ("private:ok", unsent("denied")),
        ("metadata:ok", unsent("denied")),
        ("mixed:ok", unsent("denied")),
    ];
    // A table holds no real place. See `project`.
    let real = [
        "local", "loopback", "private", "metadata", "mixed", "unknown",
    ];
    let real = |name: &str| real.contains(&name.split(':').next().unwrap());
    let cases: Vec<_> = cases
        .into_iter()
        .filter(|(name, _)| contracts || !real(name))
        .collect();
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
    if contracts {
        // A malformed credential denies the call before a connection.
        let mut command = Command::new("escript");
        command.arg("tests/outbound_tls/observe.escript");
        command.arg(&artifact).arg("honest:ok");
        let roots = provider.dir.path().join("roots.pem");
        let out = command
            .env("PAYMENTS_TOKEN", "synthetic credential\r\nX-Injected: 1")
            .env("AIV_OUTBOUND_CA_FILE", roots)
            .output()
            .unwrap();
        let results: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(results["honest:ok"], unsent("denied"), "{out:?}");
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

/// A credential of digits alone also fits in a declared number. The same reply
/// is an answer to a client that holds another credential. Only an approved
/// destination gets a credential from the environment.
#[test]
fn a_number_cannot_carry_the_credential() {
    let provider = Provider::expecting(DIGITS);
    let temp = tempdir().unwrap();
    project(temp.path(), &provider.ports, true);
    build(temp.path(), SECRET, Some(&Operator::of_all(temp.path())));
    for (held, outcome) in [(DIGITS, "unknown"), (SECRET, "answered")] {
        let observed = provider.host(
            Command::new("escript")
                .arg("tests/outbound_tls/observe.escript")
                .arg(temp.path().join("build/main.escript"))
                .arg("honest:reflect_number")
                .env("PAYMENTS_TOKEN", held),
        );
        assert!(observed.status.success(), "{observed:?}");
        let results: Value = serde_json::from_slice(&observed.stdout).unwrap();
        let result = &results["honest:reflect_number"];
        assert!(result[outcome] != Value::Null, "{result}");
    }
}

#[test]
fn the_packaged_example_runs_without_exposing_its_credential() {
    let mut provider = Provider::expecting(DOUBLE);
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
    // The two seconds of the example include the handshake, which takes longer
    // on a loaded machine. This test is not about the deadline.
    let manifest = manifest.replacen("port = 8443", &port, 1).replacen(
        "timeout_ms = 2000",
        "timeout_ms = 20000",
        1,
    );
    assert!(manifest.contains(&port) && manifest.contains("timeout_ms = 20000"));
    fs::write(temp.path().join("aiv.toml"), manifest).unwrap();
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
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(
            said.starts_with("Advisory · shop · ") && said.lines().count() == 1,
            "{said}"
        );
        silent_about_the_credential(&out);
    }
    // Trust only the operator's roots.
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
    // Nobody signed for this place, so the host never reads what the environment
    // holds under the name that the table gives.
    let out = provider.host(
        Command::new(KIT)
            .arg("run")
            .arg(temp.path())
            .env("SHOP_TOKEN", "synthetic credential\r\nX-Injected: 1"),
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "order ord-key-1, then order ord-key-1\n"
    );
    let seen = provider.report();
    assert_eq!(seen["POST /v1/orders"], 3, "{seen}");
    assert_eq!(seen["GET /v1/orders/key-1"], 3, "{seen}");
    assert_eq!(seen["authorized"], seen["honest requests"], "{seen}");
}

/// Describe a provider from what it sends. Nobody writes a reply by hand here:
/// an operator approves the place and the inputs, the Kit records, and the
/// author only chooses what the program reads.
#[test]
fn the_kit_records_a_provider_that_nobody_described() {
    // The environment holds SECRET all the time. This double knows the
    // credential that the Kit makes up, and counts who sends it.
    let mut provider = Provider::expecting(DOUBLE);
    let dir = tempdir().unwrap();
    let root = dir.path();
    let example = Path::new("../../examples/gateway");
    fs::create_dir(root.join("src")).unwrap();
    for file in [
        "aiv.toml",
        "src/adapter.aivl",
        "src/domain.aivl",
        "src/payment.aivl",
    ] {
        fs::copy(example.join(file), root.join(file)).unwrap();
    }
    // This author calls the kind of an error by another name.
    let adapter = root.join("src/adapter.aivl");
    let code = fs::read_to_string(&adapter).unwrap();
    let own = code
        .replace("ApiError(kind, code)", "ApiError(error_type, code)")
        .replace("named(code,kind))", "named(code,error_type))");
    assert_eq!(own.matches("error_type").count(), 2);
    fs::write(&adapter, own).unwrap();
    let aivk = |provider: &Provider, args: &[&str]| {
        let mut command = Command::new(KIT);
        command
            .args(args)
            .current_dir(root)
            .env("GATEWAY_KEY", SECRET);
        let out = provider.host(&mut command);
        silent_about_the_credential(&out);
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    let done = |provider: &Provider, args: &[&str]| {
        let (ok, text) = aivk(provider, args);
        assert!(ok, "{args:?} {text}");
        text
    };
    let refused = |provider: &Provider, args: &[&str], why: &str| {
        let (ok, text) = aivk(provider, args);
        assert!(!ok && text.contains(why), "{args:?} {text}");
    };
    let place = |file: &str| root.join("contracts/outbound").join(file);
    let samples = || fs::read_to_string(root.join("samples/gateway.toml")).unwrap();
    let listed = |name: &str| {
        let mut command = Command::new(KIT);
        command.args(["form", &format!("outbound/{name}"), "--project"]).arg(root);
        String::from_utf8(command.output().unwrap().stdout).unwrap()
    };

    let port = provider.ports["honest"].to_string();
    let form = format!(
        "host: localhost\nport: {port}\ntimeout_ms: 20000\nmax_bytes: 16384\nsecret_env: GATEWAY_KEY\ntest_loopback: true\nbody: form\nfixed: gateway-version \"2026-11-01\"\nkeep: request-id\nerror: ApiError\n"
    );
    fill_form(root, "gateway", &form);
    fill_form(
        root,
        "gateway.charge",
        "method: POST\npath: /v1/charges\nreply: Charge\naccept: ?\nrefuse: none\n",
    );
    fill_form(
        root,
        "gateway.search",
        "method: GET\npath: /v1/charges?delivery={delivery}\nreply: Page\naccept: 200\nrefuse: none\n",
    );
    let inputs = "Ticket(String)\nOrder(String)\n\nChargeInput(key Ticket, amount Int, currency String, order Order, delivery Ticket)\nSearchInput(delivery Ticket)\n";
    fs::write(place("gateway.aivl"), inputs).unwrap();
    fill_form(
        root,
        "gateway.ChargeInput",
        "key: header idempotency-key\norder: metadata.order\ndelivery: metadata.delivery\n",
    );
    let charge = |sample: &str, order: &str, key: &str| -> Vec<String> {
        let mut args = vec![
            "contract".into(),
            "record".into(),
            format!("gateway.charge.{sample}"),
        ];
        for (name, value) in [
            ("key", key),
            ("amount", "1250"),
            ("currency", "eur"),
            ("order", order),
            ("delivery", key),
        ] {
            args.extend(["--input".into(), format!("{name}={value}")]);
        }
        args
    };
    let paid = charge("paid", "good-1", "t-1");
    let paid: Vec<&str> = paid.iter().map(String::as_str).collect();

    // Where no key is trusted, a double needs no approval. Without every input
    // nothing reaches the network.
    refused(&provider, &paid[..5], "Nothing was sent");
    refused(
        &provider,
        &[&paid[..], &["--input", "amount=2"]].concat(),
        "Nothing was sent",
    );
    assert_eq!(provider.report()["honest connections"], Value::Null);

    let said = done(&provider, &paid);
    assert!(
        said.contains("charge.paid · status 200") && said.contains("expect Answered"),
        "{said}"
    );
    assert!(samples().contains(&format!("origin = \"recorded localhost:{port} ")));
    let whole = "\nCharge is not declared. Keep what the program reads of charge.paid, in contracts/outbound/gateway.aivl:\nCharge(amount Int, currency String, id String, livemode Bool, delivery String, order String, object String, status String)\n";
    assert!(said.contains(whole), "{said}");

    // The author keeps what the program reads. The Kit finds where it is.
    let declare = |more: &str| {
        let text = fs::read_to_string(place("gateway.aivl")).unwrap();
        fs::write(place("gateway.aivl"), text + more).unwrap();
    };
    declare(
        "\nStatus = Succeeded | Failed\nCharge(id String, status Status, amount Int, currency String, order String)\n",
    );
    let said = done(&provider, &["contract", "fill", "gateway"]);
    assert!(
        said.starts_with("Filled contracts/outbound/gateway.aivf from 1 recording:\nCharge.order=metadata.order · shown by charge.paid\n"),
        "{said}"
    );
    fill_form(root, "gateway.charge", "accept: 200\nrefuse: 402");
    let declined = charge("declined", "declined-2", "t-2");
    let declined: Vec<&str> = declined.iter().map(String::as_str).collect();
    assert!(done(&provider, &declined).contains("status 402"));
    done(
        &provider,
        &[
            "contract",
            "record",
            "gateway.search.one",
            "--input",
            "delivery=t-1",
        ],
    );
    // One place has no name that the Kit could find, so the author gives it.
    declare("ApiError(error_type String, code Result(String, Nil))\nPage(charges List(Charge))\n");
    // The Kit writes what the recordings show and says what is left, and nothing
    // builds until then.
    let why = "Page.charges · search.one has no value at charges. Say where it is, as aivk form outbound/gateway Page.charges=key.key.";
    let said = done(&provider, &["contract", "fill", "gateway"]);
    let left =
        "\nU005 · 1 open, first Page.charges · Written, but nothing builds until it is closed.\n";
    assert!(said.ends_with(left) && said.contains(why), "{said}");
    refused(&provider, &["check"], why);
    fill_form(root, "gateway.Page", "charges: data");
    assert_eq!(
        listed("gateway.ApiError"),
        "ApiError.error_type=error.type · shown by charge.declined\nApiError.code=error.code · shown by charge.declined\nNot read by ApiError · error.message String\n"
    );
    assert_eq!(
        listed("gateway.Page"),
        "Page.charges=data · shown by search.one\nNot read by Page · has_more Bool, object String\n"
    );
    // One thing is left that this provider never sent. The author is done, and
    // an operator decides on it.
    let said = done(&provider, &["check"]);
    for part in [
        "3 outbound samples",
        "Claimed · gateway · 1 without a recording: Status.failed",
        "Advisory · gateway · Your part is done.",
    ] {
        assert!(said.contains(part), "{said}");
    }

    // A request leaves once, whatever comes back.
    let before = samples();
    refused(
        &provider,
        &paid,
        "already has charge.paid. Nothing was sent.",
    );
    let lost = charge("lost", "lost-3", "t-3");
    let lost: Vec<&str> = lost.iter().map(String::as_str).collect();
    refused(&provider, &lost, "The provider may have acted on it.");
    let seen = provider.report();
    for order in ["good-1", "declined-2", "lost-3"] {
        assert_eq!(seen[format!("attempts {order}")], 1, "{seen}");
    }
    // The variable that the contract names was never sent to the double.
    assert_eq!(seen["authorized"], seen["honest requests"]);
    let rehearsed = seen["authorized"].clone();

    // A recorder signs with a key that the project cannot reach, and only a
    // signed recording counts for an approver.
    let operator = Operator::new("payments");
    let file = |name: &str| operator.file(name);
    let trusted = |provider: &Provider, args: &[&str]| {
        let mut command = Command::new(KIT);
        command
            .args(args)
            .current_dir(root)
            .env("GATEWAY_KEY", SECRET)
            .env("AIV_TRUST_FILE", file("trust"));
        let out = provider.host(&mut command);
        silent_about_the_credential(&out);
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let unsigned = samples();
    let sign = ["contract", "seal", "gateway", "--key", &file("alice")];
    assert!(trusted(&provider, &sign).contains("No trusted recorder signed this recording"));
    fs::remove_file(root.join("samples/gateway.toml")).unwrap();
    let rita = file("rita");
    let wrong = file("alice");
    let again = charge("again", "good-4", "t-4");
    let again: Vec<&str> = again.iter().map(String::as_str).collect();
    let by_rita = [&again[..], &["--key", &rita]].concat();
    // Where keys are trusted, a double is approved like any other place, before
    // anybody has recorded it.
    let said = trusted(&provider, &by_rita);
    assert!(said.contains("U006"), "{said}");
    operator.approve(root, "gateway");
    let said = trusted(&provider, &[&again[..], &["--key", &wrong]].concat());
    assert!(said.contains("does not list this key"), "{said}");
    let said = trusted(&provider, &again);
    assert!(
        said.contains("a trusted recorder records, with --key"),
        "{said}"
    );
    assert_eq!(provider.report()["attempts good-4"], Value::Null);
    let one = [
        "contract",
        "record",
        "gateway.search.one",
        "--input",
        "delivery=t-4",
    ];
    let no = charge("no", "declined-5", "t-5");
    let no: Vec<&str> = no.iter().map(String::as_str).collect();
    let record = |provider: &Provider, args: &[&str]| {
        let said = trusted(provider, &[args, &["--key", &rita]].concat());
        assert!(said.contains("Recorded samples/gateway.toml"), "{said}");
        said
    };
    record(&provider, &again);
    let said = record(&provider, &one);
    assert!(said.contains("charge.refuse 402"), "{said}");
    // An approved contract sends what the environment holds.
    let seen = provider.report();
    assert_eq!(seen["attempts good-4"], 1);
    assert_eq!(seen["authorized"], rehearsed);
    let review = operator.approve(root, "gateway");
    let from = format!(
        "\n  search.one · recorded at localhost:{} on ",
        provider.ports["honest"]
    );
    let line = review.split(&from).nth(1).expect("the new recording");
    let line = line.lines().next().unwrap();
    assert!(
        line.contains(", signed by rita · HTTP 200 · expected "),
        "{line}"
    );
    // They serve no other contract, also for the same place and call.
    fs::copy(place("gateway.aivl"), place("twin.aivl")).unwrap();
    fill_form(root, "twin", &form);
    fill_form(
        root,
        "twin.charge",
        "method: POST\npath: /v1/charges\nreply: Charge\naccept: 200\nrefuse: 402\n",
    );
    fill_form(
        root,
        "twin.search",
        "method: GET\npath: /v1/charges?delivery={delivery}\nreply: Page\naccept: 200\nrefuse: none\n",
    );
    let twin = root.join("samples/twin.toml");
    fs::copy(root.join("samples/gateway.toml"), &twin).unwrap();
    let said = trusted(
        &provider,
        &["contract", "seal", "twin", "--key", &file("alice")],
    );
    assert!(
        said.contains("signed this recording for this contract"),
        "{said}"
    );
    fs::remove_file(twin).unwrap();
    for file in ["twin.aivf", "twin.aivl"] {
        fs::remove_file(place(file)).unwrap();
    }
    // The same recordings serve no other project of the same recorder.
    let other = Operator {
        dir: tempdir().unwrap(),
    };
    let text = fs::read_to_string(file("trust")).unwrap();
    let text = text.replacen("project payments", "project refunds", 1);
    fs::write(other.file("trust"), text).unwrap();
    let out = Command::new(KIT)
        .args(sign)
        .current_dir(root)
        .env("AIV_TRUST_FILE", other.file("trust"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(!out.status.success(), "{said}");
    assert!(
        said.contains("signed this recording for this contract"),
        "{said}"
    );
    // One more recording proves two claims. The approval still stands: what the
    // program does is the same, and evidence needs nobody.
    let said = record(&provider, &no);
    assert!(!said.contains("charge.refuse 402"), "{said}");
    assert_eq!(samples().matches(" rita ").count(), 3);
    let said = trusted(&provider, &["check"]);
    assert!(
        said.contains("Approved · gateway · alice ") && !said.contains("Advisory"),
        "{said}"
    );
    assert!(!said.contains("seal"), "{said}");
    let said = trusted(&provider, &["check", "--json"]);
    assert!(said.contains(r#""unsealed":["charge.no"]"#), "{said}");
    // A real place takes a trusted approval and a recorder's key, before any
    // connection.
    fill_form(
        root,
        "gateway",
        "host: pay.example.test\ntest_loopback: false",
    );
    refused(
        &provider,
        &[
            "contract",
            "record",
            "gateway.search.two",
            "--input",
            "delivery=t-4",
        ],
        "U006",
    );
    done(&provider, &["contract", "seal", "gateway"]);
    let said = trusted(
        &provider,
        &[
            "contract",
            "record",
            "gateway.search.two",
            "--input",
            "delivery=t-4",
            "--key",
            &rita,
        ],
    );
    assert!(said.contains("0 of 1 approvals"), "{said}");
    fill_form(root, "gateway", "host: localhost\ntest_loopback: true");
    fs::write(root.join("samples/gateway.toml"), unsigned).unwrap();

    // A place without the right certificate gets no request.
    let expired = provider.ports["expired"].to_string();
    fill_form(root, "gateway", &format!("port: {expired}"));
    refused(&provider, &lost, "Nothing was sent · tls");
    // A reply that carries the credential never reaches the tree.
    fill_form(root, "gateway", &format!("port: {port}"));
    fill_form(root, "gateway.search", "path: /v1/{delivery}");
    for echo in ["reflect", "reflect_undeclared", "reflect_escaped"] {
        let input = format!("delivery={echo}");
        let args = [
            "contract",
            "record",
            "gateway.search.echo",
            "--input",
            &input,
        ];
        refused(&provider, &args, "contains the credential");
    }
    assert_eq!(samples(), before);
    assert!(!before.contains(SECRET));
}

/// A catalogue whose object keys are data and whose values have several forms.
/// One reply is recorded. The program then meets replies that nobody recorded.
#[test]
fn data_keys_and_alternatives_arrive_as_types() {
    let mut provider = Provider::expecting(DOUBLE);
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("contracts/outbound")).unwrap();
    fs::create_dir(root.join("src")).unwrap();
    let program = |id: &str| {
        let main = format!(
            r#"main!Http<parts>,Print =
  result = parts.find("{id}")
  result |> told print

told result = case result
  Answered(reply: Found(all), ..) -> listed(all)
  Refused(..) -> "refused"
  Unsent(_) -> "not sent"
  outbound.Unknown(..) -> "unknown"

listed all = case all
  [] -> "."
  [part, ..rest] -> one(part) <> listed(rest)

one part Part = part.id <> ":" <> facts(part.facts) <> " "

facts found = case found
  Ok(all) -> each(all)
  Error(_) -> "none"

each all = case all
  [] -> ""
  [Fact(value), ..rest] -> datum(value) <> "," <> each(rest)

datum value = case value
  Quantity(unit) -> unit
  Note(text) -> text
  parts.Unknown -> "?"
"#
        );
        fs::write(root.join("src/main.aivl"), main).unwrap();
    };
    program("44469");
    let types = "FindInput(ids String)\n\nFound(parts List(Part))\nPart(id String, facts Result(List(Fact), Nil))\nFact(datum Datum)\nDatum = Quantity(unit String) | Note(text String) | Unknown\n";
    for (file, text) in [
        ("aiv.toml", "entry = \"main\"\n\n[modules.main]\nimports = [\"aiv/console\"]\nexports = [\"main\"]\ngrants = [\"Print\", \"Http<parts>\"]\n".to_owned()),
        ("contracts/outbound/parts.aivl", types.into()),
    ] {
        fs::write(root.join(file), text).unwrap();
    }
    let form = format!(
        "host: localhost\nport: {}\ntimeout_ms: 20000\nmax_bytes: 16384\nsecret_env: PARTS_KEY\ntest_loopback: true\nbody: json\nfixed: none\nkeep: none\nerror: none\n",
        provider.ports["honest"]
    );
    fill_form(root, "parts", &form);
    fill_form(
        root,
        "parts.find",
        "method: GET\npath: /v1/parts?ids={ids}\nreply: Found\naccept: 200\nrefuse: none\n",
    );
    fill_form(root, "parts.Part", "id: {key}\n");
    fill_form(
        root,
        "parts.Datum",
        "by: type\nNote: string\nNote.text: value\n",
    );
    let kit = |args: &[&str]| {
        let mut command = Command::new(KIT);
        provider.host(command.args(args).current_dir(root))
    };
    let out = kit(&[
        "contract",
        "record",
        "parts.find.two",
        "--input",
        "ids=44469",
    ]);
    assert!(out.status.success(), "{out:?}");
    // The Kit finds the last place, and nothing is left to claim.
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(
        said.contains("\nDatum.Quantity.unit=value.unit · shown by find.two\n")
            && !said.contains("Claimed"),
        "{said}"
    );
    for (id, printed) in [
        ("44469", "-1:none 44469:g,zinc,?, .\n"),
        ("absent", "-1:none .\n"),
        ("none", ".\n"),
        // A form that the contract does not list, and a key with the credential.
        ("7", "unknown\n"),
        ("leak", "unknown\n"),
    ] {
        program(id);
        let out = kit(&["run"]);
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            printed,
            "{id} {out:?}"
        );
        assert!(!String::from_utf8_lossy(&out.stderr).contains("leak"));
    }
    // A fixed text goes out as it stands, and the sign that no address has is encoded.
    let paths = [
        ("/v1/parts/all:x@y,z?ids={ids}", "/v1/parts/all:x@y,z?ids=7"),
        ("/v1/a|b?ids={ids}", "/v1/a%7Cb?ids=7"),
        ("/v1/parts?of=a|b:c&ids={ids}", "/v1/parts?of=a%7Cb:c&ids=7"),
    ];
    program("7");
    // What was recorded is another request, and a check compares the two.
    let (samples, away) = (root.join("samples"), root.join("away"));
    fs::rename(&samples, &away).unwrap();
    for (path, _) in paths {
        fill_form(root, "parts.find", &format!("path: {path}\n"));
        kit(&["run"]);
    }
    fill_form(root, "parts.find", "path: /v1/parts?ids={ids}\n");
    fs::rename(&away, &samples).unwrap();
    // A constructor for every other text has any name, also one that the host's own
    // words have. The program takes its branch.
    let types = root.join("contracts/outbound/parts.aivl");
    let listed = fs::read_to_string(&types).unwrap();
    let more = listed.replace(" | Unknown", " | Unknown | None(String)");
    assert_ne!(more, listed);
    fs::write(&types, more).unwrap();
    program("7");
    let main = root.join("src/main.aivl");
    let code = fs::read_to_string(&main).unwrap() + "  None(text) -> \"other \" <> text\n";
    fs::write(&main, code).unwrap();
    let out = kit(&["run"]);
    let said = String::from_utf8_lossy(&out.stdout);
    assert_eq!(said, "7:other colour, .\n", "{out:?}");
    fs::write(&types, listed).unwrap();
    // Now an item that does not fit is lost alone. A credential is no such item
    // and still refuses the whole reply.
    let types = root.join("contracts/outbound/parts.aivl");
    let mut text = fs::read_to_string(&types).unwrap();
    for ty in ["Part", "Fact"] {
        text = text.replace(&format!("List({ty})"), &format!("List(Result({ty}, Nil))"));
    }
    fs::write(&types, text).unwrap();
    for (id, printed) in [
        ("44469", "-1:none 44469:g,zinc,?, .\n"),
        ("7", "7:lost, .\n"),
        ("odd", "lost 8:lost,oil, .\n"),
        ("leak", "unknown\n"),
    ] {
        program(id);
        let main = root.join("src/main.aivl");
        let mut code = fs::read_to_string(&main).unwrap();
        for (from, to) in [
            (
                "  [part, ..rest]",
                "  [Error(_), ..rest] -> \"lost \" <> listed(rest)\n  [Ok(part), ..rest]",
            ),
            (
                "  [Fact(value), ..rest]",
                "  [Error(_), ..rest] -> \"lost,\" <> each(rest)\n  [Ok(Fact(value)), ..rest]",
            ),
        ] {
            assert!(code.contains(from), "{from}");
            code = code.replace(from, to);
        }
        fs::write(&main, code).unwrap();
        let out = kit(&["run"]);
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            printed,
            "{id} {out:?}"
        );
    }
    let seen = provider.report();
    for (path, sent) in paths {
        assert_eq!(seen[format!("GET {sent}")], 1, "{path} {seen}");
    }
}
