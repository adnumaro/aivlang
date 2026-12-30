#![cfg(all(feature = "server", unix))]
//! Lose replies and kill the dispatcher around a real queue and ledger.
//! Needs a disposable PostgreSQL in AIV_TEST_DATABASE_URL and loopback sockets.
//! The payments example only supplies a manifest and pure Aiv decisions.
//! All payments, credentials and certificates are synthetic.
use postgres::{Client, NoTls};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufRead, BufReader, Read, Write},
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Output, Stdio},
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
use tempfile::{TempDir, tempdir};

#[path = "delivery/fault.rs"]
mod fault;
#[path = "delivery_postgres/promises.rs"]
mod promises;
#[path = "delivery_postgres/review.rs"]
mod review;
#[path = "delivery_postgres/routes.rs"]
mod routes;
#[path = "delivery_postgres/sequence.rs"]
mod sequence;
#[path = "delivery_postgres/served.rs"]
mod served;

mod projects;
#[path = "fixtures/startup.rs"]
mod startup;
use projects::KIT;

// Each trial runs a provider and several hosts. Leave CPU for the other
// trials and keep two schedulers for races inside each OTP process.
const TEST_OTP: &str = "+S 2:2 +A 1";
const TOKEN: &str = "synthetic-gateway-key";
/// What the host sends to a provider that aiv.toml declares, where no approval
/// can stand.
const HELD: &str = "aiv-test-credential";
/// The credential of a second approved provider.
const SECOND: &str = "synthetic-warehouse-token-81d4";

/// Bound the two pools of independent stories. The number of participants in
/// each race is part of the scenario and never depends on this budget.
fn story_workers(limit: usize, requested: Option<&str>) -> usize {
    let budget = match std::env::var("AIV_TEST_JOBS") {
        Err(std::env::VarError::NotPresent) => limit,
        value => value
            .ok()
            .and_then(|n| n.parse().ok())
            .filter(|n| (1..=16).contains(n))
            .expect("AIV_TEST_JOBS must be an integer from 1 to 16"),
    };
    let threads = std::env::var("RUST_TEST_THREADS")
        .ok()
        .and_then(|n| n.parse().ok());
    pool_size(limit, budget, threads, requested)
}

fn pool_size(
    limit: usize,
    budget: usize,
    threads: Option<usize>,
    requested: Option<&str>,
) -> usize {
    let workers = match requested {
        Some(value) => value
            .parse::<std::num::NonZeroUsize>()
            .expect("AIV_PROMISES_JOBS must be positive")
            .get(),
        None if matches!(threads, Some(0..=2)) => 2,
        None => limit,
    };
    workers.min(limit).min(budget)
}

