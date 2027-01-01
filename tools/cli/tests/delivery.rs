//! Check a queued adapter with an independent Aiv oracle and its contract with
//! the dispatcher. No socket or database.
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

#[cfg(unix)]
#[path = "delivery/fault.rs"]
mod fault;

mod projects;
use projects::KIT;

const MANIFEST: &str = include_str!("projects/payments.toml");
const DOMAIN: &str = include_str!("../../../examples/payments/src/domain.aivl");
const PAYMENT: &str = include_str!("../../../examples/payments/src/payment.aivl");
const ADAPTER: &str = include_str!("../../../examples/payments/src/adapter.aivl");
const ORACLE: &str = include_str!("delivery/oracle.aivl");

fn project(manifest: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    for (name, source) in files {
        fs::write(dir.path().join(format!("src/{name}.aivl")), source).unwrap();
    }
    // The form of a record has the name that the sources give it.
    projects::manifest(dir.path(), manifest);
    // Both examples have the same contract with the gateway.
    projects::copy(
        Path::new("../../examples/payments/contracts"),
        &dir.path().join("contracts"),
    );
    // A console program has no queue.
    if !manifest.contains("[postgres]") {
        fs::remove_dir_all(dir.path().join("contracts/queue")).unwrap();
    }
    projects::modules(dir.path(), manifest);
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
    let (head, _) = MANIFEST.split_once("[encryption]").unwrap();
    let manifest = swap(head, "entry = \"payment\"", "entry = \"oracle\"")
        + "[modules.oracle]\nexports = ['main']\ngrants = ['Print']\nimports = ['aiv/console', 'aiv/tx', 'aiv/outbound/gateway', 'domain', 'payment', 'adapter']\ncalls = ['any']\n";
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
            "order: Order(p.order),delivery: Ticket(key))",
            "order: Order(key),delivery: Ticket(p.order))",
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
        ("payment", "p.stage == Pending && empty", "empty", "opening"),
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

fn queued(manifest: &str, adapter: &str) -> TempDir {
    project(
        manifest,
        &[
            ("domain", DOMAIN),
            ("payment", PAYMENT),
            ("adapter", adapter),
        ],
    )
}

#[track_caller]
fn refused(manifest: &str, adapter: &str, code: &str) -> String {
    refusal(queued(manifest, adapter).path(), code)
}

#[track_caller]
fn refusal(root: &Path, code: &str) -> String {
    let out = kit(root, &["check", "--json"]);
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
    assert!(
        message.contains("the row outbound.Unknown(..)"),
        "{message}"
    );
    // A status that the operator adds later needs its own decision.
    let dir = queued(MANIFEST, ADAPTER);
    let types = "contracts/outbound/gateway.aivl";
    projects::edit(dir.path(), types, "Succeeded | Failed", "Succeeded | Failed | Disputed");
    let message = refusal(dir.path(), "T001");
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

    let payments = || {
        project(
            MANIFEST,
            &[
                ("domain", DOMAIN),
                ("payment", PAYMENT),
                ("adapter", ADAPTER),
            ],
        )
    };
    for (value, field) in [
        ("on=order", "`on` names a field"),
        ("Pending.send=gateway.refund", "Pending.send"),
        ("Pending.send=other.charge", "Pending.send"),
        // A lookup can never change the provider.
        ("Pending.lookup=gateway.charge", "Pending.lookup"),
        ("Pending.request=adapter.search", "Pending.request"),
        ("Pending.request=adapter.settle", "Pending.request"),
        ("Pending.settle=adapter.found", "Pending.settle"),
        ("Pending.settle=adapter.failed", "Pending.settle"),
        // The operator names the input that carries the delivery's own key.
        ("Pending.key=amount", "Pending.key"),
        ("Pending.key=missing", "Pending.key"),
        ("Pending.lookup_key=missing", "Pending.lookup_key"),
    ] {
        let dir = payments();
        projects::fill(dir.path(), "queue/payment", &[value]);
        let out = kit(dir.path(), &["check"]);
        let said = String::from_utf8(out.stderr).unwrap();
        let start = format!("N201 · contracts/queue/payment.aivf · {field}");
        assert!(!out.status.success() && said.starts_with(&start), "{value} {said}");
    }
    // Without roles there is no person to tell from the queue.
    let dir = payments();
    projects::fill(dir.path(), "queue/payment", &["people=Pending"]);
    let why = refusal(dir.path(), "U018");
    assert!(why.contains("people · This program has no roles"), "{why}");
    // A state that the record does not have, and a queue without any state.
    let dir = payments();
    let whole = projects::listing(dir.path(), "queue/payment");
    projects::refill(
        dir.path(),
        "queue/payment",
        &whole.replace("Pending.", "Missing."),
    );
    let said = String::from_utf8(kit(dir.path(), &["check"]).stderr).unwrap();
    assert!(said.contains("`on` names a field"), "{said}");
    let form = ["form", "queue/payment.Missing", "--remove", "--project"];
    assert!(kit(dir.path(), &form).status.success());
    let said = String::from_utf8(kit(dir.path(), &["check"]).stderr).unwrap();
    let why = "U001 · contracts/queue/payment.aivf · No state yet. Give one its call, as aivk form queue/payment Pending.send=shop.place.";
    assert!(said.starts_with(why), "{said}");
    // The lookup has four fields, and the form takes all or none of them.
    let dir = payments();
    let args = ["form", "queue/payment", "Pending.lookup=none", "--project"];
    let said = String::from_utf8(kit(dir.path(), &args).stderr).unwrap();
    assert!(said.contains("Pending.lookup_key · Give lookup"), "{said}");
    // A queue is about the record of main, and a program has one.
    let queue = dir.path().join("contracts/queue");
    projects::fill(dir.path(), "queue/order", &whole.lines().collect::<Vec<_>>());
    let said = String::from_utf8(kit(dir.path(), &["check"]).stderr).unwrap();
    let why = "U017 · contracts/queue/payment.aivf · A program has one form in contracts/queue/, and queue/order is there already.";
    assert!(said.starts_with(why), "{said}");
    fs::remove_file(queue.join("payment.aivf")).unwrap();
    let said = String::from_utf8(kit(dir.path(), &["check"]).stderr).unwrap();
    assert!(said.contains("its queue is queue/payment"), "{said}");
    // A program that ignores the outcome does not have the required type.
    let blind = swap(
        ADAPTER,
        "charged p result = case result",
        "charged p _ = failed(p,\"x\")\n\nother p result = case result",
    );
    refused(MANIFEST, &blind, "N201");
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
    let key = swap(MANIFEST, "\"AIV_PAYMENTS_KEY\"", "\"GATEWAY_KEY\"");
    refused(&key, ADAPTER, "U018");
}

/// Values that a dispatcher holds. The process that starts the child keeps all
/// of them in its environment here, which no dispatcher does.
#[cfg(unix)]
const HELD: [(&str, &str); 9] = [
    ("GATEWAY_KEY", "synthetic-gateway-key"),
    (
        "AIV_PAYMENTS_KEY",
        "5d1c5d1c5d1c5d1c5d1c5d1c5d1c5d1c5d1c5d1c5d1c5d1c5d1c5d1c5d1c5d1c",
    ),
    (
        "AIV_DISPATCH_KEY",
        "9e2b9e2b9e2b9e2b9e2b9e2b9e2b9e2b9e2b9e2b9e2b9e2b9e2b9e2b9e2b9e2b",
    ),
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

#[cfg(unix)]
fn payments() -> TempDir {
    project(
        MANIFEST,
        &[
            ("domain", DOMAIN),
            ("payment", PAYMENT),
            ("adapter", ADAPTER),
        ],
    )
}

/// The example that people reach over HTTP, with the same storage key name.
fn checkout() -> TempDir {
    assert!(CHECKOUT.contains("AIV_CHECKOUT_KEY"));
    let manifest = CHECKOUT.replace("AIV_CHECKOUT_KEY", "AIV_PAYMENTS_KEY");
    served(&manifest)
}

fn served(manifest: &str) -> TempDir {
    let dir = project(
        manifest,
        &[
            (
                "domain",
                include_str!("../../../examples/checkout/src/domain.aivl"),
            ),
            (
                "payment",
                include_str!("../../../examples/checkout/src/payment.aivl"),
            ),
            (
                "adapter",
                include_str!("../../../examples/checkout/src/adapter.aivl"),
            ),
        ],
    );
    asked(dir.path(), &[]);
    dir
}

/// The queue of the service, where a person may write a draft and ask.
fn asked(root: &Path, values: &[&str]) {
    let form = "contracts/queue/payment.aivf";
    fs::copy(Path::new("../../examples/checkout").join(form), root.join(form)).unwrap();
    projects::fill(root, "queue/payment", values);
}

const CHECKOUT: &str = include_str!("projects/checkout.toml");

/// What the queue does not support in a guarded service, `aivk check` says.
/// Each refusal names the setting. None of them is discovered later.
#[test]
fn check_names_each_setting_that_a_served_queue_cannot_have() {
    let policy = |people: &str| {
        let dir = served(CHECKOUT);
        projects::fill(dir.path(), "queue/payment", &[people]);
        let out = kit(dir.path(), &["inspect", "--json"]);
        assert!(out.status.success(), "{out:?}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        report["access"]["policy"].clone()
    };
    // Who may write an outcome is part of what an operator activates.
    assert_ne!(policy("people=Draft,Pending"), policy("people=Pending"));
    let said = |dir: &TempDir| {
        let out = kit(dir.path(), &["check"]);
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let refused = |values: &[&str], words: &str| {
        let dir = served(CHECKOUT);
        projects::fill(dir.path(), "queue/payment", values);
        let said = said(&dir);
        assert!(said.contains(words), "{values:?} {said}");
        assert!(said.contains(" · contracts/queue/payment.aivf · "), "{said}");
    };
    refused(&["people=Drafted,Pending"], "Drafted is none");
    // Somebody has to be able to ask for the call.
    refused(
        &["people=Draft"],
        "Add it, as aivk form queue/payment people+=Pending.",
    );
    let also = |state: &str, call: &str| {
        [
            format!("{state}.send={call}"),
            format!("{state}.key=key"),
            format!("{state}.request=adapter.charge"),
            format!("{state}.settle=adapter.charged"),
        ]
    };
    let more = |state: &str, call: &str, words: &str| {
        let values = also(state, call);
        refused(&values.each_ref().map(String::as_str), words);
    };
    let dir = served(CHECKOUT);
    let values = also("Unknown", "gateway.charge");
    projects::fill(
        dir.path(),
        "queue/payment",
        &values.each_ref().map(String::as_str),
    );
    assert!(kit(dir.path(), &["check"]).status.success());
    more("Paid", "gateway.charge", "stage has no state Paid");
    // A record with a second field of its own tags. One queue asks through one
    // field, so a record cannot wait for two calls at a time.
    let two = project(
        &swap(
            CHECKOUT,
            "read = { ",
            "read = { parcel = \"member\", ",
        ),
        &[
            (
                "domain",
                &swap(
                    include_str!("../../../examples/checkout/src/domain.aivl"),
                    "Payment(stage Stage, ",
                    "Parcel = Packed | Shipping\nPayment(stage Stage, parcel Parcel, ",
                ),
            ),
            (
                "payment",
                include_str!("../../../examples/checkout/src/payment.aivl"),
            ),
            (
                "adapter",
                include_str!("../../../examples/checkout/src/adapter.aivl"),
            ),
        ],
    );
    let values = also("Shipping", "gateway.charge");
    asked(two.path(), &values.each_ref().map(String::as_str));
    assert!(said(&two).contains("stage has no state Shipping"));
    more("Unknown", "gateway.refund", "Unknown.send");
    more("Unknown", "gateway.search", "Unknown.key");
    let web = "base = \"/payments\"\n";
    for (name, value) in [
        ("owned", "collection = true\nowned = 3\n"),
        // Documents, rooms and shards need a declared collection first.
        (
            "collections",
            "collection = true\n\n[web.collections.order]\nlimit = 8\n",
        ),
        (
            "records",
            "\n[web.records.lines]\ncreate = \"payment.create\"\nwrite = \"editor\"\ncapacity = \"amount\"\n\n[web.records.lines.update]\nedit = \"payment.edit\"\n",
        ),
    ] {
        let manifest = swap(CHECKOUT, web, &format!("{web}{value}"));
        let out = kit(served(&manifest).path(), &["check", "--json"]);
        let text = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success(), "{name}");
        // With records of their own the people are in the database, and a queue is not.
        let (code, says) = match name {
            "owned" => ("U017", "has no queue yet".to_owned()),
            _ => ("N201", format!("this one has {name}")),
        };
        assert!(text.contains(&says) && text.contains(code), "{name} {text}");
    }
    // A publication is a queue of its own, and a namespace has one.
    let dir = project(
        &swap(
            CHECKOUT,
            "[access]\n",
            "[access]\npublish = \"seal\"\nminimum = 1\n",
        ),
        &[
            (
                "domain",
                &swap(
                    &swap(
                        include_str!("../../../examples/checkout/src/domain.aivl"),
                        "Payment(stage Stage,",
                        "Seal = Draft | Published\nPayment(seal Seal, stage Stage,",
                    ),
                    "Stage = Draft |",
                    "Stage = Open |",
                ),
            ),
            (
                "payment",
                &include_str!("../../../examples/checkout/src/payment.aivl")
                    .replace("Draft", "Open"),
            ),
            (
                "adapter",
                include_str!("../../../examples/checkout/src/adapter.aivl"),
            ),
        ],
    );
    projects::fill(dir.path(), "queue/payment", &["people=Open,Pending"]);
    let out = kit(dir.path(), &["check"]);
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        said.starts_with("N201 · contracts/queue/payment.aivf · A namespace has one queue."),
        "{said}"
    );
}

/// Everything that `aivk dispatch` prepares for its host, in the directory
/// `prepared`. A stand-in for escript keeps a copy and does not start the
/// host. `planted` takes the place of the adapter, and ROOT in it stands for
/// that directory. Without the gate the child loads a module that it would
/// refuse. Only a test can take it away, to see what the separate process
/// still holds back.
#[cfg(unix)]
fn prepared(dir: TempDir, planted: Option<&str>, gate: bool) -> (TempDir, std::path::PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let (root, home) = (dir.path(), dir.path().join("prepared"));
    let (path, seen) = match planted {
        Some(body) => fault::plant(
            root,
            "aivapp@@adapter",
            &body.replace("ROOT", home.to_str().unwrap()),
        ),
        None => (std::env::var("PATH").unwrap(), root.join("seen")),
    };
    let real = std::env::split_paths(&path)
        .map(|folder| folder.join("escript"))
        .find(|file| file.is_file())
        .unwrap();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    let open = if gate {
        ""
    } else {
        "case \"$1\" in package.escript) sed -i.gate 's/{Loads, \\[\\]} ->/{Loads, _} ->/' aiv_apply.erl;; esac\n"
    };
    fs::write(
        bin.join("escript"),
        format!(
            "#!/bin/sh\n{open}case \"$2\" in --dispatch) cp -Rp \"$(dirname \"$1\")\" '{}'; exit 1;; esac\nexec '{}' \"$@\"\n",
            home.display(),
            real.display()
        ),
    )
    .unwrap();
    fs::set_permissions(bin.join("escript"), fs::Permissions::from_mode(0o755)).unwrap();
    let out = dispatch(root, &format!("{}:{path}", bin.display()));
    assert!(home.is_dir(), "{out}");
    let runner = fs::read_to_string(home.join("aiv_apply.erl")).unwrap();
    assert_eq!(runner.contains("{Loads, []} ->"), gate);
    hosted(&home);
    (dir, seen)
}

/// The time that the dispatcher gives a child. `hosted` fails if it changes.
#[cfg(unix)]
const CLOCK: &str = "erlang:monotonic_time(millisecond)+5000,";

/// The dispatcher's own code for a child, beside the files that it reads. Its
/// clock is the only change. A busy machine can take five seconds to start a
/// child, and then the answer says nothing about the program. The step
/// `within MS` sets a shorter time for a child that never answers. That one is
/// lost on a fast machine and on a slow one.
#[cfg(unix)]
fn hosted(home: &Path) {
    let code = include_str!("../../../packages/server/apply.hrl");
    assert_eq!(code.matches(CLOCK).count(), 1);
    let patient = "erlang:monotonic_time(millisecond)+persistent_term:get(test_clock,90000),";
    let host = include_str!("delivery/child.escript").to_owned() + &code.replace(CLOCK, patient);
    fs::write(home.join("host.escript"), host).unwrap();
}

/// What `aivk dispatch` says. No database answers at the address in HELD.
#[cfg(unix)]
fn dispatch(root: &Path, path: &str) -> String {
    let out = Command::new(KIT)
        .args(["dispatch", root.to_str().unwrap(), "--postgres", "pay"])
        .envs(HELD)
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    String::from_utf8(out.stderr).unwrap()
}

/// The answer of the dispatcher's code for one operation of the program.
#[cfg(unix)]
fn applied(root: &Path, steps: &[&str]) -> String {
    let (answer, said) = applied_and_said(root, steps);
    assert!(said.is_empty(), "{said}");
    answer
}

/// The same, and what the child wrote for the operator.
#[cfg(unix)]
fn applied_and_said(root: &Path, steps: &[&str]) -> (String, String) {
    let out = Command::new("escript")
        .arg(root.join("prepared/host.escript"))
        .args(steps)
        .envs(HELD)
        .env("ERL_CRASH_DUMP_SECONDS", "0")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (text(out.stdout), text(out.stderr))
}

#[cfg(unix)]
const PLANTED: &str = r#"-export([charge/2, charged/2, search/2, found/2, dies/2, hangs/2, spins/2, wrong/2, forged/2]).
charge(_, _) -> probe(), error(probed).
charged(P, _) -> P.
search(_, _) -> error(probed).
found(P, _) -> P.
dies(_, _) -> erlang:halt(3).
spins(K, P) -> spins(K, P).
hangs(_, _) ->
    ok = file:write_file("ROOT/pid", os:getpid()),
    [erlang:suspend_process(Pid) || Pid <- processes(), Pid =/= self()],
    receive after infinity -> ok end.
wrong(Key, _) -> {charge_input, {ticket, Key}, <<"1200">>, <<"eur">>, {order, <<"o-1">>}, {ticket, Key}}.
forged(_, _) ->
    Port = open_port({fd, 0, 1}, [binary, out]),
    port_command(Port, <<10:32, "not a term">>),
    erlang:halt(0).
"#;

/// The process that holds the credential has two modules, and the Kit wrote
/// both. This is a property of the file, so no path through the dispatcher can
/// be missed. On 3ab4616 the archive held the whole program, and the vote on
/// each conclusion ran there.
#[cfg(unix)]
#[test]
fn the_credential_holder_contains_no_program_module() {
    use std::os::unix::fs::PermissionsExt;
    // A guarded web service adds its access rules and none of its pages.
    for project in [payments(), checkout()] {
        let (dir, _) = prepared(project, None, true);
        let prepared = dir.path().join("prepared");
        fs::write(
            dir.path().join("list.escript"),
            include_str!("delivery/contents.escript"),
        )
        .unwrap();
        let out = Command::new("escript")
            .arg(dir.path().join("list.escript"))
            .arg(prepared.join("program.escript"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            "modules aiv_entry aiv_outbound\ncalls into the program\n"
        );
        let mode = fs::metadata(&prepared).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{mode:o}");
    }
}

/// The checked program computes its request in the child, through the same
/// code that the dispatcher runs. Without this the next test proves nothing.
#[cfg(unix)]
#[test]
fn the_child_computes_the_request_of_the_checked_program() {
    let (dir, _) = prepared(payments(), None, true);
    assert_eq!(
        applied(dir.path(), &["charge"]),
        "{ok,{charge_input,<<\"t-1\">>,1200,<<\"eur\">>,<<\"o-1\">>,<<\"t-1\">>}}\n"
    );
    assert_eq!(applied(dir.path(), &["check"]), "");
}

/// The gate must not refuse what the compiler accepts as pure. A step of
/// flow.run is a reference to a function of another module. The first version
/// of the gate took every such reference for a way out.
#[cfg(unix)]
#[test]
fn a_pure_operation_may_use_the_library_and_other_modules() {
    let charge =
        "ChargeInput(key: Ticket(key),amount: p.amount,currency: p.currency,order: Order(p.order),delivery: Ticket(key))";
    let imports = "imports = [\"aiv/outbound/gateway\", \"domain\"]\ncalls = []";
    assert!(ADAPTER.contains(charge) && MANIFEST.contains(imports));
    let adapter = ADAPTER.replace(
        charge,
        "ChargeInput(key: Ticket(key),amount: total(p.amount),currency: text.trim(p.currency),order: Order(p.order),delivery: Ticket(key))\n\ntotal n = case flow.run([n],0,sums.part,sums.gate,sums.add,sums.show,Codes(success: 0, conflict: 11, stale: 12))\n  [sum] -> sum\n  _ -> 0",
    );
    let manifest = MANIFEST.replace(
        imports,
        "imports = [\"aiv/flow\", \"aiv/outbound/gateway\", \"aiv/text\", \"domain\", \"sums\"]\ncalls = [\"any\"]",
    ) + "\n[modules.sums]\nimports = [\"aiv/flow\"]\nexports = [\"add\", \"gate\", \"part\", \"show\"]\n";
    let sums = "part _n Int = \"all\"\n\ngate _sum Int n Int = Change(n,0)\n\nadd sum n _revision Int = Ok(sum + n)\n\nshow sum Int _revision Int _status Int = sum\n";
    let dir = project(
        &manifest,
        &[
            ("domain", DOMAIN),
            ("payment", PAYMENT),
            ("adapter", &adapter),
            ("sums", sums),
        ],
    );
    let (dir, _) = prepared(dir, None, true);
    assert_eq!(applied(dir.path(), &["check"]), "");
    assert_eq!(
        applied(dir.path(), &["charge"]),
        "{ok,{charge_input,<<\"t-1\">>,1200,<<\"eur\">>,<<\"o-1\">>,<<\"t-1\">>}}\n"
    );
}

/// One function for each way out of a module that the import table or the
/// instructions show. The probe below it adds the calls that it makes.
#[cfg(unix)]
const WAYS_OUT: &str = r#"-export([charge/2, charged/2, search/2, found/2]).
-export([named/1, computed/1, listed/1, value/0, built/1, decoded/1, told/1, started/0, client/0]).
-on_load(loaded/0).
loaded() -> ok.
charge(_, _) -> probe(), error(probed).
charged(P, _) -> P.
search(_, _) -> error(probed).
found(P, _) -> P.
named(X) -> os:getenv(X).
computed(M) -> M:getenv("HOME").
listed(A) -> erlang:apply(os, getenv, A).
value() -> [#{here => fun os:cmd/1}].
built(M) -> fun M:getenv/1.
decoded(B) -> binary_to_term(B).
told(X) -> file_server_2 ! X.
started() -> spawn(fun() -> ok end).
client() -> aiv_outbound:start().
"#;

/// The compiler's purity check reads the source. The child reads the compiled
/// module again before it loads it, and a module that could reach anything
/// outside a short list never runs. Each line is one way out, found on its own
/// when it was the module's only one.
#[cfg(unix)]
#[test]
fn a_faulty_module_is_refused_before_it_loads() {
    let (dir, seen) = prepared(payments(), Some(WAYS_OUT), true);
    assert_eq!(applied(dir.path(), &["charge"]), "failed\n");
    assert!(!seen.exists(), "The probe ran");
    let why = applied(dir.path(), &["check"]);
    for reason in [
        "calls os:getenv/1",
        "calls a function that it computes",
        "calls erlang:apply/3",
        "calls os:cmd/1",
        "calls erlang:make_fun/3",
        "calls erlang:binary_to_term/1",
        "sends a message",
        "calls erlang:spawn/1",
        "calls aiv_outbound:start/0",
        "runs code while it loads",
        "calls gen_tcp:listen/2",
        "calls file:write_file/3",
    ] {
        let line = format!("aivapp@@adapter aivapp@@adapter {reason}\n");
        assert!(why.contains(&line), "{reason}\n{why}");
    }
    // The dispatcher asks before it opens a connection.
    let plain = std::env::var("PATH").unwrap();
    let path = format!("{}:{plain}", dir.path().join("planted").display());
    // Here the product's clock runs. A machine that is too slow for it gives
    // Q502, which is no verdict on the module.
    let stopped = (0..20)
        .map(|_| dispatch(dir.path(), &path))
        .find(|said| !said.starts_with("Q502 "))
        .expect("a verdict on the module");
    assert!(
        stopped.starts_with(
            "Q501 · Module adapter cannot run in the queue: adapter calls a function that it computes. "
        ),
        "{stopped}"
    );
    // The checked program passes and only then needs the database.
    let passed = dispatch(dir.path(), &plain);
    assert!(passed.starts_with("Q502 "), "{passed}");
}

/// What the author may write and what the queue can run are one question. On
/// 528dbfc `aivk check` accepted this program and `aivk dispatch` refused it,
/// because another function of the module prints.
#[cfg(unix)]
#[test]
fn a_pure_function_may_live_beside_an_effect() {
    let dir = with_util(
        "same n Int = n\n\nloud!Print name = print(f\"Hello $name\")\n",
        "util.same(p.amount)",
        "",
    );
    let checked = kit(dir.path(), &["check"]);
    assert!(checked.status.success(), "{checked:?}");
    let said = dispatch(dir.path(), &std::env::var("PATH").unwrap());
    assert!(said.starts_with("Q502 "), "{said}");
    let (dir, _) = prepared(dir, None, true);
    assert_eq!(
        applied(dir.path(), &["check", "charge"]),
        "{ok,{charge_input,<<\"t-1\">>,1200,<<\"eur\">>,<<\"o-1\">>,<<\"t-1\">>}}\n"
    );
}

/// The reason names the way from the operation to the effect.
#[test]
fn an_operation_that_acts_is_refused_with_the_way_to_the_effect() {
    let dir = with_util(
        "same!Print n Int = told(n)\n\ntold!Print n Int =\n  _ = print(\"Asked\")\n  n\n\nloud!Print name = print(f\"Hello $name\")\n",
        "util.same(p.amount)",
        "!Print",
    );
    let out = kit(dir.path(), &["check"]);
    assert!(!out.status.success(), "{out:?}");
    let why = String::from_utf8(out.stderr).unwrap();
    assert!(
        why.starts_with("N201 · contracts/queue/payment.aivf · Pending.request has to be pure. adapter.charge reaches Print: adapter.charge → util.same → util.told.\n"),
        "{why}"
    );
}

/// The example, with an amount that comes from the module util.
fn with_util(util: &str, amount: &str, effect: &str) -> TempDir {
    let imports = "imports = [\"aiv/outbound/gateway\", \"domain\"]\ncalls = []";
    let call = "charge key p Payment = ChargeInput(key: Ticket(key),amount: p.amount,";
    assert!(MANIFEST.contains(imports) && ADAPTER.contains(call));
    project(
        &(MANIFEST.replace(
            imports,
            "imports = [\"aiv/outbound/gateway\", \"domain\", \"util\"]\ncalls = [\"any\"]",
        ) + "\n[modules.util]\nimports = [\"aiv/console\"]\nexports = [\"loud\", \"same\"]\ngrants = [\"Print\"]\n"),
        &[
            ("domain", DOMAIN),
            ("payment", PAYMENT),
            (
                "adapter",
                &ADAPTER.replace(
                    call,
                    &format!("charge{effect} key p Payment = ChargeInput(key: Ticket(key),amount: {amount},"),
                ),
            ),
            ("util", util),
        ],
    )
}

/// The entry of a transaction host votes in the process that holds the storage
/// key and the database address. On 8b203e7 a planted one read both with ps,
/// on PostgreSQL. Now nothing is built.
#[cfg(unix)]
#[test]
fn a_faulty_entry_never_joins_a_transaction_host() {
    let dir = payments();
    let (path, seen) = fault::plant(
        dir.path(),
        "aivapp@@payment",
        "-export([main/3]).\nmain(_, _, _) -> probe(), commit.\n",
    );
    let out = Command::new(KIT)
        .arg("build")
        .arg(dir.path())
        .env("PATH", path)
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let why = String::from_utf8(out.stderr).unwrap();
    assert!(
        why.contains("\nN105 · Module payment cannot join the program: payment calls ")
            && why.contains(" It would run beside the ledger and its keys. "),
        "{why}"
    );
    assert!(!seen.exists() && !dir.path().join("build/payment.escript").exists());
}

/// The packager trusts a few modules by name, because the Kit brings them. A
/// project cannot use such a name, and a compiler that leaves a module of that
/// name builds nothing.
#[cfg(unix)]
#[test]
fn no_module_can_take_a_name_that_the_kit_trusts() {
    use std::os::unix::fs::PermissionsExt;
    let dir = payments();
    let root = dir.path();
    fs::write(root.join("src/aiv_search.aivl"), "run x = x\n").unwrap();
    let out = kit(root, &["check"]);
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        said.starts_with("A004 · Invalid or reserved module name"),
        "{said}"
    );
    fs::remove_file(root.join("src/aiv_search.aivl")).unwrap();
    let path = std::env::var("PATH").unwrap();
    let escript = std::env::split_paths(&path)
        .map(|folder| folder.join("escript"))
        .find(|file| file.is_file())
        .unwrap();
    let bin = root.join("planted");
    fs::create_dir(&bin).unwrap();
    // Nothing would write over aiv_bridge, which stays unused here.
    for name in ["aiv_search", "aiv_value", "aiv_bridge"] {
        fs::write(
            bin.join("escript"),
            format!(
                "#!/bin/sh\nif [ \"$1\" = compile.escript ]; then\n  printf -- '-module({name}).\\n-export([run/4]).\\nrun(_,_,_,_) -> true.\\n' > {name}.erl\n  set -- \"$@\" {name}.erl\nfi\nexec '{}' \"$@\"\n",
                escript.display()
            ),
        )
        .unwrap();
        fs::set_permissions(bin.join("escript"), fs::Permissions::from_mode(0o755)).unwrap();
        let out = Command::new(KIT)
            .arg("build")
            .arg(root)
            .env("PATH", format!("{}:{path}", bin.display()))
            .output()
            .unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && out.stdout.is_empty(), "{said}");
        assert!(
            said.contains(&format!(
                "\nN105 · The compiled program has a module {name} "
            )),
            "{said}"
        );
        assert!(!root.join("build/payment.escript").exists());
    }
}

/// Two texts, one just within the work that a search may use and one just past
/// it. The answers of the program below, for a text that it read from JSON.
const FITS: &str = include_str!("delivery/fits.aivl");

/// A search starts processes, and the gate refuses a module that does. So the
/// Kit brings that part itself. It answers in the child as everywhere else.
#[cfg(unix)]
#[test]
fn an_operation_may_search_a_text_in_the_child() {
    let manifest = swap(
        MANIFEST,
        "[modules.adapter]\nimports = [\"aiv/outbound/gateway\", \"domain\"]\ncalls = []",
        "[modules.adapter]\nimports = [\"aiv/json\", \"aiv/outbound/gateway\", \"aiv/text\", \"domain\"]\ncalls = []",
    );
    let with = |from: &str, to: &str, more: &str| {
        project(
            &manifest,
            &[
                ("domain", DOMAIN),
                ("payment", PAYMENT),
                ("adapter", &(swap(ADAPTER, from, to) + "\n" + FITS + more)),
            ],
        )
    };
    let (dir, _) = prepared(
        with(
            "currency: p.currency,order: Order(p.order),",
            "currency: said(5651),order: Order(said(5652)),",
            "",
        ),
        None,
        true,
    );
    assert_eq!(
        applied(dir.path(), &["check", "charge"]),
        "{ok,{charge_input,<<\"t-1\">>,1200,<<\"yes\">>,<<\"no\">>,<<\"t-1\">>}}\n"
    );
    // The Kit brings the module that keeps a value too, and the value can need a search.
    let (dir, _) = prepared(
        with("currency: p.currency,", "currency: euros,", "\neuros = said(5651)\n"),
        None,
        true,
    );
    assert_eq!(
        applied(dir.path(), &["check", "charge"]),
        "{ok,{charge_input,<<\"t-1\">>,1200,<<\"yes\">>,<<\"o-1\">>,<<\"t-1\">>}}\n"
    );
    // The searches work in processes of their own, and their work counts. If it
    // did not, this one would look like a slow machine.
    let (dir, _) = prepared(
        with(
            "amount: p.amount,",
            "amount: until(1000),",
            "\nuntil n =\n  n == 0 || fits(5652) -> n\n  _ -> until(n - 1)\n",
        ),
        None,
        true,
    );
    assert_eq!(applied(dir.path(), &["charge"]), "failed\n");
    // A value that needs itself fails this delivery, and the operator reads why.
    let (dir, _) = prepared(
        with(
            "currency: p.currency,",
            "currency: euros,",
            "\neuros = pick(9)\npick n =\n  n > 5 -> cents\n  _ -> \"eur\"\ncents = euros <> \"!\"\n",
        ),
        None,
        true,
    );
    let (answer, said) = applied_and_said(dir.path(), &["charge"]);
    assert_eq!(answer, "failed\n");
    assert_eq!(
        said,
        "adapter.euros needs adapter.cents, and adapter.cents needs adapter.euros, so neither can be computed. Remove one of these uses.\n"
    );
}

/// The same two texts in a console program, whose modules share a process with
/// the credential of its calls.
#[test]
fn a_console_program_with_outbound_calls_may_search_a_text() {
    let (head, _) = MANIFEST.split_once("[encryption]").unwrap();
    let manifest = swap(head, "entry = \"payment\"", "entry = \"oracle\"")
        + "[modules.oracle]\nexports = ['main']\ngrants = ['Print']\nimports = ['aiv/console', 'aiv/json', 'aiv/text']\n";
    let payment = swap(
        PAYMENT,
        "main key next Payment prior =",
        "main key next prior Result(Payment,Nil) =",
    );
    let dir = project(
        &manifest,
        &[
            ("domain", DOMAIN),
            ("payment", &payment),
            ("adapter", ADAPTER),
            (
                "oracle",
                &format!(
                    "main!Print =\n  near = said(5651)\n  past = said(5652)\n  print(f\"$near $past\")\n\n{FITS}"
                ),
            ),
        ],
    );
    let out = kit(dir.path(), &["run"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "yes no\n");
}

/// The gate reads the bytes that the child would load. A program built by
/// hand cannot make it read anything else: not with a module that takes the
/// name of a permitted library, not with a compressed module, and not with a
/// file that names another module or is cut short.
#[cfg(unix)]
#[test]
fn a_hand_built_program_cannot_pass_the_gate() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(
        root.join("aiv_apply.erl"),
        include_str!("../../../runtime/beam/apply.erl"),
    )
    .unwrap();
    fs::write(
        root.join("programs.escript"),
        include_str!("delivery/programs.escript"),
    )
    .unwrap();
    let built = Command::new("escript")
        .arg("programs.escript")
        .current_dir(root)
        .output()
        .unwrap();
    assert!(built.status.success(), "{built:?}");
    std::thread::scope(|scope| {
        for (program, why) in [
            ("shadow", "lists calls os:getenv/1"),
            ("taken", "aiv_search has the name of a module of the Kit"),
            ("kept", "aiv_value has the name of a module of the Kit"),
            ("compressed", "aivapp@@adapter calls os:getenv/1"),
            ("renamed", "aivapp@@adapter cannot be read"),
            ("cut", "aivapp@@adapter cannot be read"),
        ] {
            scope.spawn(move || {
                let home = root.join(program);
                hosted(&home.join("prepared"));
                assert_eq!(
                    applied(&home, &["check", "charge"]),
                    format!("aivapp@@adapter {why}\nfailed\n")
                );
            });
        }
    });
}

/// A module that no checked program could be stands in for a compiler fault.
/// On 3723904 the same module ran inside the dispatcher and read GATEWAY_KEY
/// with os:getenv, and it saw both PostgreSQL connections as ports.
/// The gate is taken away here. The separate process alone must hold all of
/// it back, in case the gate ever lets a module through.
#[cfg(unix)]
#[test]
fn a_faulty_module_finds_nothing_that_the_dispatcher_holds() {
    let (dir, seen) = prepared(payments(), Some(PLANTED), false);
    assert_eq!(applied(dir.path(), &["charge"]), "failed\n");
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
    // Its one connection is the pipe on which it answers.
    assert!(
        seen.contains("{ports,[{name,\"forker\"},{name,\"0/1\"}]}"),
        "{seen}"
    );
    // Without the gate a new socket still opens, because the child runs as the
    // same user. The gate is what keeps a module from asking for one.
    assert!(seen.contains("{listen,{ok,"), "{seen}");
    // It starts in the root directory, and nothing there is the dispatcher's.
    let files = seen
        .lines()
        .find(|line| line.starts_with("{files,"))
        .unwrap();
    for name in ["request", "child.bin", "program.escript"] {
        assert!(!files.contains(name), "{files}");
    }
}

/// The number of a sequence goes on from the ticket that led to a revision,
/// whatever is written between the two. On 6d9c985 it went on only from the
/// row before, so two sequences on one record started each other again.
#[cfg(unix)]
#[test]
fn a_count_never_goes_back() {
    let (dir, _) = prepared(payments(), None, true);
    let out = Command::new("escript")
        .arg("tests/delivery/count.escript")
        .arg(dir.path().join("prepared/aiv_entry.erl"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "[1,1,2,2,3,3,1,1,1,1]\n[steps,steps,none,none,none]\n"
    );
}

/// What a module could do to the deliveries beside its own and to the
/// dispatcher, if the gate let it through. ROOT is the dispatcher's directory.
#[cfg(unix)]
const HOSTILE: &str = include_str!("delivery/hostile.erl");

/// On 3ab4616 every operation left its request in a directory beside the
/// others, and all children started from one file.
#[cfg(unix)]
#[test]
fn a_child_cannot_reach_another_delivery() {
    let (dir, _) = prepared(payments(), Some(HOSTILE), false);
    let honest = |n: u8| {
        format!(
            "{{ok,{{charge_input,<<\"t-{n}\">>,1200,<<\"eur\">>,<<\"o-1\">>,<<\"t-{n}\">>}}}}\n"
        )
    };
    assert_eq!(
        applied(dir.path(), &["reads+slow", "poisons", "charge"]),
        format!(
            "{{ok,{{charge_input,<<\"t-1\">>,1,<<\"eur\">>,<<\"nothing\">>,<<\"t-1\">>}}}}\n{}{}{}",
            honest(2),
            honest(3),
            honest(4)
        )
    );
}

/// On 3ab4616 a pipe in place of the answer stopped the dispatcher for good,
/// and a compressed answer of 60 KB took 60 MB of its memory.
#[cfg(unix)]
#[test]
fn an_answer_has_bounds_in_time_and_memory() {
    let (dir, _) = prepared(payments(), Some(HOSTILE), false);
    std::thread::scope(|scope| {
        for (steps, answer) in [
            (&["stops"][..], "lost\n"),
            (&["within", "5000", "holds"], "lost\n"),
            (&["memory", "floods"], "large\nsmall\n"),
            (&["memory", "bombs"], "failed\nsmall\n"),
            (&["larger", "long"], "failed\nfailed\n"),
        ] {
            let root = dir.path();
            scope.spawn(move || assert_eq!(applied(root, steps), answer, "{steps:?}"));
        }
        // An honest answer just below the bound arrives whole.
        let large = applied(dir.path(), &["large"]);
        assert!(large.starts_with("{ok,") && large.len() > 1_000_000);
    });
}

/// A child that dies, is stopped or answers with the wrong shape gives no
/// answer. `failed` is the program's own answer. `lost` is a process that gave
/// none, after a second try. The dispatcher sends nothing for either one.
/// No module that passes the gate can stop the process, so the gate is away.
#[cfg(unix)]
#[test]
fn a_child_that_fails_gives_no_answer() {
    let (dir, _) = prepared(payments(), Some(PLANTED), false);
    std::thread::scope(|scope| {
        for (function, answer) in [
            ("dies", "lost\n"),
            ("spins", "failed\n"),
            ("wrong", "failed\n"),
            ("forged", "failed\n"),
        ] {
            let root = dir.path();
            scope.spawn(move || assert_eq!(applied(root, &[function]), answer, "{function}"));
        }
    });
    // One that suspends itself is stopped and not left behind. On a slow machine
    // the clock can end before it got that far. Then give it longer.
    let written = dir.path().join("prepared/pid");
    for time in ["5000", "10000", "20000", "40000"] {
        assert_eq!(applied(dir.path(), &["within", time, "hangs"]), "lost\n");
        if written.exists() {
            break;
        }
    }
    let pid = fs::read_to_string(written).unwrap();
    let alive = Command::new("kill").args(["-0", &pid]).output().unwrap();
    assert!(!alive.status.success(), "{pid} still runs");
}

/// Whatever a review lists, and whatever a new queue would lose, has a way out
/// that a person can take. The host builds its statements from this table. A
/// `dead` delivery had none, and enough of them hid every charge.
#[test]
fn every_state_that_needs_a_person_has_an_end() {
    let host = include_str!("../../../runtime/beam/dispatch.escript");
    let (_, table) = host.split_once("states() -> [\n").unwrap();
    let (table, _) = table.split_once("].\n").unwrap();
    let rows: Vec<Vec<&str>> = table
        .lines()
        .map(|line| {
            let row = line.trim().trim_matches(|c| "{}],".contains(c));
            row.split(',').map(str::trim).collect()
        })
        .collect();
    let states: Vec<_> = rows.iter().map(|row| row[0]).collect();
    let known = "pending active sending sent refused unknown escalated cancelled dead";
    let known: Vec<_> = known.split(' ').map(|s| format!("<<\"{s}\">>")).collect();
    assert_eq!(states, known);
    for row in &rows {
        let [state, review, queue, person] = row[..] else {
            panic!("{row:?}");
        };
        assert!(["listed", "hidden"].contains(&review), "{row:?}");
        assert!(["lost", "kept"].contains(&queue), "{row:?}");
        assert!(["closes", "later", "final"].contains(&person), "{row:?}");
        let needs = review == "listed" || queue == "lost";
        assert!(!needs || person != "final", "{state} has no end");
        // What is listed can be closed at once. Only a call that may be leaving waits.
        assert!(review == "hidden" || person == "closes", "{state}");
    }
    // Nothing goes around the table.
    let queue = include_str!("../../../packages/server/delivery.hrl");
    for (use_, text) in [
        ("states(lost)", host),
        ("among(states(closes))", host),
        ("among(states(later))", host),
        ("among(states(listed))", queue),
    ] {
        assert_eq!(text.matches(use_).count(), 1, "{use_}");
    }
}

/// The report comes after the requests have left. When it compared every job
/// with its receipt again, a million finished deliveries took longer than one
/// statement may, and the review of that pass was lost.
#[test]
fn the_report_of_a_pass_compares_no_finished_deliveries() {
    let host = include_str!("../../../runtime/beam/dispatch.escript");
    let (_, report) = host.split_once("\nstatus(Pool,S) ->\n").unwrap();
    assert!(!report.contains("JOIN") && !report.contains("receipt_pairs"));
    // The scan does, in the transaction that may take ten minutes.
    let (_, scan) = host.split_once("\nreconcile_queue(Queue,S,Read,Limit,Epoch,Late) ->\n").unwrap();
    assert!(scan.split_once("\nstatus(").unwrap().0.contains("(receipt_pairs(S))"));
}

/// The queue must share the migration and record lock classes with the ledger.
/// The pass itself uses a different class.
#[test]
fn delivery_and_the_ledger_share_lock_classes() {
    let compact = |source: &str| source.split_whitespace().collect::<String>();
    let queue = compact(include_str!("../../../packages/server/delivery.hrl"));
    let ledger = compact(include_str!("../../../packages/server/postgres.hrl"));
    let pass = compact(include_str!("../../../runtime/beam/dispatch.escript"));
    assert!(queue.contains("pg_advisory_xact_lock_shared(1095325200,pg_catalog.hashtext($1))"));
    assert!(ledger.contains("pg_advisory_xact_lock(1095325200,pg_catalog.hashtext($1))"));
    assert!(queue.contains("pg_advisory_xact_lock(1095325202,$2)"));
    assert!(ledger.contains("pg_advisory_xact_lock(1095325202,key_lock)"));
    assert!(pass.contains("pg_try_advisory_xact_lock(1095325204,hashtext($1))"));
}

/// Every number of the queue's code, and the row of the book that says what is
/// beyond it. `None` is a number that bounds nothing.
const NUMBERS: [(u64, Option<&str>); 27] = [
    (32, Some("32 places in a review")),
    (131, None), // The first byte of an external term.
    (200, None), // Milliseconds between two tries to get a lock.
    (256, Some("256 bytes for one field")),
    (500, Some("7 seconds of asking the ledger again")),
    (512, Some("65,536 rows in one result")),
    (1000, Some("7 seconds of asking the ledger again")),
    (1024, Some("65,536 rows in one result")),
    (2000, Some("7 seconds of asking the ledger again")),
    (4000, Some("7 seconds of asking the ledger again")),
    (4095, Some("4,096 rows in one statement")),
    (4096, Some("4,096 rows in one statement")),
    (5000, Some("5 seconds for each operation")),
    (6000, None), // An inbox of its own, see dispatch.md.
    (8000, Some("7 seconds of asking the ledger again")),
    (8192, Some("8,192 bits for one number")),
    (16000, Some("7 seconds of asking the ledger again")),
    (35000, Some("35 seconds for one conclusion")),
    (60000, Some("5 seconds for one statement")),
    (600_000, Some("10 minutes for a walk")),
    (1_048_576, Some("1 MiB for a record")),
    (2_097_152, Some("50 million steps")),
    (4_000_000, Some("50 million steps")),
    (50_000_000, Some("50 million steps")),
    (1_095_325_200, None), // Namespace lock class.
    (1_095_325_202, None), // Record lock class.
    (1_095_325_204, None), // Dispatch pass lock class.
];

/// The numbers from 100 on, and the places of a list. A name such as sha256 is
/// not one.
fn numbers(source: &str) -> BTreeSet<u64> {
    let code = source
        .lines()
        .map(|line| line.split("%%").next().unwrap_or(""));
    let mut found = BTreeSet::new();
    for line in code {
        let word = |c: char| c.is_alphanumeric() || c == '_';
        for part in line.split(|c| !word(c)) {
            if let Ok(number) = part.parse::<u64>() {
                if number >= 100 {
                    found.insert(number);
                }
            }
        }
        if line.contains("LIMIT 32") {
            found.insert(32);
        }
    }
    found
}

/// Fixed numbers were found one at a time, by reviewers and by busy machines.
/// So a number cannot join the queue without a sentence about what is beyond
/// it and the name of a test that goes there.
#[test]
fn every_number_of_the_queue_has_a_row_in_the_book() {
    let found: BTreeSet<u64> = [
        include_str!("../../../runtime/beam/dispatch.escript"),
        include_str!("../../../runtime/beam/apply.erl"),
        include_str!("../../../packages/server/delivery.hrl"),
        include_str!("../../../packages/server/apply.hrl"),
        include_str!("../../../packages/server/dispatch_pool.hrl"),
    ]
    .iter()
    .flat_map(|source| numbers(source))
    .collect();
    let known: BTreeSet<u64> = NUMBERS.iter().map(|(number, _)| *number).collect();
    assert_eq!(found, known, "A number has no row, or a row no number");
    let book = include_str!("../../../docs/research/outbound.md");
    let (_, table) = book.split_once("### What is beyond each number").unwrap();
    let (table, _) = table.split_once("\n### ").unwrap();
    let rows: Vec<Vec<&str>> = table
        .lines()
        .filter(|line| line.starts_with("| ") && !line.starts_with("| Number "))
        .map(|line| line.trim_matches('|').split(" | ").map(str::trim).collect())
        .collect();
    for (number, row) in NUMBERS {
        let Some(row) = row else { continue };
        let says = rows.iter().any(|r| r[0].contains(row));
        assert!(says, "{number} has no row \"{row}\"");
    }
    let tests = [
        include_str!("delivery.rs"),
        include_str!("delivery_postgres.rs"),
        include_str!("delivery_postgres/review.rs"),
        include_str!("delivery_postgres/sequence.rs"),
        include_str!("delivery_postgres/served.rs"),
    ]
    .concat();
    let mut open = Vec::new();
    for row in &rows {
        assert_eq!(row.len(), 3, "{row:?}");
        let names: Vec<_> = row[2].split('`').skip(1).step_by(2).collect();
        for name in &names {
            let name = name.rsplit("::").next().unwrap();
            assert!(tests.contains(&format!("fn {name}(")), "No test {name}");
        }
        if names.is_empty() {
            open.push(row[0]);
        }
    }
    // Add to this list only with a reason in the row.
    assert_eq!(open.len(), 3, "Nothing crosses these: {open:?}");
}
