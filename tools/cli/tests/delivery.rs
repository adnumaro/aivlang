//! Check a queued adapter with an independent Aiv oracle and its contract with
//! the dispatcher. No socket or database.
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

#[cfg(unix)]
#[path = "delivery/fault.rs"]
mod fault;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const MANIFEST: &str = include_str!("../../../examples/payments/aiv.toml");
const DOMAIN: &str = include_str!("../../../examples/payments/src/domain.aivl");
const PAYMENT: &str = include_str!("../../../examples/payments/src/payment.aivl");
const ADAPTER: &str = include_str!("../../../examples/payments/src/adapter.aivl");
const ORACLE: &str = include_str!("delivery/oracle.aivl");

fn project(manifest: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    // These projects carry no samples, so their manifest states none.
    let manifest = manifest
        .lines()
        .filter(|line| !line.starts_with("samples = "))
        .map(|line| format!("{line}\n"))
        .collect::<String>();
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    for (name, source) in files {
        fs::write(dir.path().join(format!("src/{name}.aivl")), source).unwrap();
    }
    dir
}

fn kit(root: &Path, args: &[&str]) -> Output {
    Command::new(KIT)
        .args(args)
        .arg(root)
        .env("GATEWAY_KEY", "synthetic-gateway-key")
        .output()
        .unwrap()
}

#[track_caller]
fn swap(text: &str, from: &str, to: &str) -> String {
    let changed = text.replacen(from, to, 1);
    assert_ne!(changed, text, "{from}");
    changed
}