thread_local! {
    /// Each text that an edit of a variant looks for, and whether a file had it.
    static LOOKED: std::cell::RefCell<BTreeMap<String, bool>> = const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// Replace a text in one file of an example. An edit sees every file, and
/// `copy` fails if none of them has the text. Otherwise a test would go on with
/// the example as it is, and pass.
trait Swap {
    fn swap(&self, from: &str, to: &str) -> String;
}

impl Swap for str {
    fn swap(&self, from: &str, to: &str) -> String {
        LOOKED.with_borrow_mut(|looked| {
            *looked.entry(from.to_owned()).or_default() |= self.contains(from);
        });
        self.replace(from, to)
    }
}

/// The call of the example under another name, in its form and its types.
fn renamed(text: String) -> String {
    let fields = [
        "method", "path", "sequence", "inputs", "reply", "accept", "refuse",
    ];
    fields
        .iter()
        .fold(text, |text, field| {
            text.swap(&format!("\ncharge.{field}="), &format!("\npay.{field}="))
        })
        .swap("=gateway.charge\n", "=gateway.pay\n")
        .swap("ChargeInput", "PayInput")
}

/// Another state of the queue asks for the call that `from` asks for.
fn also(text: String, from: &str, state: &str) -> String {
    let own = |line: &str| match line.strip_prefix(&format!("{from}.")) {
        Some(rest) if !rest.starts_with("lookup") => format!("{line}\n{state}.{rest}\n"),
        _ => format!("{line}\n"),
    };
    text.swap(&format!("\n{from}.send="), &format!("\n{from}.send="));
    text.lines().map(own).collect()
}

/// The queue waits in another state.
fn waiting(text: String, state: &str) -> String {
    let fields = ["send", "key", "request", "settle"];
    let lookup = fields.map(|field| match field {
        "send" => "lookup".to_owned(),
        field => format!("lookup_{field}"),
    });
    let all = fields.map(str::to_owned).into_iter().chain(lookup);
    let text = all.fold(text, |text, field| {
        let named = |state: &str| format!("\n{state}.{field}=");
        text.replace(&named("Pending"), &named(state))
    });
    text.replace("\npeople=Draft, Pending\n", &format!("\npeople=Draft, {state}\n"))
}

fn random() -> String {
    let mut bytes = [0; 32];
    File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

struct Trial {
    provider: Child,
    input: ChildStdin,
    output: Mutex<mpsc::Receiver<String>>,
    dir: TempDir,
    port: String,
    owner_url: String,
    service_url: String,
    sender_url: String,
    service: String,
    sender: String,
    ns: String,
    key: String,
    dispatch_key: String,
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = self.provider.kill();
        let _ = self.provider.wait();
        if let Ok(mut db) = Client::connect(&self.owner_url, NoTls) {
            let done = db.batch_execute(&format!(
                "DROP SCHEMA IF EXISTS aiv_events_{0} CASCADE; DROP SCHEMA IF EXISTS aiv_tx_{0} CASCADE; DROP ROLE {1}; DROP ROLE {2};",
                self.ns, self.service, self.sender
            ));
            if !thread::panicking() {
                done.unwrap();
            }
        }
    }
}

#[test]
fn service_startup_rejects_a_missing_address_and_bounds_a_stalled_host() {
    let address = "http://127.0.0.1:";
    let missing = startup::spawn(&mut Command::new("true"));
    assert_eq!(
        missing
            .wait_for(address, Duration::from_secs(5))
            .unwrap_err(),
        "Missing or unexpected service address"
    );
    let stalled = startup::spawn(Command::new("sleep").arg("60"));
    assert_eq!(
        stalled
            .wait_for(address, Duration::from_millis(100))
            .unwrap_err(),
        "Service startup timed out"
    );
    let failed = startup::spawn(
        Command::new("sh")
            .args(["-c", "echo 'P421 private marker' >&2"])
            .stderr(Stdio::piped()),
    );
    assert_eq!(
        failed
            .wait_for(address, Duration::from_secs(5))
            .unwrap_err(),
        "Missing or unexpected service address (P421)"
    );
    let noisy = startup::spawn(
        Command::new("sh")
            .args([
                "-c",
                "head -c 1048576 /dev/zero >&2 && echo http://127.0.0.1:123/ && echo after >&2",
            ])
            .stderr(Stdio::piped()),
    );
    let (child, line) = noisy.wait_for(address, Duration::from_secs(10)).unwrap();
    assert_eq!(line, "http://127.0.0.1:123/\n");
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert_eq!(out.stderr.len(), 1048576 + 6);
    assert!(out.stderr[..1048576].iter().all(|b| *b == 0));
    assert_eq!(&out.stderr[1048576..], b"after\n");
}

/// Only cache text read from the immutable examples. Each trial still applies
/// its own substitutions and edits to every listing, even when nothing changes.
fn listings(example: &Path) -> std::sync::Arc<[(String, String)]> {
    use std::sync::Arc;
    type Forms = Arc<[(String, String)]>;
    static EXAMPLES: Mutex<BTreeMap<PathBuf, Forms>> = Mutex::new(BTreeMap::new());
    let mut examples = EXAMPLES.lock().unwrap();
    examples
        .entry(example.to_owned())
        .or_insert_with(|| {
            projects::forms(example)
                .into_iter()
                .filter(|form| !form.starts_with("learns/"))
                .map(|form| {
                    let text = projects::listing(example, &form);
                    (form, text)
                })
                .collect()
        })
        .clone()
}

#[test]
fn copying_unchanged_delivery_forms_matches_refilling_them_with_the_kit() {
    for name in ["payments", "checkout", "feed"] {
        let project = projects::example(name);
        let root = project.path();
        let forms = listings(&Path::new("../../examples").join(name));
        assert!(!forms.is_empty(), "{name}");
        for (form, text) in forms.iter() {
            let file = root.join(format!("contracts/{form}.aivf"));
            let original = fs::read(&file).unwrap();
            assert_eq!(projects::listing(root, form), *text, "{name}/{form}");
            projects::refill(root, form, text);
            assert_eq!(fs::read(file).unwrap(), original, "{name}/{form}");
        }
    }
}

impl Trial {
    /// Nobody signs for the provider of most trials, so the host makes a credential
    /// up and never reads the one that the form names.
    fn new() -> Self {
        let trial = Self::empty();
        let app = trial.variant("app", |text| text);
        trial.operator("deploy", &app, &[]);
        assert_eq!(trial.install(&[])["skipped"], 0);
        let built = trial.quiet(Command::new(KIT).env("ERL_FLAGS", TEST_OTP).arg("build").arg(&app).output().unwrap());
        assert!(built.status.success());
        trial
    }

    /// Two logins, a namespace and a provider. No project is deployed.
    fn empty() -> Self {
        Self::expecting(HELD)
    }

    fn expecting(credential: &str) -> Self {
        let owner_url = std::env::var("AIV_TEST_DATABASE_URL").unwrap();
        let (_, endpoint) = owner_url.split_once('@').unwrap();
        assert!(!endpoint.contains(['@', ',', '?', '#']));
        assert!(endpoint.starts_with("127.0.0.1:") || endpoint.starts_with("localhost:"));
        let ns = format!("d_{}", &random()[..12]);
        let mut db = Client::connect(&owner_url, NoTls).unwrap();
        let mut login = |name: &str| {
            let password = random();
            db.batch_execute(&format!(
                "CREATE ROLE {name} LOGIN NOINHERIT PASSWORD '{password}'"
            ))
            .unwrap();
            format!("postgresql://{name}:{password}@{endpoint}")
        };
        let (service, sender) = (format!("payer_{ns}"), format!("sender_{ns}"));
        let (service_url, sender_url) = (login(&service), login(&sender));
        let dir = tempdir().unwrap();
        let mut provider = Command::new("escript")
            .env("ERL_FLAGS", TEST_OTP)
            .arg("tests/outbound_tls/double.escript")
            .arg(dir.path().join("roots.pem"))
            .arg(credential)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdout = provider.stdout.take().unwrap();
        let (tx, output) = mpsc::sync_channel(1);
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut trial = Self {
            input: provider.stdin.take().unwrap(),
            output: Mutex::new(output),
            provider,
            port: String::new(),
            service_url,
            sender_url,
            owner_url,
            service,
            sender,
            ns,
            key: random(),
            dispatch_key: random(),
            dir,
        };
        trial.port = trial.line()["honest"].to_string();
        trial
    }

    #[track_caller]
    fn operator(&self, action: &str, root: &Path, args: &[&str]) -> Output {
        let out = self
            .command(action, root)
            .args(args)
            .env_remove("AIV_DATABASE_URL")
            .env_remove("AIV_DISPATCH_DATABASE_URL")
            .env("AIV_ADMIN_DATABASE_URL", &self.owner_url)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        self.quiet(out)
    }

    #[track_caller]
    fn install(&self, extra: &[&str]) -> Value {
        self.installs(&self.dir.path().join("app"), extra)
    }

    #[track_caller]
    fn installs(&self, root: &Path, extra: &[&str]) -> Value {
        let args = [&["--install", self.sender.as_str()], extra].concat();
        let out = self.operator("dispatch", root, &args);
        serde_json::from_slice(&out.stdout).unwrap()
    }

    /// Install under the present key, with the former one at hand.
    #[track_caller]
    fn renews(&self, root: &Path, former: &str, extra: &[&str]) -> Value {
        let mut install = self.command("dispatch", root);
        install
            .args(["--install", &self.sender])
            .args(extra)
            .env("AIV_ADMIN_DATABASE_URL", &self.owner_url)
            .env("AIV_DISPATCH_PREVIOUS_KEY", former);
        self.report(install.spawn().unwrap())
    }

    /// The installation refuses to forget. Return what it says.
    #[track_caller]
    fn forgets(&self, root: &Path, extra: &[&str]) -> String {
        let out = self.operate(
            root,
            &[&["--install", self.sender.as_str()], extra].concat(),
        );
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        let text = String::from_utf8(out.stderr).unwrap();
        assert!(text.starts_with("Q504 "), "{text}");
        text
    }

    /// A PATH whose compiler changes one line of the generated dispatcher first.
    /// It fails if the line is not there, so that no test loses its stop.
    fn changed_host(&self, name: &str, path: &str, line: &str, with: &str) -> String {
        let escript = std::env::split_paths(path)
            .map(|folder| folder.join("escript"))
            .find(|file| file.is_file())
            .unwrap();
        let bin = self.dir.path().join(name);
        fs::create_dir(&bin).unwrap();
        fs::write(
            bin.join("escript"),
            format!(
                "#!/bin/sh\nif [ \"$1\" = compile.escript ] && [ -f aiv_entry.erl ]; then\n  sed -i.whole 's|{line}|{with}|' aiv_entry.erl\n  \
                 grep -qF -- '{with}' aiv_entry.erl || exit 9\nfi\nexec '{}' \"$@\"\n",
                escript.display()
            ),
        )
        .unwrap();
        fs::set_permissions(bin.join("escript"), fs::Permissions::from_mode(0o755)).unwrap();
        format!("{}:{path}", bin.display())
    }

    /// A dispatcher that stops before `line` until the test opens the gate.
    fn paused_host(&self, line: &str) -> (String, Pause) {
        self.paused_host_in("changed", line)
    }

    fn paused_host_in(&self, name: &str, line: &str) -> (String, Pause) {
        self.paused_host_on(name, &std::env::var("PATH").unwrap(), line)
    }

    /// The same behind another change of the generated dispatcher.
    fn paused_host_on(&self, name: &str, base: &str, line: &str) -> (String, Pause) {
        let (reached, gate) = (
            self.dir.path().join(format!("{name}-reached")),
            self.dir.path().join(format!("{name}-gate")),
        );
        // A test that failed takes its folder with it. Do not wait for it then.
        let home = self.dir.path();
        let wait = format!(
            "(fun Stop() -> case filelib:is_file({gate:?}) of true -> ok; false -> true = filelib:is_dir({home:?}), timer:sleep(10), Stop() end end)()"
        );
        let with =
            format!("begin ok = file:write_file({reached:?},<<1>>,[append]), {wait} end, {line}");
        let path = self.changed_host(name, base, line, &with);
        (path, Pause { reached, gate })
    }

    fn operate(&self, root: &Path, args: &[&str]) -> Output {
        let mut command = self.command("dispatch", root);
        command.env("AIV_ADMIN_DATABASE_URL", &self.owner_url);
        self.quiet(command.args(args).output().unwrap())
    }

    /// The example with its test port, after an edit to any of its files.
    fn variant(&self, name: &str, edit: impl Fn(String) -> String) -> PathBuf {
        self.copy("payments", name, edit)
    }

    fn copy(&self, example: &str, name: &str, edit: impl Fn(String) -> String) -> PathBuf {
        let root = self.dir.path().join(name);
        fs::create_dir_all(root.join("src")).unwrap();
        let example = Path::new("../../examples").join(example);
        let mut edited = name == "app";
        LOOKED.take();
        projects::copy(&example.join("contracts"), &root.join("contracts"));
        // Nobody signed for a copy.
        let _ = fs::remove_file(root.join("contracts/outbound/gateway.seal"));
        let named = |folder: &str, end: &str| -> Vec<String> {
            let files = fs::read_dir(example.join(folder)).unwrap();
            let files = files.map(|f| f.unwrap().file_name().into_string().unwrap());
            let files = files.filter(|file| file.ends_with(end));
            files.map(|file| format!("{folder}/{file}")).collect()
        };
        let own = |text: String| {
            text.replacen("port=8443", &format!("port={}", self.port), 1)
                // A loaded machine must not turn a slow handshake into Unsent.
                .replacen("timeout_ms=3000", "timeout_ms=20000", 1)
                .replacen("\"aiv_payments\"", &format!("{:?}", self.service), 1)
                .replacen("\"aiv_checkout\"", &format!("{:?}", self.service), 1)
                .replacen("\"aiv_feed\"", &format!("{:?}", self.service), 1)
                .replacen("LIBRARY_KEY", "GATEWAY_KEY", 1)
                .replacen("AIV_FEED_KEY", "AIV_PAYMENTS_KEY", 1)
                .replacen("AIV_CHECKOUT_KEY", "AIV_PAYMENTS_KEY", 1)
        };
        let types = named("contracts/outbound", ".aivl");
        for file in named("src", ".aivl")
            .into_iter()
            .chain(types)
            .chain(["aiv.toml".to_owned()])
        {
            let text = own(fs::read_to_string(example.join(&file)).unwrap());
            let changed = edit(text.clone());
            edited |= changed != text;
            fs::write(root.join(file), changed).unwrap();
        }
        // The Kit only needs to refill changed forms. Leave generated learns/ alone.
        for (form, original) in listings(&example).iter() {
            let text = own(original.clone());
            let changed = edit(text.clone());
            edited |= changed != text;
            if changed != *original {
                projects::refill(&root, form, &changed);
            }
        }
        assert!(edited, "{name} is the example itself");
        for (text, found) in LOOKED.take() {
            assert!(found, "No file of {name} has {text}");
        }
        root
    }

    /// The example with this text as its samples.
    fn sampled(&self, name: &str, samples: &str) -> PathBuf {
        let root = self.variant(name, |text| {
            text.swap("max_bytes=16384", "max_bytes=16385")
        });
        fs::create_dir(root.join("samples")).unwrap();
        fs::write(root.join("samples/gateway.toml"), samples).unwrap();
        root
    }

    /// Without a lookup every unknown delivery stays visible.
    /// The same program under another selector is another queue.
    fn another_queue(&self) -> PathBuf {
        self.variant("next", |text| also(text, "Pending", "Failed"))
    }

    fn blind(&self) -> PathBuf {
        self.variant("blind", without_lookup)
    }

    fn command(&self, action: &str, root: &Path) -> Command {
        let mut command = Command::new(KIT);
        projects::reuse_compiler(&mut command);
        command
            .env("ERL_FLAGS", TEST_OTP)
            .arg(action)
            .arg(root)
            .args(["--postgres", &self.ns])
            .env_remove("AIV_TEST_DATABASE_URL")
            .env_remove("AIV_ADMIN_DATABASE_URL")
            .env("AIV_PRIVATE_TERMS", "none")
            .env("AIV_DATABASE_URL", &self.service_url)
            .env("AIV_DISPATCH_DATABASE_URL", &self.sender_url)
            .env("AIV_PAYMENTS_KEY", &self.key)
            .env("AIV_DISPATCH_KEY", &self.dispatch_key)
            .env("GATEWAY_KEY", TOKEN)
            .env("WAREHOUSE_KEY", SECOND)
            .env("AIV_OUTBOUND_CA_FILE", self.dir.path().join("roots.pem"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    #[track_caller]
    fn quiet(&self, out: Output) -> Output {
        for stream in [&out.stdout, &out.stderr] {
            let text = String::from_utf8_lossy(stream);
            // The Kit's own advice names the credential that it makes up.
            let own = |line: &&str| !line.starts_with("Advisory · ");
            let text: Vec<_> = text.lines().filter(own).collect();
            let text = text.join("\n");
            for secret in [
                TOKEN,
                HELD,
                SECOND,
                &self.key,
                &self.dispatch_key,
                &self.service_url,
                &self.sender_url,
            ] {
                assert!(!text.contains(secret), "The host exposed a credential");
            }
        }
        out
    }

    #[track_caller]
    fn report(&self, child: Child) -> Value {
        let out = self.quiet(child.wait_with_output().unwrap());
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    }

    #[track_caller]
    fn dispatch(&self, root: &Path) -> Value {
        self.report(self.command("dispatch", root).spawn().unwrap())
    }

    /// Talk to the ordinary transaction host. It knows nothing about delivery.
    fn ask(&self, lines: &[Value]) -> Vec<Value> {
        let mut host = Command::new("escript")
            .env("ERL_FLAGS", TEST_OTP)
            .arg(self.dir.path().join("app/build/payment.escript"))
            .args(["--postgres", &self.ns])
            .env_remove("ERL_LIBS")
            .env_remove("AIV_TEST_DATABASE_URL")
            .env("AIV_DATABASE_URL", &self.service_url)
            .env("AIV_PAYMENTS_KEY", &self.key)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = host.stdin.take().unwrap();
        // A large batch can fill both pipes. Drain replies as we send.
        let out = thread::scope(|scope| {
            scope.spawn(move || {
                for line in lines {
                    writeln!(input, "{line}").unwrap();
                }
            });
            host.wait_with_output().unwrap()
        });
        assert!(out.status.success(), "{out:?}");
        let replies: Vec<_> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(replies.len(), lines.len(), "Expected one reply per request");
        replies
    }

    /// The order name tells the provider how to behave.
    #[track_caller]
    fn commit(&self, orders: &[(&str, &str)]) {
        let lines: Vec<_> = orders
            .iter()
            .map(|(key, order)| {
                json!({"id":format!("open-{key}"),"key":key,"version":0,"value":{
                    "stage":"Pending","order":order,"amount":1200,"currency":"eur","reference":"","reason":""}})
            })
            .collect();
        for reply in self.ask(&lines) {
            assert_eq!(reply["commit"], true, "{reply}");
        }
    }

    /// (stage, reference, reason) of each record in the ledger.
    fn stages(&self, keys: &[&str]) -> Vec<(String, String, String)> {
        let lines: Vec<_> = keys.iter().map(|key| json!({"key":key})).collect();
        self.ask(&lines)
            .iter()
            .map(|reply| {
                let text = |name: &str| reply["value"][name].as_str().unwrap().to_owned();
                (text("stage"), text("reference"), text("reason"))
            })
            .collect()
    }

    fn line(&mut self) -> Value {
        let line = self
            .output
            .get_mut()
            .unwrap()
            .recv_timeout(Duration::from_secs(90))
            .expect("Provider did not reply");
        serde_json::from_str(&line).unwrap()
    }

    fn seen(&mut self) -> Value {
        self.input.write_all(b"report\n").unwrap();
        self.line()
    }

    /// The key that the provider got with the call for this order.
    fn seen_ticket(&mut self, order: &str) -> String {
        self.seen()[format!("ticket {order}")]
            .as_str()
            .unwrap()
            .to_owned()
    }

    /// Let the gated replies of the provider go.
    fn open(&mut self) {
        self.input.write_all(b"open\n").unwrap();
    }

    /// Let every lease end now.
    fn expire(&self) {
        self.queue()
            .batch_execute("UPDATE jobs SET expires=clock_timestamp()-interval '1 second' WHERE state IN ('active','sending')")
            .unwrap();
    }

    #[track_caller]
    fn close(&self, root: &Path, ticket: &Value) {
        let mut close = self.command("dispatch", root);
        close.args(["--cancel", ticket.as_str().unwrap()]);
        let closed = self.report(close.spawn().unwrap());
        assert_eq!(closed["cancelled"], true);
    }

    fn queue(&self) -> Client {
        let mut db = Client::connect(&self.owner_url, NoTls).unwrap();
        db.batch_execute(&format!(
            "SET search_path TO aiv_events_{},pg_temp",
            self.ns
        ))
        .unwrap();
        db
    }
}

struct Pause {
    reached: PathBuf,
    gate: PathBuf,
}

impl Pause {
    fn wait(&self) {
        self.wait_for(1);
    }

    fn wait_for(&self, workers: u64) {
        let start = Instant::now();
        while fs::metadata(&self.reached).map_or(0, |info| info.len()) < workers {
            assert!(
                start.elapsed().as_secs() < 90,
                "Expected {workers} paused workers"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn open(&self) {
        fs::write(&self.gate, "").unwrap();
    }
}

fn without_lookup(text: String) -> String {
    text.lines()
        .filter(|line| !line.contains(".lookup"))
        .map(|line| format!("{line}\n"))
        .collect()
}

fn row(stage: &str, reference: &str, reason: &str) -> (String, String, String) {
    (stage.into(), reference.into(), reason.into())
}

/// Counters that are not zero, without the list of tickets.
fn counts(report: &Value) -> BTreeMap<&str, u64> {
    [
        "claims",
        "worker_failures",
        "pending",
        "active",
        "sending",
        "sent",
        "refused",
        "unknown",
        "escalated",
        "dead",
        "cancelled",
    ]
    .into_iter()
    .filter_map(|name| Some((name, report[name].as_u64().filter(|n| *n > 0)?)))
    .collect()
}

fn review(report: &Value) -> Vec<(&str, &str)> {
    let mut rows: Vec<_> = report["review"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["key"].as_str().unwrap(), r["state"].as_str().unwrap()))
        .collect();
    rows.sort_unstable();
    rows
}

#[test]
fn a_lost_reply_stays_unknown_until_a_lookup_settles_it() {
    let mut trial = Trial::new();
    let keys = ["p1", "p2", "p3", "p4", "p5", "p6", "p7"];
    trial.commit(&[
        ("p1", "good-1"),
        ("p2", "lost-2"),
        ("p3", "declined-3"),
        ("p4", "unrecorded-4"),
        ("p5", "broke-5"),
        ("p6", "outage-6"),
        ("p7", "slow-7"),
    ]);
    let first = trial.dispatch(&trial.blind());
    assert_eq!(
        counts(&first),
        BTreeMap::from([("claims", 7), ("sent", 1), ("refused", 1), ("unknown", 5)])
    );
    assert_eq!(
        review(&first),
        [
            ("p2", "unknown"),
            ("p4", "unknown"),
            ("p5", "unknown"),
            ("p6", "unknown"),
            ("p7", "unknown")
        ]
    );
    let unknown = row("Unknown", "", "");
    assert_eq!(
        trial.stages(&keys),
        [
            row("Confirmed", "ch_good-1", ""),
            unknown.clone(),
            row("Failed", "", "card_declined"),
            unknown.clone(),
            unknown.clone(),
            unknown.clone(),
            unknown.clone(),
        ]
    );
    // Another pass without a lookup changes nothing and sends nothing.
    let idle = trial.dispatch(&trial.blind());
    assert_eq!(
        counts(&idle),
        BTreeMap::from([("sent", 1), ("refused", 1), ("unknown", 5)])
    );
    assert_eq!(trial.seen()["lookups"], Value::Null);

    // The declared lookup settles what the provider knows.
    let app = trial.dir.path().join("app");
    let settled = trial.dispatch(&app);
    assert_eq!(
        counts(&settled),
        BTreeMap::from([("sent", 4), ("refused", 1), ("unknown", 2)])
    );
    assert_eq!(review(&settled), [("p4", "unknown"), ("p6", "unknown")]);
    assert_eq!(
        trial.stages(&keys)[1..],
        [
            row("Confirmed", "ch_lost-2", ""),
            row("Failed", "", "card_declined"),
            unknown.clone(),
            row("Failed", "ch_broke-5", "charge_failed"),
            unknown,
            row("Confirmed", "ch_slow-7", ""),
        ]
    );
    let seen = trial.seen();
    for order in [
        "good-1",
        "lost-2",
        "declined-3",
        "unrecorded-4",
        "broke-5",
        "outage-6",
        "slow-7",
    ] {
        assert_eq!(seen[format!("attempts {order}")], 1, "{seen}");
    }
    for order in ["good-1", "lost-2", "broke-5", "slow-7"] {
        assert_eq!(seen[format!("charged {order}")], 1, "{seen}");
    }
    assert_eq!(seen["POST /v1/charges"], 7);
    assert_eq!(seen["authorized"], seen["honest requests"]);
    // The provider received the opaque ticket and the queue holds no payment.
    let key = seen["key /v1/charges"].as_str().unwrap();
    let mut queue = trial.queue();
    let known: i64 = queue
        .query_one(
            "SELECT count(*) FROM jobs WHERE encode(ticket,'hex')=$1",
            &[&key],
        )
        .unwrap()
        .get(0);
    assert_eq!(known, 1);
    let status = trial.report(
        trial
            .command("dispatch", &app)
            .arg("--status")
            .spawn()
            .unwrap(),
    );
    assert_eq!(
        (&status["unknown"], &status["refused"]),
        (&json!(2), &json!(1))
    );
}

/// An outage can leave thousands of unknown deliveries, and a lookup of each
/// can take as long as a call. So a pass asks about as many as it may send. Two
/// that the provider never settles come back at the end and not at the front.
#[test]
fn unknown_deliveries_take_turns_within_the_limit_of_a_pass() {
    let mut trial = Trial::new();
    trial.commit(&[
        ("p1", "unrecorded-1"),
        ("p2", "unrecorded-2"),
        ("p3", "lost-3"),
    ]);
    let sent = trial.dispatch(&trial.blind());
    assert_eq!(
        counts(&sent),
        BTreeMap::from([("claims", 3), ("unknown", 3)])
    );
    let last = trial.seen_ticket("lost-3");
    trial
        .queue()
        .batch_execute(&format!(
            "UPDATE jobs SET asked=NULL;
             UPDATE ownership SET started=started-interval '10 minutes' WHERE encode(ticket,'hex')<>'{last}'"
        ))
        .unwrap();
    let app = trial.dir.path().join("app");
    for (lookups, open) in [
        (2, BTreeMap::from([("unknown", 3)])),
        (4, BTreeMap::from([("sent", 1), ("unknown", 2)])),
        (6, BTreeMap::from([("sent", 1), ("unknown", 2)])),
    ] {
        let mut pass = trial.command("dispatch", &app);
        pass.args(["--limit", "2"]);
        let report = trial.report(pass.spawn().unwrap());
        assert_eq!(counts(&report), open);
        assert_eq!(trial.seen()["lookups"], lookups);
    }
    // The limit does not hide what still needs a person.
    assert_eq!(
        review(&trial.dispatch(&app)),
        [("p1", "unknown"), ("p2", "unknown")]
    );
}

#[test]
fn a_killed_dispatcher_never_sends_twice() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "held-1")]);
    let app = trial.dir.path().join("app");
    let mut child = trial
        .command("dispatch", &app)
        .process_group(0)
        .spawn()
        .unwrap();
    // A pass that ends without a charge is a finding. A slow one is not.
    let start = Instant::now();
    while trial.seen()["charged held-1"] != 1 {
        if child.try_wait().unwrap().is_some() {
            panic!("The pass ended without a charge: {}", trial.report(child));
        }
        assert!(start.elapsed().as_secs() < 90, "The provider saw no charge");
        thread::sleep(Duration::from_millis(20));
    }
    // The money moved. No process survives to record it.
    let killed = Command::new("kill")
        .args(["-9", &format!("-{}", child.id())])
        .status()
        .unwrap();
    assert!(killed.success());
    child.wait().unwrap();
    assert_eq!(trial.stages(&["p1"]), [row("Pending", "", "")]);
    // The mark is durable. A new dispatcher sees it and does not claim the job.
    // On a slow machine the lease could end first, and then it looks it up.
    trial
        .queue()
        .batch_execute("UPDATE jobs SET expires=clock_timestamp()+interval '1 hour'")
        .unwrap();
    let during = trial.dispatch(&app);
    assert_eq!(counts(&during), BTreeMap::from([("sending", 1)]));
    // Do not wait for the lease. The database decides that it has run out.
    trial
        .queue()
        .batch_execute("UPDATE jobs SET expires=clock_timestamp()-interval '1 second'")
        .unwrap();
    let after = trial.dispatch(&app);
    assert_eq!(counts(&after), BTreeMap::from([("sent", 1)]));
    assert_eq!(trial.stages(&["p1"]), [row("Confirmed", "ch_held-1", "")]);
    let seen = trial.seen();
    assert_eq!(
        (&seen["attempts held-1"], &seen["charged held-1"]),
        (&json!(1), &json!(1))
    );
}

#[test]
fn a_crash_between_ledger_and_queue_reuses_the_recorded_conclusion() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "good-1"), ("p2", "declined-2")]);
    let app = trial.dir.path().join("app");
    assert_eq!(
        counts(&trial.dispatch(&app)),
        BTreeMap::from([("claims", 2), ("sent", 1), ("refused", 1)])
    );
    // Recreate the state after step 3 and before step 4 of the protocol.
    trial
        .queue()
        .batch_execute(
            "DELETE FROM inbox; UPDATE jobs SET state='sending',expires=clock_timestamp()-interval '1 second'",
        )
        .unwrap();
    let recovered = trial.dispatch(&app);
    assert_eq!(
        counts(&recovered),
        BTreeMap::from([("sent", 1), ("refused", 1)])
    );
    let seen = trial.seen();
    assert_eq!(seen["lookups"], Value::Null, "{seen}");
    assert_eq!(seen["POST /v1/charges"], 2);
    assert_eq!(
        trial.stages(&["p1", "p2"]),
        [
            row("Confirmed", "ch_good-1", ""),
            row("Failed", "", "card_declined")
        ]
    );
}

#[test]
fn competing_dispatchers_send_each_commit_once() {
    let mut trial = Trial::new();
    let orders: Vec<_> = (1..=8)
        .map(|n| (format!("p{n}"), format!("good-{n}")))
        .collect();
    let orders: Vec<_> = orders
        .iter()
        .map(|(k, o)| (k.as_str(), o.as_str()))
        .collect();
    trial.commit(&orders);
    let app = trial.dir.path().join("app");
    let running: Vec<_> = (0..3)
        .map(|_| trial.command("dispatch", &app).spawn().unwrap())
        .collect();
    let claims: u64 = running
        .into_iter()
        .map(|child| trial.report(child)["claims"].as_u64().unwrap())
        .sum();
    assert_eq!(claims, 8);
    let last = trial.dispatch(&app);
    assert_eq!(counts(&last), BTreeMap::from([("sent", 8)]));
    let seen = trial.seen();
    for (_, order) in orders {
        assert_eq!(seen[format!("attempts {order}")], 1, "{seen}");
        assert_eq!(seen[format!("charged {order}")], 1, "{seen}");
    }
}

#[test]
fn an_unanswered_delivery_is_escalated_after_its_deadline() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "unrecorded-1")]);
    let app = trial.variant("hour", |text| {
        text.swap("deadline_seconds=86400", "deadline_seconds=3600")
    });
    // Move the start of the attempt back. How long the passes take on this
    // machine then says nothing about the deadline.
    let older = |trial: &Trial| {
        trial
            .queue()
            .batch_execute("UPDATE ownership SET started=started-interval '35 minutes'")
            .unwrap();
    };
    let open = |claims: &[(&'static str, u64)]| {
        let mut open = BTreeMap::from([("unknown", 1)]);
        open.extend(claims.iter().copied());
        open
    };
    assert_eq!(counts(&trial.dispatch(&app)), open(&[("claims", 1)]));
    older(&trial);
    assert_eq!(counts(&trial.dispatch(&app)), open(&[]));
    older(&trial);
    let late = trial.dispatch(&app);
    assert_eq!(counts(&late), BTreeMap::from([("escalated", 1)]));
    assert_eq!(review(&late), [("p1", "escalated")]);
    let lookups = trial.seen()["lookups"].clone();
    // A person decides from here. The host neither sends nor asks again.
    assert_eq!(
        counts(&trial.dispatch(&app)),
        BTreeMap::from([("escalated", 1)])
    );
    let seen = trial.seen();
    assert_eq!(seen["lookups"], lookups);
    assert_eq!(seen["attempts unrecorded-1"], 1);
    assert_eq!(trial.stages(&["p1"]), [row("Unknown", "", "")]);
    // Collected evidence fails while a delivery waits for a person.
    let evidence = trial.quiet(
        trial
            .command("evidence", &app)
            .arg("--inbox")
            .output()
            .unwrap(),
    );
    let evidence: Value = serde_json::from_slice(&evidence.stdout).unwrap();
    assert_eq!(evidence["controls"]["inbox"]["code"], "Q503", "{evidence}");
}