/// The same modules under a console entry that only prints a verdict.
fn judge(payment: &str, adapter: &str) -> String {
    let (head, rest) = MANIFEST.split_once("[encryption]").unwrap();
    let (_, outbound) = rest.split_once("[outbound.gateway]").unwrap();
    let manifest = swap(head, "entry = \"payment\"", "entry = \"oracle\"")
        + "[modules.oracle]\nexports = ['main']\ngrants = ['Print']\nimports = ['aiv/console', 'aiv/tx', 'aiv/outbound/gateway', 'domain', 'payment', 'adapter']\n[outbound.gateway]"
        + outbound;
    // The entry of a console program gets no types from the host.
    let payment = swap(
        payment,
        "main key next Payment prior =",
        "main key next prior Result(Payment,Nil) =",
    );
    let dir = project(
        &manifest,
        &[
            ("domain", DOMAIN),
            ("payment", &payment),
            ("adapter", adapter),
            ("oracle", ORACLE),
        ],
    );
    let out = kit(dir.path(), &["run"]);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_adapter_matches_an_independent_oracle() {
    assert_eq!(judge(PAYMENT, ADAPTER), "checked \n");
}

/// A test that no wrong program can fail proves nothing.
#[test]
fn the_oracle_detects_each_planted_defect() {
    const UNKNOWN: &str = "outbound.Unknown(..) -> Payment(..p, stage: domain.Unknown)";
    let mutants = [
        // The checker accepts an explicit wrong row. Only a test can reject it.
        (
            "adapter",
            UNKNOWN,
            "outbound.Unknown(..) -> failed(p,\"assumed\")",
            "doubt",
        ),
        (
            "adapter",
            "Unsent(_) -> failed(p,\"not_sent\")",
            "Unsent(_) -> Payment(..p, stage: domain.Unknown)",
            "unsent",
        ),
        (
            "adapter",
            "failed(p,named(code,kind))",
            "failed(p,kind)",
            "refused",
        ),
        (
            "adapter",
            "charge.amount != p.amount",
            "False",
            "other_amount",
        ),
        (
            "adapter",
            "Page([charge])",
            "Page([charge, .._])",
            "ambiguous",
        ),
        (
            "adapter",
            "ChargeInput(key,amount: p.amount,currency: p.currency,order: p.order,delivery: key)",
            "ChargeInput(key,amount: p.amount,currency: p.currency,order: key,delivery: p.order)",
            "request",
        ),
        (
            "payment",
            "old == Confirmed || old == Failed",
            "old == Failed",
            "transition",
        ),
        (
            "payment",
            " && next == Payment(..old, stage: next.stage, reference: next.reference, reason: next.reason)",
            "",
            "payload",
        ),
        (
            "payment",
            "next.stage == Confirmed && next.reference == \"\"",
            "next.amount == 0",
            "unproven",
        ),
        (
            "payment",
            "p.stage == Pending && empty",
            "empty",
            "opening",
        ),
    ];
    std::thread::scope(|scope| {
        for group in mutants.chunks(4) {
            scope.spawn(move || {
                for (module, from, to, label) in group {
                    let report = if *module == "payment" {
                        judge(&swap(PAYMENT, from, to), ADAPTER)
                    } else {
                        judge(PAYMENT, &swap(ADAPTER, from, to))
                    };
                    assert!(
                        report.split(' ').any(|found| found == *label),
                        "{from} -> {to}: {report}"
                    );
                }
            });
        }
    });
}

#[track_caller]
fn refused(manifest: &str, adapter: &str, code: &str) -> String {
    let dir = project(
        manifest,
        &[
            ("domain", DOMAIN),
            ("payment", PAYMENT),
            ("adapter", adapter),
        ],
    );
    let out = kit(dir.path(), &["check", "--json"]);
    assert!(!out.status.success(), "expected {code}: {out:?}");
    let issue: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(issue["code"], code, "{issue}");
    issue["message"].as_str().unwrap().into()
}

/// The mistake that started this work: every other row is a failure.
#[test]
fn a_wildcard_cannot_turn_a_lost_reply_into_a_failure() {
    let wildcard = swap(
        ADAPTER,
        "  outbound.Unknown(..) -> Payment(..p, stage: domain.Unknown)\n",
        "  _ -> failed(p,\"other\")\n",
    );
    let message = refused(MANIFEST, &wildcard, "T005");
    // The domain has an Unknown too, so the row has to name its module.
    assert!(message.contains("the row outbound.Unknown(..)"), "{message}");
    // A status that the operator adds later needs its own decision.
    let extended = swap(
        MANIFEST,
        r#"["succeeded", "failed"]"#,
        r#"["succeeded", "failed", "disputed"]"#,
    );
    let message = refused(&extended, ADAPTER, "T001");
    assert!(message.contains("  Disputed -> ?"), "{message}");
}

#[test]
fn the_queue_only_accepts_an_approved_call_and_pure_operations() {
    let dir = project(
        MANIFEST,
        &[
            ("domain", DOMAIN),
            ("payment", PAYMENT),
            ("adapter", ADAPTER),
        ],
    );
    let out = kit(dir.path(), &["inspect", "--json"]);
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["dispatch"]["send"]["call"], "gateway.charge");
    // No module of this program holds an effect. The operator named the call.
    assert!(
        report["effects"]
            .as_object()
            .unwrap()
            .values()
            .all(|e| e.as_array().unwrap().is_empty()),
        "{report}"
    );
    assert!(kit(dir.path(), &["build"]).status.success());

    for (from, to) in [
        ("on = \"stage=Pending\"", "on = \"stage=Missing\""),
        ("on = \"stage=Pending\"", "on = \"order=Pending\""),
        ("call = \"gateway.charge\"", "call = \"gateway.refund\""),
        ("call = \"gateway.charge\"", "call = \"other.charge\""),
        // A lookup can never change the provider.
        (
            "call = \"gateway.search\", key = \"delivery\", request = \"adapter.search\", settle = \"adapter.found\"",
            "call = \"gateway.charge\", key = \"key\", request = \"adapter.charge\", settle = \"adapter.charged\"",
        ),
        (
            "request = \"adapter.charge\"",
            "request = \"adapter.search\"",
        ),
        (
            "request = \"adapter.charge\"",
            "request = \"adapter.settle\"",
        ),
        ("settle = \"adapter.charged\"", "settle = \"adapter.found\""),
        // A call that nobody settles is not an exchange.
        (", settle = \"adapter.charged\" }", " }"),
        (
            "settle = \"adapter.charged\"",
            "settle = \"adapter.failed\"",
        ),
        // The operator names the input that carries the delivery's own key.
        ("key = \"key\", ", ""),
        ("key = \"key\", ", "key = \"amount\", "),
        ("key = \"key\", ", "key = \"missing\", "),
        ("deadline_seconds = 86400", "deadline_seconds = 0"),
        ("deadline_seconds = 86400\n", ""),
    ] {
        refused(&swap(MANIFEST, from, to), ADAPTER, "N201");
    }
    // A program that ignores the outcome does not have the required type.
    let blind = swap(
        ADAPTER,
        "charged p result = case result",
        "charged p _ = failed(p,\"x\")\n\nother p result = case result",
    );
    refused(MANIFEST, &blind, "N201");
    // The queue and the member directory are separate for now.
    refused(
        &format!("{MANIFEST}\n[access]\nmember = ['stage']\n"),
        ADAPTER,
        "N201",
    );
    // Third-party code only links into console programs, never into a queue.
    let external = swap(
        MANIFEST,
        "[encryption]",
        "[external]\npolicy = \"strict\"\n\n[encryption]",
    );
    let external = swap(
        &external,
        "imports = [\"aiv/outbound/gateway\", \"domain\"]",
        "imports = [\"aiv/outbound/gateway\", \"aiv/external/decimal\", \"domain\"]\ngrants = [\"External\"]",
    );
    refused(&external, ADAPTER, "X105");
    // The storage key can never become a provider credential.
    refused(
        &swap(MANIFEST, "\"GATEWAY_KEY\"", "\"AIV_PAYMENTS_KEY\""),
        ADAPTER,
        "N101",
    );
}