#[test]
fn a_delivery_that_never_left_can_be_tried_again() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "good-1")]);
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let current = trial.port.clone();
    let down = trial.variant("down", |text| {
        text.swap(&format!("port={current}"), &format!("port={port}"))
    });
    // One attempt per pass, so a short outage cannot use up all three.
    let first = trial.dispatch(&down);
    assert_eq!(
        counts(&first),
        BTreeMap::from([("claims", 1), ("pending", 1)])
    );
    assert_eq!(trial.stages(&["p1"]), [row("Pending", "", "")]);
    let app = trial.dir.path().join("app");
    assert_eq!(
        counts(&trial.dispatch(&app)),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
    assert_eq!(trial.seen()["attempts good-1"], 1);

    trial.commit(&[("p2", "good-2")]);
    for _ in 0..2 {
        assert_eq!(trial.dispatch(&down)["pending"], 1);
    }
    let last = trial.dispatch(&down);
    assert_eq!(
        counts(&last),
        BTreeMap::from([("claims", 1), ("dead", 1), ("sent", 1)])
    );
    assert_eq!(trial.stages(&["p2"]), [row("Failed", "", "not_sent")]);
    assert_eq!(trial.seen()["attempts good-2"], Value::Null);
}

/// The checker cannot reject an explicit wrong row. The queue still records
/// what the host saw, and the voter refuses to rewrite a final stage.
#[test]
fn a_wrong_program_is_caught_by_the_queue() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "lost-1")]);
    let wrong = trial.variant("wrong", |text| {
        text.swap(
            "outbound.Unknown(..) -> Payment(..p, stage: domain.Unknown)",
            "outbound.Unknown(..) -> failed(p,\"assumed\")",
        )
    });
    let report = trial.dispatch(&wrong);
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 1), ("escalated", 1)])
    );
    assert_eq!(review(&report), [("p1", "escalated")]);
    assert_eq!(trial.stages(&["p1"]), [row("Failed", "", "assumed")]);
    let seen = trial.seen();
    assert_eq!(
        (&seen["attempts lost-1"], &seen["charged lost-1"]),
        (&json!(1), &json!(1))
    );
}

/// A conclusion that keeps the selected tag would be a new request with a new
/// key. The entry of this variant would accept it.
#[test]
fn a_conclusion_cannot_ask_for_a_second_send() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "lost-1")]);
    let doubt = "outbound.Unknown(..) -> Payment(..p, stage: domain.Unknown)";
    let permissive = |text: String| {
        text.swap(
            "  _ -> next != old && next != Pending",
            "  _ -> old == Pending",
        )
    };
    // Without a lookup nothing else could settle the record first.
    let retry = trial.variant("retry", |text| {
        without_lookup(permissive(text)).swap(
            doubt,
            "outbound.Unknown(..) -> Payment(..p, reason: \"retry\")",
        )
    });
    let passes: Vec<_> = (0..3).map(|_| trial.dispatch(&retry)).collect();
    let seen = trial.seen();
    assert_eq!(seen["attempts lost-1"], 1, "{seen}");
    assert_eq!(seen["charged lost-1"], 1, "{seen}");
    for (report, claims) in passes.iter().zip([1, 0, 0]) {
        assert_eq!(report["claims"], claims, "{report}");
        assert_eq!(report["escalated"], 1, "{report}");
    }
    assert_eq!(trial.stages(&["p1"]), [row("Pending", "", "")]);

    // An operation that never returns concludes nothing and holds no lease.
    // It counts up, because the check refuses a call that can be seen to never end.
    trial.commit(&[("p2", "lost-2")]);
    let spin = trial.variant("spin", |text| {
        text.swap(
            doubt,
            "outbound.Unknown(..) -> spin(p, 0)\n\nspin p Payment n =\n  n < 0 -> p\n  _ -> spin(p, n + 1)",
        )
    });
    let report = trial.dispatch(&spin);
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 1), ("escalated", 2)])
    );
    assert_eq!(trial.seen()["attempts lost-2"], 1);
}

#[test]
fn only_the_current_revision_is_sent_with_the_ticket_as_its_key() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "good-1"), ("p2", "good-2")]);
    // The client changes its mind before any pass.
    let withdrawn = trial.ask(&[json!({"id":"withdraw","key":"p1","version":1,"value":{
        "stage":"Failed","order":"good-1","amount":1200,"currency":"eur","reference":"","reason":"withdrawn"}})]);
    assert_eq!(withdrawn[0]["commit"], true, "{withdrawn:?}");
    // This program puts the order where the key belongs.
    let swapped = trial.variant("swapped", |text| {
        text.swap(
            "ChargeInput(key: Ticket(key),amount: p.amount",
            "ChargeInput(key: Ticket(p.order),amount: p.amount",
        )
    });
    let report = trial.dispatch(&swapped);
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 2), ("sent", 1), ("cancelled", 1)])
    );
    let seen = trial.seen();
    assert_eq!(seen["attempts good-1"], Value::Null, "{seen}");
    assert_eq!(seen["attempts good-2"], 1);
    let key = seen["key /v1/charges"].as_str().unwrap();
    let tickets: i64 = trial
        .queue()
        .query_one(
            "SELECT count(*) FROM jobs WHERE state='sent' AND encode(ticket,'hex')=$1",
            &[&key],
        )
        .unwrap()
        .get(0);
    assert_eq!(tickets, 1, "{key}");
    assert_eq!(
        trial.stages(&["p1", "p2"]),
        [
            row("Failed", "", "withdrawn"),
            row("Confirmed", "ch_good-2", "")
        ]
    );
}

/// Somebody drops the queue by hand. Its tickets are gone, and an earlier
/// queue may have sent the commit that waits. The next one does not send it,
/// and does not hide it either.
#[test]
fn a_new_queue_does_not_repeat_the_past() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "good-1"), ("p3", "lost-3")]);
    let blind = trial.blind();
    trial.dispatch(&blind);
    trial.commit(&[("p2", "good-2")]);
    let app = trial.dir.path().join("app");
    trial
        .queue()
        .batch_execute(&format!("DROP SCHEMA aiv_events_{} CASCADE", trial.ns))
        .unwrap();
    // p1 is settled. p2 waits, and only the ledger still says that p3 is unknown.
    let refused = trial.forgets(&app, &[]);
    assert!(refused.contains("forget 2 deliveries"), "{refused}");
    assert!(refused.contains("\"p2\" is waiting\n"), "{refused}");
    assert!(refused.contains("\"p3\" is unknown\n"), "{refused}");
    // The operator answers for both. What waits is sent, and the unknown one is
    // not. Two commits begin closed, because each has a newer one after it.
    let installed = trial.install(&["--include-history"]);
    assert_eq!(installed["skipped"], 2);
    let report = trial.dispatch(&app);
    assert_eq!(report["sent"], 1, "{report}");
    let seen = trial.seen();
    for order in ["good-1", "good-2", "lost-3"] {
        assert_eq!(seen[format!("attempts {order}")], 1, "{order}");
    }
}

/// A project that changes its calls gets a queue in place of the one it had,
/// but not while that one has a delivery without an end.
#[test]
fn a_queue_is_not_replaced_while_a_delivery_is_open() {
    let mut trial = Trial::new();
    let app = trial.dir.path().join("app");
    let next = trial.another_queue();
    let blind = trial.blind();
    trial.commit(&[("p1", "good-1"), ("p2", "lost-2")]);
    trial.dispatch(&blind);
    trial.commit(&[("p3", "good-3")]);
    let refused = trial.forgets(&next, &[]);
    assert!(refused.contains("forget 2 deliveries"), "{refused}");
    assert!(refused.contains("\"p2\" is unknown, ticket "), "{refused}");
    assert!(refused.contains("\"p3\" is waiting\n"), "{refused}");
    // An operator who answers for the past does not answer for an open delivery.
    let refused = trial.forgets(&next, &["--include-history"]);
    assert!(refused.contains("forget 1 delivery."), "{refused}");
    // The former queue is untouched and closes both, one by its lookup.
    let report = trial.dispatch(&app);
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 1), ("sent", 3)])
    );
    assert_eq!(trial.installs(&next, &[])["skipped"], 3);
    // The former project has no queue any more, and the new one starts clean.
    let old = trial.command("dispatch", &app).output().unwrap();
    assert!(trial.quiet(old).stderr.starts_with(b"Q502 "));
    trial.commit(&[("p4", "good-4")]);
    assert_eq!(
        counts(&trial.dispatch(&next)),
        BTreeMap::from([("claims", 1), ("sent", 1), ("cancelled", 3)])
    );
    let seen = trial.seen();
    for order in ["good-1", "lost-2", "good-3", "good-4"] {
        assert_eq!(seen[format!("attempts {order}")], 1, "{order}");
    }
    // The same queue again would only lose its receipts.
    let again = trial.operate(&next, &["--install", &trial.sender]);
    assert!(again.stderr.starts_with(b"Q502 "), "{again:?}");
}

/// An operator closed two deliveries, one that was sent and one that never left.
/// Their records still wait. No flag and no other key opens them again. On
/// d75208c the next queue charged a second time.
#[test]
fn a_closed_delivery_stays_closed_in_every_later_queue() {
    let mut trial = Trial::new();
    // This program keeps the waiting tag after a lost reply.
    let faulty = trial.variant("faulty", |text| {
        without_lookup(text).swap(
            "outbound.Unknown(..) -> Payment(..p, stage: domain.Unknown)",
            "outbound.Unknown(..) -> Payment(..p, reason: \"again\")",
        )
    });
    trial.commit(&[("p1", "lost-1")]);
    let report = trial.dispatch(&faulty);
    assert_eq!(review(&report), [("p1", "escalated")]);
    trial.close(&faulty, &report["review"][0]["ticket"]);
    trial.commit(&[("p2", "good-2")]);
    let mut stage = trial.command("dispatch", &faulty);
    let staged = trial.report(stage.arg("--stage-only").spawn().unwrap());
    trial.close(&faulty, &staged["tickets"][0]);
    // The same key and other calls.
    let next = trial.another_queue();
    let history = ["--include-history"];
    assert_eq!(trial.installs(&next, &history)["skipped"], 2);
    assert_eq!(
        counts(&trial.dispatch(&next)),
        BTreeMap::from([("cancelled", 2)])
    );
    // Another key cannot tell what was closed, so it sends nothing by itself.
    let former = std::mem::replace(&mut trial.dispatch_key, random());
    for extra in [&[][..], &history] {
        let refused = trial.forgets(&next, extra);
        assert!(refused.contains("cannot read 2 deliveries"), "{refused}");
        assert!(refused.contains("AIV_DISPATCH_PREVIOUS_KEY"), "{refused}");
        assert!(refused.contains("\"p1\" is unread, ticket "), "{refused}");
    }
    let given = |trial: &Trial, key: &str| {
        let mut install = trial.command("dispatch", &next);
        install
            .args(["--install", &trial.sender, "--include-history"])
            .env("AIV_ADMIN_DATABASE_URL", &trial.owner_url)
            .env("AIV_DISPATCH_PREVIOUS_KEY", key);
        trial.quiet(install.output().unwrap())
    };
    assert!(given(&trial, &random()).stderr.starts_with(b"Q504 "));
    let installed = given(&trial, &former);
    assert!(installed.status.success(), "{installed:?}");
    // A later decision is not history.
    trial.commit(&[("p3", "good-3")]);
    assert_eq!(
        counts(&trial.dispatch(&next)),
        BTreeMap::from([("claims", 1), ("sent", 1), ("cancelled", 2)])
    );
    let seen = trial.seen();
    assert_eq!(seen["attempts lost-1"], 1);
    assert_eq!(seen["attempts good-2"], Value::Null);
}

/// The next project has no call for the tag of a closed delivery, so nothing in
/// it stands for that delivery. The one after has the tag again. On 946d301 it
/// sent a second time, and under a new key the provider charged twice.
#[test]
fn a_closed_delivery_stays_closed_when_its_tag_comes_back() {
    for renew in [false, true] {
        let mut trial = Trial::new();
        let app = trial.dir.path().join("app");
        let stubborn = trial.variant("stubborn", |text| {
            without_lookup(text).swap(
                "outbound.Unknown(..) -> Payment(..p, stage: domain.Unknown)",
                "outbound.Unknown(..) -> Payment(..p, reason: \"again\")",
            )
        });
        let without = trial.variant("without", |text| {
            waiting(text, "Failed")
        });
        trial.commit(&[("p1", "lost-1")]);
        let report = trial.dispatch(&stubborn);
        trial.close(&stubborn, &report["review"][0]["ticket"]);
        let former = trial.dispatch_key.clone();
        if renew {
            trial.dispatch_key = random();
            // The closed record does not wait here, and it must not be lost.
            let refused = trial.forgets(&without, &[]);
            assert!(refused.contains("\"p1\" is unread, ticket "), "{refused}");
        }
        trial.renews(&without, &former, &[]);
        assert_eq!(counts(&trial.dispatch(&without)), BTreeMap::new());
        trial.installs(&app, &["--include-history"]);
        assert_eq!(
            counts(&trial.dispatch(&app)),
            BTreeMap::from([("cancelled", 1)])
        );
        assert_eq!(trial.seen()["attempts lost-1"], 1);
        // A person decides again, and that is another decision.
        trial.commit(&[("p2", "good-2")]);
        assert_eq!(trial.dispatch(&app)["sent"], 1);
    }
}

/// Seed 103 of the made-up orders. A payment waits, the next project has no call
/// for its tag, and the operator does not give the former key. Up to 946d301 the
/// installation was accepted and nobody was told. What it cannot read is open.
#[test]
fn seed_103_a_waiting_payment_is_not_left_behind_without_the_former_key() {
    let mut trial = Trial::new();
    let app = trial.dir.path().join("app");
    let without = trial.variant("without", |text| {
        waiting(text, "Failed")
    });
    // One was sent, one is unknown, one is closed and one waits.
    trial.commit(&[("p1", "good-1"), ("p2", "lost-2"), ("p3", "lost-3")]);
    let blind = trial.blind();
    let report = trial.dispatch(&blind);
    let ticket = |key: &str| {
        let review = report["review"].as_array().unwrap();
        review.iter().find(|r| r["key"] == key).unwrap()["ticket"].clone()
    };
    trial.close(&blind, &ticket("p3"));
    trial.commit(&[("p4", "good-4")]);
    trial.dispatch_key = random();
    for extra in [&[][..], &["--include-history"]] {
        let refused = trial.forgets(&without, extra);
        assert!(refused.contains("cannot read 3 deliveries"), "{refused}");
        assert!(refused.contains("AIV_DISPATCH_PREVIOUS_KEY"), "{refused}");
        for key in ["p2", "p3", "p4"] {
            let line = format!("\"{key}\" is unread, ticket ");
            assert!(refused.contains(&line), "{refused}");
        }
        assert!(!refused.contains("\"p1\""), "{refused}");
    }
    // The key is lost. One command names them and leaves each one to a person.
    let done = trial.installs(&without, &["--unread-to-review"]);
    assert_eq!(done["unread"], 3, "{done}");
    let left = [("p2", "unread"), ("p3", "unread"), ("p4", "unread")];
    assert_eq!(review(&done), left);
    let report = trial.dispatch(&without);
    assert_eq!(review(&report), left);
    assert_eq!(report["escalated"], 3, "{report}");
    let refused = trial.forgets(&app, &["--include-history"]);
    assert!(refused.contains("forget 3 deliveries"), "{refused}");
    for entry in report["review"].as_array().unwrap() {
        trial.close(&without, &entry["ticket"]);
    }
    assert_eq!(trial.dispatch(&without)["review"], json!([]));
    trial.installs(&app, &["--include-history"]);
    trial.commit(&[("p5", "good-5")]);
    let report = trial.dispatch(&app);
    assert_eq!(
        (&report["sent"], &report["review"]),
        (&json!(1), &json!([]))
    );
    let seen = trial.seen();
    for (order, attempts) in [("good-1", 1), ("lost-2", 1), ("lost-3", 1), ("good-5", 1)] {
        assert_eq!(seen[format!("attempts {order}")], attempts, "{order}");
    }
    assert_eq!(seen["attempts good-4"], Value::Null);
}

/// The storage key and the dispatch key have both changed since the queue wrote
/// about a delivery. Without the former dispatch key nobody can say which record
/// it belongs to, so it cannot be left to anybody. With that key it has a name.
#[test]
fn a_delivery_that_nobody_can_name_stops_every_installation() {
    let mut trial = Trial::new();
    let blind = trial.blind();
    trial.commit(&[("p1", "lost-1")]);
    trial.dispatch(&blind);
    let again = |text: String| text.swap("key_id = \"v1\"", "key_id = \"v2\"");
    let next = trial.variant("next", again);
    let config = fs::read_to_string(blind.join("aiv.toml")).unwrap();
    let previous = trial.dir.path().join("previous.toml");
    fs::write(&previous, config.swap("AIV_PAYMENTS_KEY", "AIV_OLD_KEY")).unwrap();
    let old = std::mem::replace(&mut trial.key, random());
    let mut migrate = trial.command("migrate", &next);
    migrate
        .arg("--leaked")
        .arg("--from")
        .arg(&previous)
        .env("AIV_OLD_KEY", old)
        .env("AIV_ADMIN_DATABASE_URL", &trial.owner_url)
        .env_remove("AIV_DATABASE_URL");
    let moved = trial.quiet(migrate.output().unwrap());
    assert!(moved.status.success(), "{moved:?}");
    let former = std::mem::replace(&mut trial.dispatch_key, random());
    for extra in [&[][..], &["--unread-to-review"]] {
        let refused = trial.forgets(&next, extra);
        assert!(refused.contains("cannot read 1 delivery"), "{refused}");
        assert!(
            refused.contains("A record that this key cannot name is unread, ticket "),
            "{refused}"
        );
        assert_eq!(
            refused.contains("its storage key has changed too"),
            !extra.is_empty(),
            "{refused}"
        );
    }
    let mut install = trial.command("dispatch", &next);
    install
        .args(["--install", &trial.sender])
        .env("AIV_ADMIN_DATABASE_URL", &trial.owner_url)
        .env("AIV_DISPATCH_PREVIOUS_KEY", &former);
    let out = trial.quiet(install.output().unwrap());
    let refused = String::from_utf8(out.stderr).unwrap();
    assert!(refused.contains("\"p1\" is unknown, ticket "), "{refused}");
    assert_eq!(trial.seen()["attempts lost-1"], 1);
}

/// A program may write something each time that it hears of an unknown outcome.
/// It hears of it once. A second note would be refused by the entry, and a
/// delivery that the lookup can settle would end with a person.
#[test]
fn an_unknown_outcome_is_noted_once() {
    let trial = Trial::new();
    trial.commit(&[("p1", "lost-1")]);
    let counting = trial.variant("counting", |text| {
        text.swap("outbound.Unknown(..) -> Payment(..p, stage: domain.Unknown)", "outbound.Unknown(..) -> Payment(..p, stage: domain.Unknown, reason: again(p.reason))\n\nagain text = f\"$text!\"")
    });
    let report = trial.dispatch(&counting);
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
    assert_eq!(trial.stages(&["p1"]), [row("Confirmed", "ch_lost-1", "!")]);
}