/// Values that a dispatcher holds. The process that starts the child keeps all
/// of them in its environment here, which no dispatcher does.
#[cfg(unix)]
const HELD: [(&str, &str); 9] = [
    ("GATEWAY_KEY", "synthetic-gateway-key"),
    ("AIV_PAYMENTS_KEY", "synthetic-storage-key-5d1c"),
    ("AIV_DISPATCH_KEY", "synthetic-dispatch-key-9e2b"),
    (
        "AIV_DATABASE_URL",
        "postgresql://127.0.0.1:1/x?user=svc&password=synthetic-pw-a",
    ),
    (
        "AIV_DISPATCH_DATABASE_URL",
        "postgresql://127.0.0.1:1/x?user=snd&password=synthetic-pw-b",
    ),
    (
        "AIV_ADMIN_DATABASE_URL",
        "postgresql://127.0.0.1:1/x?user=own&password=synthetic-pw-c",
    ),
    ("AIV_PG_CA_FILE", "/synthetic/pg-roots.pem"),
    ("AIV_OUTBOUND_CA_FILE", "/synthetic/roots.pem"),
    ("UNDECLARED_SECRET", "synthetic-undeclared-3c7a"),
];

/// A directory laid out like the dispatcher's own, around the packaged program.
#[cfg(unix)]
fn staged(planted: Option<&str>) -> (TempDir, std::path::PathBuf) {
    let dir = project(
        MANIFEST,
        &[
            ("domain", DOMAIN),
            ("payment", PAYMENT),
            ("adapter", ADAPTER),
        ],
    );
    let (path, seen) = match planted {
        Some(body) => fault::plant(dir.path(), "aivapp@@adapter", body),
        None => (std::env::var("PATH").unwrap(), dir.path().join("seen")),
    };
    let built = Command::new(KIT)
        .arg("build")
        .arg(dir.path())
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    let root = dir.path();
    fs::rename(
        root.join("build/payment.escript"),
        root.join("program.escript"),
    )
    .unwrap();
    fs::write(
        root.join("apply.escript"),
        include_str!("../../../runtime/beam/apply.escript"),
    )
    .unwrap();
    fs::write(
        root.join("host.escript"),
        concat!(
            include_str!("delivery/child.escript"),
            include_str!("../../../packages/server/apply.hrl")
        ),
    )
    .unwrap();
    (dir, seen)
}

/// The host leaves no directory of a finished operation behind.
#[cfg(unix)]
fn left(root: &Path) -> usize {
    fs::read_dir(root)
        .unwrap()
        .filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().starts_with("apply-")
        })
        .count()
}

/// The answer of the dispatcher's code for one operation of the program.
#[cfg(unix)]
fn applied(root: &Path, function: &str) -> String {
    // A dispatcher has a folder of its own. It names what it creates there with
    // a number that is unique in one process of OTP and not between two.
    let home = root.join(function);
    fs::create_dir(&home).unwrap();
    for entry in fs::read_dir(root).unwrap() {
        let file = entry.unwrap();
        if file.file_type().unwrap().is_file() {
            fs::hard_link(file.path(), home.join(file.file_name())).unwrap();
        }
    }
    let out = Command::new("escript")
        .arg(home.join("host.escript"))
        .arg(function)
        .envs(HELD)
        .env("ERL_CRASH_DUMP_SECONDS", "0")
        .output()
        .unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    assert_eq!(left(&home), 0);
    String::from_utf8(out.stdout).unwrap()
}