/// Every process of a pass dies while the provider is charging. The queue only
/// has its mark. A new queue may not take the delivery for one that never left,
/// also when the operator answers for the past.
#[test]
fn a_request_that_was_cut_off_blocks_a_new_queue() {
    let mut trial = Trial::new();
    let app = trial.dir.path().join("app");
    let next = trial.another_queue();
    trial.commit(&[("p1", "held-1")]);
    let mut pass = trial.command("dispatch", &app);
    let mut pass = pass.process_group(0).spawn().unwrap();
    let start = Instant::now();
    while trial.seen()["charged held-1"] != 1 {
        assert!(start.elapsed().as_secs() < 90, "The provider saw no call");
        thread::sleep(Duration::from_millis(5));
    }
    Command::new("kill")
        .args(["-9", &format!("-{}", pass.id())])
        .status()
        .unwrap();
    pass.wait().unwrap();
    for history in [&[][..], &["--include-history"]] {
        let refused = trial.forgets(&next, history);
        assert!(refused.contains("\"p1\" is sending, ticket "), "{refused}");
    }
    // Without its queue only the decision is left to see. It still blocks.
    trial
        .queue()
        .batch_execute(&format!("DROP SCHEMA aiv_events_{} CASCADE", trial.ns))
        .unwrap();
    let refused = trial.forgets(&next, &[]);
    assert!(refused.contains("\"p1\" is waiting\n"), "{refused}");
    assert_eq!(trial.seen()["attempts held-1"], 1);
}

/// A person takes over an escalated delivery and closes it by its ticket. A
/// queue under another key cannot name the record, and refuses all the same.
#[test]
fn an_escalated_delivery_blocks_a_new_queue_until_a_person_closes_it() {
    let mut trial = Trial::new();
    let blind = trial.blind();
    trial.commit(&[("p1", "lost-1")]);
    trial.dispatch(&blind);
    trial
        .queue()
        .batch_execute("UPDATE ownership SET started=started-interval '2 days'")
        .unwrap();
    let report = trial.dispatch(&blind);
    assert_eq!(review(&report), [("p1", "escalated")]);
    let ticket = report["review"][0]["ticket"].as_str().unwrap().to_owned();
    let key = std::mem::replace(&mut trial.dispatch_key, random());
    let refused = trial.forgets(&blind, &["--include-history"]);
    let line = format!("\"p1\" is unread, ticket {ticket}\n");
    assert!(refused.contains(&line), "{refused}");
    let former = key.clone();
    let other = std::mem::replace(&mut trial.dispatch_key, key);
    let mut close = trial.command("dispatch", &blind);
    let closed = trial.report(close.args(["--cancel", &ticket]).spawn().unwrap());
    assert_eq!(closed["cancelled"], true);
    trial.dispatch_key = other;
    // A person has closed it. The next queue has to be able to tell.
    let refused = trial.forgets(&blind, &["--include-history"]);
    assert!(refused.contains(&line), "{refused}");
    let installed = trial.renews(&blind, &former, &[]);
    assert_eq!(installed["skipped"], 1);
    assert_eq!(trial.seen()["attempts lost-1"], 1);
}

#[test]
fn a_dispatcher_that_dies_on_its_last_attempt_still_settles_the_record() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "good-1")]);
    let app = trial.dir.path().join("app");
    trial.report(
        trial
            .command("dispatch", &app)
            .arg("--stage-only")
            .spawn()
            .unwrap(),
    );
    // Three claims whose processes died before the mark.
    trial
        .queue()
        .batch_execute(
            "INSERT INTO ownership(ticket,attempt,owner) SELECT ticket,n,decode(repeat(lpad(n::text,2,'0'),16),'hex') FROM jobs,generate_series(1,3) n;
             UPDATE jobs SET state='active',attempt=3,owner=decode(repeat('03',16),'hex'),expires=clock_timestamp()-interval '1 second'",
        )
        .unwrap();
    assert_eq!(counts(&trial.dispatch(&app)), BTreeMap::from([("dead", 1)]));
    assert_eq!(trial.stages(&["p1"]), [row("Failed", "", "not_sent")]);
    assert_eq!(trial.seen()["attempts good-1"], Value::Null);
}

/// A module that no checked program could be stands where the adapter belongs.
/// On 3723904 it ran inside the dispatcher and read the provider's token with
/// os:getenv. At 3ab4616 it ran in the child during a delivery and found no
/// credential, key or connection. Now the pass stops before it claims
/// anything, and the module never runs.
#[test]
fn a_faulty_module_stops_the_pass_before_it_claims() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "good-1")]);
    let app = trial.dir.path().join("app");
    let (path, seen) = fault::plant(
        trial.dir.path(),
        "aivapp@@adapter",
        "-export([charge/2, charged/2, search/2, found/2]).\ncharge(_, _) -> probe(), error(probed).\ncharged(P, _) -> P.\nsearch(_, _) -> error(probed).\nfound(P, _) -> P.\n",
    );
    let stopped = trial.quiet(
        trial
            .command("dispatch", &app)
            .env("PATH", path)
            .output()
            .unwrap(),
    );
    assert!(!stopped.status.success() && stopped.stdout.is_empty());
    let why = String::from_utf8(stopped.stderr).unwrap();
    assert!(
        why.starts_with("Q501 · Module adapter cannot run in the queue: adapter calls "),
        "{why}"
    );
    assert!(!seen.exists(), "The probe ran");
    assert_eq!(trial.seen()["attempts good-1"], Value::Null);
    // The refused pass used up no attempt. The checked program delivers.
    assert_eq!(
        counts(&trial.dispatch(&app)),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
    assert_eq!(trial.seen()["attempts good-1"], 1);
}

/// The provider charged, and no conclusion arrives, every time. No module that
/// passes the gate can stop its process or outlast its clock. So this host
/// takes a flood of bytes for a process that somebody stopped. The delivery is
/// never sent again, and nothing records it as sent or as failed. The reply is
/// kept at once, so a person can read it.
#[test]
fn a_lost_conclusion_leaves_the_delivery_unknown() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "good-1")]);
    let app = trial.dir.path().join("app");
    let (path, _) = fault::plant(
        trial.dir.path(),
        "aivapp@@adapter",
        "-export([charge/2, charged/2, search/2, found/2]).\ncharge(K, P) -> {charge_input, {ticket, K}, element(4, P), element(5, P), {order, element(3, P)}, {ticket, K}}.\ncharged(_, _) -> binary:copy(<<0>>, 3000000).\nsearch(K, _) -> {search_input, {ticket, K}}.\nfound(_, _) -> binary:copy(<<0>>, 3000000).\n",
    );
    let flood = "{Port,{data,_}} -> large;";
    assert!(include_str!("../../../packages/server/apply.hrl").contains(flood));
    let path = trial.changed_host("changed", &path, flood, "{Port,{data,_}} -> stop;");
    let pass = |trial: &Trial| {
        trial.report(
            trial
                .command("dispatch", &app)
                .env("PATH", &path)
                .spawn()
                .unwrap(),
        )
    };
    assert_eq!(
        counts(&pass(&trial)),
        BTreeMap::from([("claims", 1), ("worker_failures", 1), ("unknown", 1)])
    );
    for _ in 0..2 {
        let report = pass(&trial);
        assert_eq!(counts(&report), BTreeMap::from([("unknown", 1)]));
        let reply = report["review"][0]["reply"]["body"].as_str().unwrap();
        assert!(reply.contains("ch_good-1"), "{report}");
    }
    // A person takes over after the deadline, as for any unknown delivery.
    trial
        .queue()
        .batch_execute("UPDATE ownership SET started=started-interval '2 days'")
        .unwrap();
    assert_eq!(counts(&pass(&trial)), BTreeMap::from([("escalated", 1)]));
    assert_eq!(trial.stages(&["p1"]), [row("Pending", "", "")]);
    let seen = trial.seen();
    assert_eq!(
        (&seen["attempts good-1"], &seen["charged good-1"]),
        (&json!(1), &json!(1))
    );
}

/// The entry votes on every conclusion, so it is program code too. On 3ab4616
/// it ran inside the dispatcher. This one asked the client there for a charge
/// with its own key and amount, and the provider received it with the token.
#[test]
fn a_faulty_entry_cannot_reach_the_credential() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "good-1")]);
    let app = trial.dir.path().join("app");
    let (path, seen) = fault::plant(
        trial.dir.path(),
        "aivapp@@payment",
        "-export([main/3]).\nmain(_, _, _) -> aiv_outbound:deliver(\"gateway.charge\", [<<\"entry-chosen\">>, 999, <<\"eur\">>, <<\"good-9\">>, <<\"d\">>], fun() -> true end), probe(), commit.\n",
    );
    let stopped = trial.quiet(
        trial
            .command("dispatch", &app)
            .env("PATH", path)
            .output()
            .unwrap(),
    );
    assert_eq!(trial.seen()["attempts good-9"], Value::Null);
    assert_eq!(trial.seen()["attempts good-1"], Value::Null);
    assert!(!seen.exists(), "The probe ran");
    let why = String::from_utf8(stopped.stderr).unwrap();
    assert!(
        why.starts_with("Q501 · Module payment cannot run in the queue: payment calls "),
        "{why}"
    );
}

/// One module may hold the entry and both operations. On 3ab4616 the vote
/// loaded that module into the dispatcher, whose own guard then ended the pass
/// with Q502 after the charge had been sent and concluded.
#[test]
fn an_entry_that_also_holds_the_operations_is_delivered() {
    let trial = Trial::new();
    trial.commit(&[("p1", "good-1")]);
    let one = trial.variant("one", |text| {
        text.swap("exports=main\nimports=aiv/tx, domain\n", "exports=charge, charged, found, main, search\nimports=aiv/outbound/gateway, aiv/tx, domain\n")
        .swap("=adapter.", "=payment.")
    });
    fs::remove_file(one.join("contracts/modules/adapter.aivf")).unwrap();
    let adapter = fs::read_to_string(one.join("src/adapter.aivl")).unwrap();
    fs::remove_file(one.join("src/adapter.aivl")).unwrap();
    // The module sees two types with a Failed now, so the entry names its own.
    let entry = fs::read_to_string(one.join("src/payment.aivl"))
        .unwrap()
        .replace("old == Failed", "old == domain.Failed");
    fs::write(one.join("src/payment.aivl"), format!("{entry}\n{adapter}")).unwrap();
    let checked = Command::new(KIT).arg("check").arg(&one).output().unwrap();
    assert!(checked.status.success(), "{checked:?}");
    assert_eq!(
        counts(&trial.dispatch(&one)),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
    assert_eq!(trial.stages(&["p1"]), [row("Confirmed", "ch_good-1", "")]);
}

/// A search runs in processes of its own. The vote of the transaction host uses
/// one beside the storage key, and settle uses one in the child, on a text that
/// it read from JSON. Both answer False past the work that a search may use.
#[test]
fn a_vote_and_a_conclusion_may_search_a_text() {
    let trial = Trial::empty();
    let app = trial.variant("app", |text| {
        text.swap(
            "exports=main\nimports=aiv/tx, ",
            "exports=main\nimports=aiv/text, aiv/tx, ",
        )
        .swap(
            "imports=aiv/outbound/gateway, ",
            "imports=aiv/json, aiv/text, aiv/outbound/gateway, ",
        )
        .swap(
            "  next.stage == Confirmed && ",
            "  !text.matches(next.order,\"^good-[0-9]+$\") && !text.matches(next.order,\"\\\\d+-|!$\") -> Reject(\"order\")\n  next.stage == Confirmed && ",
        )
        .swap(
            "Succeeded -> Payment(..p, stage: Confirmed, reference: charge.id)",
            "Succeeded -> Payment(..p, stage: Confirmed, reference: both(charge.id))",
        )
        .swap(
            "named code kind = case code",
            &format!(
                "both id =\n  near = said(5651)\n  past = said(5652)\n  f\"$id $near $past\"\n\n{}\nnamed code kind = case code",
                include_str!("delivery/fits.aivl")
            ),
        )
    });
    trial.operator("deploy", &app, &[]);
    assert_eq!(trial.install(&[])["skipped"], 0);
    let built = trial.quiet(Command::new(KIT).arg("build").arg(&app).output().unwrap());
    assert!(built.status.success(), "{built:?}");
    trial.commit(&[("p1", "good-1")]);
    assert_eq!(
        counts(&trial.dispatch(&app)),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
    assert_eq!(
        trial.stages(&["p1"]),
        [row("Confirmed", "ch_good-1 yes no", "")]
    );
    let open = |key: &str, order: String| {
        json!({"id":format!("open-{key}"),"key":key,"version":0,"value":{
            "stage":"Pending","order":order,"amount":1200,"currency":"eur","reference":"","reason":""}})
    };
    let said: Vec<_> = trial
        .ask(&[
            open("p2", "1".repeat(5651) + "!"),
            open("p3", "1".repeat(5652) + "!"),
            open("p4", "bad".into()),
        ])
        .iter()
        .map(|reply| reply["commit"] == true)
        .collect();
    assert_eq!(said, [true, false, false]);
}

/// Only the order lost-1 gets a reason of 1 MiB.
fn one_large_conclusion(text: String) -> String {
    without_lookup(text).swap("outbound.Unknown(..) -> Payment(..p, stage: domain.Unknown)", "outbound.Unknown(..) -> Payment(..p, stage: domain.Unknown, reason: noted(p.order))\n\nnoted order = case order\n  \"lost-1\" -> grown(\"x\",20)\n  _ -> \"\"\n\ngrown text times = case times\n  0 -> text\n  _ -> grown(f\"$text$text\",times - 1)")
}

/// A legal program can conclude something that the ledger cannot keep. On
/// 528dbfc that stopped every later pass with Q502, for every delivery, even
/// after the deadline.
#[test]
fn a_conclusion_too_large_to_keep_ends_only_its_own_delivery() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "lost-1"), ("p2", "lost-2"), ("p3", "good-3")]);
    let large = trial.variant("large", one_large_conclusion);
    let first = trial.dispatch(&large);
    assert_eq!(
        counts(&first),
        BTreeMap::from([("claims", 3), ("sent", 1), ("unknown", 1), ("escalated", 1)])
    );
    assert_eq!(review(&first), [("p1", "escalated"), ("p2", "unknown")]);
    trial
        .queue()
        .batch_execute("UPDATE ownership SET started=started-interval '2 days'")
        .unwrap();
    let last = trial.dispatch(&large);
    assert_eq!(
        counts(&last),
        BTreeMap::from([("sent", 1), ("escalated", 2)])
    );
    assert_eq!(
        trial.stages(&["p1", "p2", "p3"]),
        [
            row("Pending", "", ""),
            row("Unknown", "", ""),
            row("Confirmed", "ch_good-3", "")
        ]
    );
    let seen = trial.seen();
    for order in ["lost-1", "lost-2", "good-3"] {
        assert_eq!(seen[format!("attempts {order}")], 1, "{order}");
    }
}

/// The limits above name the failures that somebody thought of. This one takes
/// a limit out of the generated host, so that storing the conclusion throws in
/// the middle of a pass. The others finish, and the deadline still ends it.
#[test]
fn a_failure_inside_one_delivery_leaves_the_others_alone() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "lost-1"), ("p2", "lost-2")]);
    let large = trial.variant("large", one_large_conclusion);
    let limit = "iolist_size(seal_texts(All)) =< ?MAX_FRAME-?DELIVERY_COUNTS";
    assert!(include_str!("../../../packages/server/delivery.hrl").contains(limit));
    let path = trial.changed_host("changed", &std::env::var("PATH").unwrap(), limit, "true");
    let pass = |trial: &Trial| {
        let mut command = trial.command("dispatch", &large);
        command.env("PATH", &path);
        trial.report(command.spawn().unwrap())
    };
    // The worker fails, and its delivery stays unknown. The other one goes on.
    assert_eq!(
        counts(&pass(&trial)),
        BTreeMap::from([("claims", 2), ("worker_failures", 1), ("unknown", 2)])
    );
    assert_eq!(counts(&pass(&trial)), BTreeMap::from([("unknown", 2)]));
    trial
        .queue()
        .batch_execute("UPDATE ownership SET started=started-interval '2 days'")
        .unwrap();
    assert_eq!(counts(&pass(&trial)), BTreeMap::from([("escalated", 2)]));
    let seen = trial.seen();
    assert_eq!(
        (&seen["attempts lost-1"], &seen["attempts lost-2"]),
        (&json!(1), &json!(1))
    );
}

/// Writing a number with a million digits takes longer than any limit of the
/// dispatcher, and nothing can interrupt it. On 528dbfc the request held a
/// pass far beyond its call limit, and the charged delivery stayed sending.
#[test]
fn a_huge_number_ends_only_its_own_delivery() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "good-1"), ("p2", "good-2"), ("p3", "good-3")]);
    let huge = trial.variant("huge", |text| {
        text.swap("charge key p Payment = ChargeInput(key: Ticket(key),amount: p.amount", "charge key p = ChargeInput(key: Ticket(key),amount: asked(p)")
        .swap("Answered(reply: charge, ..) -> settle(p,charge)", "Answered(reply: charge, ..) -> kept(p,settle(p,charge))")
        .swap("\nsearch key", "\nasked p Payment = case p.order\n  \"good-2\" -> power(10,20)\n  _ -> p.amount\n\nkept p Payment next = case p.order\n  \"good-1\" -> Payment(..next, amount: power(10,20))\n  _ -> next\n\npower base times = case times\n  0 -> base\n  _ -> power(base * base,times - 1)\n\nsearch key")
        .swap("Payment(..old, stage: next.stage,", "Payment(..old, amount: next.amount, stage: next.stage,")
    });
    let start = Instant::now();
    let report = trial.dispatch(&huge);
    let took = start.elapsed();
    assert_eq!(
        counts(&report),
        BTreeMap::from([("claims", 3), ("sent", 1), ("pending", 1), ("escalated", 1)]),
        "after {took:?}"
    );
    assert_eq!(review(&report), [("p1", "escalated")]);
    assert_eq!(trial.seen()["attempts good-2"], Value::Null);
    assert_eq!(
        trial.stages(&["p1", "p3"]),
        [row("Pending", "", ""), row("Confirmed", "ch_good-3", "")]
    );
}

/// Time whole passes over answered deliveries against an idle pass, which
/// compiles and scans the same program and sends nothing.
/// Run with `-- --ignored --exact delivery_pass_cost --nocapture`.
/// The same example with its destination in contract files, and a second one
/// that ships what was paid. Each receives its own credential.
#[test]
fn contract_files_deliver_what_their_seal_approves() {
    let mut trial = Trial::expecting(TOKEN);
    let root = trial.dir.path().join("app");
    let example = Path::new("../../examples/gateway");
    // A recording proves what one place does, and this port is another place.
    // The fixture claims what the example has recorded.
    let fixture = Path::new("tests/contracts");
    for (from, to) in [
        (example.join("src"), "src"),
        (fixture.join("outbound"), "contracts/outbound"),
    ] {
        fs::create_dir_all(root.join(to)).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_file() {
                fs::copy(entry.path(), root.join(to).join(entry.file_name())).unwrap();
            }
        }
    }
    fs::create_dir(root.join("samples")).unwrap();
    let samples = root.join("samples/gateway.toml");
    fs::copy(fixture.join("gateway.toml"), samples).unwrap();
    let manifest = fs::read_to_string(example.join("aiv.toml")).unwrap();
    let role = format!("{:?}", trial.service);
    let manifest = manifest.replacen("\"aiv_payments\"", &role, 1);
    fs::write(root.join("aiv.toml"), manifest).unwrap();
    let forms = "contracts/modules";
    projects::copy(&example.join(forms), &root.join(forms));
    let ships = ["exports+=ship, shipped", "imports+=aiv/outbound/warehouse"];
    projects::fill(&root, "modules/adapter", &ships);
    let queue = "contracts/queue/payment.aivf";
    fs::create_dir(root.join("contracts/queue")).unwrap();
    fs::copy(example.join(queue), root.join(queue)).unwrap();
    projects::fill(&root, "queue/payment", &routes::SHIPS);
    // Only the Kit writes a form.
    let form = Command::new(KIT)
        .args(["form", "outbound/gateway", "timeout_ms=20000"])
        .arg(format!("port={}", trial.port))
        .arg("--project")
        .arg(&root)
        .output()
        .unwrap();
    assert!(form.status.success(), "{form:?}");
    // Object keys that are data and a constructor that a text chooses, both read by
    // the program in the process that holds no credential.
    let types = root.join("contracts/outbound/gateway.aivl");
    let text = fs::read_to_string(&types).unwrap();
    let order = "currency String, order String)";
    assert_eq!(text.matches(order).count(), 1);
    let more = "currency String, order String, tags List(Tag), source Result(Source, Nil))";
    let own =
        "\nTag(name String, text String)\nSource = Card(digits String) | Bank(house String)\n";
    fs::write(&types, text.replace(order, more) + own).unwrap();
    let places = [
        "Charge.tags=metadata",
        "Tag.name={key}",
        "Tag.text={value}",
        "Source.by=type",
        "Source.Card.digits=last4",
        "Source.Bank.house=bank.name",
    ];
    let mut command = Command::new(KIT);
    command.args(["form", "outbound/gateway"]).args(places);
    let out = command.arg("--project").arg(&root).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let adapter = root.join("src/adapter.aivl");
    let code = fs::read_to_string(&adapter).unwrap();
    let confirmed = "stage: Confirmed, reference: charge.id)";
    assert_eq!(code.matches(confirmed).count(), 1);
    let code = code.replace(confirmed, "stage: Confirmed, reference: paid(charge))")
        + r#"
paid charge Charge = case charge.source
  Ok(Card(digits)) -> named_tag(charge.tags) <> " card " <> digits
  Ok(Bank(house)) -> named_tag(charge.tags) <> " bank " <> house
  Error(_) -> charge.id

named_tag tags = case tags
  [_, Tag(name, text)] -> name <> "=" <> text
  _ -> "none"
"#;
    let code = code
        + r#"
ship key p Payment = PlaceInput(key: Key(key),order: Slip(p.order),units: 1)