#[cfg(unix)]
const PLANTED: &str = r#"-export([charge/2, charged/2, search/2, found/2, dies/2, hangs/2, wrong/2, forged/2]).
charge(_, _) -> probe(), error(probed).
charged(P, _) -> P.
search(_, _) -> error(probed).
found(P, _) -> P.
dies(_, _) -> erlang:halt(3).
hangs(_, _) ->
    ok = file:write_file("../pid", os:getpid()),
    [erlang:suspend_process(Pid) || Pid <- processes(), Pid =/= self()],
    receive after infinity -> ok end.
wrong(Key, _) -> {charge_input, Key, <<"1200">>, <<"eur">>, <<"o-1">>, Key}.
forged(_, _) -> ok = file:write_file("result", <<"not a term">>), erlang:halt(0).
"#;

/// The checked program computes its request in the child, through the same
/// code that the dispatcher runs. Without this the next test proves nothing.
#[cfg(unix)]
#[test]
fn the_child_computes_the_request_of_the_checked_program() {
    let (dir, _) = staged(None);
    assert_eq!(
        applied(dir.path(), "charge"),
        "{ok,{charge_input,<<\"t-1\">>,1200,<<\"eur\">>,<<\"o-1\">>,<<\"t-1\">>}}\n"
    );
}

/// A module that no checked program could be stands in for a compiler fault.
/// On 3723904 the same module ran inside the dispatcher and read GATEWAY_KEY
/// with os:getenv, and it saw both PostgreSQL connections as ports.
#[cfg(unix)]
#[test]
fn a_faulty_module_finds_nothing_that_the_dispatcher_holds() {
    let (dir, seen) = staged(Some(PLANTED));
    assert_eq!(applied(dir.path(), "charge"), "failed\n");
    let seen = fault::read(&seen);
    let env = seen.lines().find(|line| line.starts_with("{env,")).unwrap();
    for (name, value) in HELD {
        assert!(
            seen.contains(&format!("{{{name:?},false}}"))
                || !name.contains("KEY") && !name.contains("URL"),
            "{name}"
        );
        assert!(!env.contains(name), "The child inherited {name}");
        assert!(!seen.contains(value), "The probe reached {name}");
    }
    for part in ["synthetic-pw-", "/synthetic/"] {
        assert!(!seen.contains(part), "{part}");
    }
    // It ran, it looked, and it had no connection to use.
    for found in [
        "{getenv,",
        "{dictionary,",
        "{persistent,",
        "{application,",
        "{arguments,",
        "{registered,",
        "{files,",
        "{states,",
        "{processes,",
    ] {
        assert!(seen.contains(found), "{found}");
    }
    assert!(seen.contains("{ports,[{name,\"forker\"}]}"), "{seen}");
    // shortcut: the child runs as the same user, so a new socket still opens. Change this line when its modules are checked before loading.
    assert!(seen.contains("{listen,{ok,"), "{seen}");
    // The only file beside it is the request that it was given.
    assert!(seen.contains("{files,[{\"request\",{ok,<<"), "{seen}");
}

/// A child that dies, is stopped or answers with the wrong shape gives no
/// answer. `failed` is the program's own answer. `lost` is a process that gave
/// none, after a second try. The dispatcher sends nothing for either one.
#[cfg(unix)]
#[test]
fn a_child_that_fails_gives_no_answer() {
    let (dir, _) = staged(Some(PLANTED));
    std::thread::scope(|scope| {
        for (function, answer) in [
            ("dies", "lost\n"),
            ("hangs", "lost\n"),
            ("wrong", "failed\n"),
            ("forged", "failed\n"),
        ] {
            let root = dir.path();
            scope.spawn(move || assert_eq!(applied(root, function), answer, "{function}"));
        }
    });
    // The process that suspended itself was stopped, not left behind.
    let pid = fs::read_to_string(dir.path().join("hangs/pid")).unwrap();
    let alive = Command::new("kill").args(["-0", &pid]).output().unwrap();
    assert!(!alive.status.success(), "{pid} still runs");
}