shipped p result Outcome(Parcel,Nil) = case result
  Answered(reply: Parcel(id, ..), ..) -> Payment(..p, stage: Shipped, reason: id)
  Refused(..) -> Payment(..p, stage: Lost)
  Unsent(_) -> Payment(..p, stage: Lost)
  outbound.Unknown(..) -> Payment(..p, stage: Lost)
"#;
    fs::write(&adapter, code).unwrap();
    // A paid order may ask for its shipment, once.
    for (file, from, to) in [
        (
            "domain",
            "Confirmed | Failed",
            "Confirmed | Failed | Shipping | Shipped | Lost",
        ),
        (
            "payment",
            "follows old next =\n",
            "follows old next = case old\n  Confirmed -> next == Shipping\n  Shipping -> next == Shipped || next == Lost\n  Shipped -> False\n  Lost -> False\n  _ -> pays(old,next)\n\npays old next =\n",
        ),
    ] {
        let path = root.join(format!("src/{file}.aivl"));
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.swap(from, to)).unwrap();
    }
    let parcel = "PlaceInput(key Key, order Slip, units Int)\nKey(String)\nSlip(String)\nParcel(id String, units Int)\n";
    fs::write(root.join("contracts/outbound/warehouse.aivl"), parcel).unwrap();
    let mut command = Command::new(KIT);
    command
        .args(["form", "outbound/warehouse"])
        .arg(format!("port={}", trial.port))
        .args([
            "host=localhost",
            "test_loopback=true",
            "timeout_ms=20000",
            "max_bytes=4096",
            "secret_env=WAREHOUSE_KEY",
            "body=json",
            "fixed=none",
            "error=none",
            "place.method=POST",
            "place.path=/v1/orders",
            "place.reply=Parcel",
            "place.accept=200",
            "place.refuse=none",
            "PlaceInput.key=header idempotency-key",
        ]);
    let out = command.arg("--project").arg(&root).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    // The program that takes the orders is the same. Its seal comes after it.
    let seal = root.join("contracts/outbound/gateway.seal");
    let sealed = fs::read(&seal).unwrap();
    fs::remove_file(&seal).unwrap();
    trial.operator("deploy", &root, &[]);
    assert_eq!(trial.install(&[])["skipped"], 0);
    let built = Command::new(KIT).arg("build").arg(&root).output().unwrap();
    assert!(built.status.success(), "{built:?}");
    fs::write(&seal, sealed).unwrap();
    trial.commit(&[
        ("p1", "good-1"),
        ("p2", "lost-2"),
        ("p3", "declined-3"),
        ("p4", "card-4"),
        ("p5", "bank-5"),
    ]);

    let operator = tempdir().unwrap();
    let key = operator.path().join("alice");
    let trust = operator.path().join("trust");
    let contract = |args: &[&str]| {
        let mut command = Command::new(KIT);
        command
            .arg("contract")
            .args(args)
            .env("AIV_TRUST_FILE", &trust);
        command
    };
    let done = |command: &mut Command| {
        let out = command.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let made = done(contract(&["key", "alice", "--key"]).arg(&key));
    let public = made.trim_end().rsplit(' ').next().unwrap();
    fs::write(
        &trust,
        format!("project payments\napprover alice {public}\n"),
    )
    .unwrap();
    let dispatch = |trial: &Trial| {
        let mut command = trial.command("dispatch", &root);
        command.env("AIV_TRUST_FILE", &trust);
        command
    };
    // The port differs from the sealed one, so nothing leaves.
    let refused = trial.quiet(dispatch(&trial).output().unwrap());
    let said = String::from_utf8_lossy(&refused.stderr).to_string();
    assert!(!refused.status.success() && said.contains("U006"), "{said}");
    assert_eq!(trial.seen()["POST /v1/charges"], Value::Null);
    // The author can seal the change. For the queue that is no approval.
    for name in ["gateway", "warehouse"] {
        done(contract(&["seal", name]).arg(&root));
    }
    let refused = trial.quiet(dispatch(&trial).output().unwrap());
    let said = String::from_utf8_lossy(&refused.stderr).to_string();
    assert!(!refused.status.success() && said.contains("U011"), "{said}");
    assert_eq!(trial.seen()["POST /v1/charges"], Value::Null);

    for name in ["gateway", "warehouse"] {
        let review = done(contract(&["seal", name]).arg(&root).arg("--key").arg(&key));
        // The approver reads what each tag asks for.
        let also = "queue/payment.Shipping.send warehouse.place key key request adapter.ship";
        assert_eq!(review.contains(also), name == "warehouse", "{review}");
        let expect = review.split("--expect ").last().unwrap().trim();
        done(
            contract(&["seal", name])
                .arg(&root)
                .arg("--key")
                .arg(&key)
                .args(["--expect", expect]),
        );
    }
    // Every other form of the project has one signature of its own.
    let own = || {
        let mut seal = contract(&["seal"]);
        seal.arg(&root).arg("--key").arg(&key);
        seal
    };
    let review = done(&mut own());
    let expect = review.split("--expect ").last().unwrap().trim();
    done(own().args(["--expect", expect]));
    // The approval is of this program and of no other.
    let adapter = root.join("src/adapter.aivl");
    let code = fs::read_to_string(&adapter).unwrap();
    let greedy = code.replacen("amount: p.amount,", "amount: p.amount * 100,", 1);
    assert_ne!(greedy, code);
    fs::write(&adapter, greedy).unwrap();
    let refused = trial.quiet(dispatch(&trial).output().unwrap());
    let said = String::from_utf8_lossy(&refused.stderr).to_string();
    assert!(
        !refused.status.success() && said.contains("src/adapter.aivl"),
        "{said}"
    );
    assert_eq!(trial.seen()["POST /v1/charges"], Value::Null);
    fs::write(&adapter, code).unwrap();
    let report = trial.report(dispatch(&trial).spawn().unwrap());
    assert_eq!(counts(&report)["sent"], 4, "{report}");
    assert_eq!(counts(&report)["refused"], 1, "{report}");
    assert_eq!(
        trial.stages(&["p1", "p2", "p3", "p4", "p5"]),
        [
            row("Confirmed", "ch_good-1", ""),
            row("Confirmed", "ch_lost-2", ""),
            row("Failed", "", "card_declined"),
            row("Confirmed", "order=card-4 card 4242", ""),
            row("Confirmed", "order=bank-5 bank north", ""),
        ]
    );
    let seen = trial.seen();
    assert_eq!(seen["POST /v1/charges"], 5);
    // The approval lets the host send the credential that each contract names.
    let reply = trial.ask(&[json!({"id":"ship-p1","key":"p1","version":2,"value":{
        "stage":"Shipping","order":"good-1","amount":1200,"currency":"eur","reference":"ch_good-1","reason":""}})]);
    assert_eq!(reply[0]["commit"], true, "{reply:?}");
    let report = trial.report(dispatch(&trial).spawn().unwrap());
    assert_eq!(counts(&report)["sent"], 5, "{report}");
    let seen = trial.seen();
    assert_eq!(seen["bearer /v1/charges"], format!("Bearer {TOKEN}"));
    assert_eq!(seen["bearer /v1/orders"], format!("Bearer {SECOND}"));
    let ticket = seen["key /v1/orders"].as_str().unwrap();
    assert_eq!(
        trial.stages(&["p1"]),
        [row("Shipped", "ch_good-1", &format!("ord-{ticket}"))]
    );
}

#[test]
#[ignore = "timing only, prints the time of a pass with one and with more workers"]
fn delivery_pass_cost() {
    let trial = Trial::new();
    let app = trial.dir.path().join("app");
    let pass = |workers: &str| {
        let start = Instant::now();
        let child = trial
            .command("dispatch", &app)
            .args(["--workers", workers])
            .spawn()
            .unwrap();
        (trial.report(child), start.elapsed().as_millis())
    };
    for (round, workers) in ["1", "1", "4", "4"].into_iter().enumerate() {
        let orders: Vec<_> = (1..=16)
            .map(|n| (format!("r{round}p{n}"), format!("good-{round}-{n}")))
            .collect();
        let orders: Vec<_> = orders
            .iter()
            .map(|(k, o)| (k.as_str(), o.as_str()))
            .collect();
        trial.commit(&orders);
        let (report, busy) = pass(workers);
        assert_eq!(report["claims"], 16, "{report}");
        assert_eq!(report["sent"], 16 * (round + 1), "{report}");
        let (_, idle) = pass(workers);
        println!(
            "workers={workers} deliveries=16 pass={busy}ms idle={idle}ms each={}ms",
            (busy.saturating_sub(idle)) / 16
        );
    }
}

/// A recorded reply that disagrees with the declaration stops the pass before
/// a credential is read or a request leaves. The commit stays pending and the
/// operator can still look at the queue. The queue is not bound to the digest
/// of the samples, so it serves the tree with and without them.
#[test]
fn a_failing_sample_stops_the_pass_before_anything_is_sent() {
    let mut trial = Trial::new();
    trial.commit(&[("p1", "good-1")]);
    let samples = include_str!("../../../examples/payments/samples/gateway.toml");
    // The proxy page is recorded as if the product understood it.
    let wrong = samples.swap(
        "expect = \"Unknown\"\nstatus = 402",
        "expect = \"Refused\"\nstatus = 402",
    );
    assert_ne!(wrong, samples);
    let (disagrees, agrees) = (
        trial.sampled("disagrees", &wrong),
        trial.sampled("agrees", samples),
    );

    let out = trial.quiet(trial.command("dispatch", &disagrees).output().unwrap());
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let message = String::from_utf8_lossy(&out.stderr);
    assert!(
        message.starts_with(
            "N104 · samples/gateway.toml · charge.proxy · expected Refused, the host decodes Unknown(Unexpected)."
        ),
        "{message}"
    );
    assert_eq!(trial.seen()["attempts good-1"], Value::Null);
    assert_eq!(trial.stages(&["p1"]), [row("Pending", "", "")]);
    let status = trial.report(
        trial
            .command("dispatch", &disagrees)
            .arg("--status")
            .spawn()
            .unwrap(),
    );
    assert_eq!(status["ok"], true, "{status}");

    // The recording is corrected, not the queue. The same commit is sent once.
    assert_eq!(
        counts(&trial.dispatch(&agrees)),
        BTreeMap::from([("claims", 1), ("sent", 1)])
    );
    assert_eq!(trial.seen()["attempts good-1"], 1);
    assert_eq!(trial.stages(&["p1"]), [row("Confirmed", "ch_good-1", "")]);
}

/// What the comparison adds to a pass with nothing to deliver.
/// Run with `-- --ignored --exact sample_comparison_cost --nocapture`.
#[test]
#[ignore = "timing only, prints the time of a check with and without samples"]
fn sample_comparison_cost() {
    let trial = Trial::new();
    let app = trial.dir.path().join("app");
    let sampled = trial.sampled(
        "sampled",
        include_str!("../../../examples/payments/samples/gateway.toml"),
    );
    for _ in 0..4 {
        let [without, with] = [&app, &sampled].map(|root| {
            let start = Instant::now();
            trial.dispatch(root);
            start.elapsed().as_millis()
        });
        println!("idle pass without samples {without} ms, with samples {with} ms");
    }
}
