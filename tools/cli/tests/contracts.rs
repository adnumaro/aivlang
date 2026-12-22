//! Contract files. The Kit writes a form from its definition and refuses a
//! hole or any change to it. A shape declares the provider's data. A recording
//! shows each statement about the provider, or the contract claims it and the
//! seal lists the claim. A seal holds what an operator approved. No socket
//! is opened. `outbound_tls` and `delivery_postgres` run the live outcomes from
//! the same kinds of file.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const FORM: &str = "contracts/outbound/gateway.form";
const CHARGE: &str = "contracts/outbound/call/gateway.charge.form";
const SEARCH: &str = "contracts/outbound/call/gateway.search.form";
const SHAPE: &str = "contracts/outbound/gateway.shape";
const SEAL: &str = "contracts/outbound/gateway.seal";
const SAMPLES: &str = "samples/gateway.toml";

macro_rules! files {
    ($($file:literal from $source:literal),*) => {
        [$(($file, include_str!($source))),*]
    };
}
/// The gateway example before anybody recorded its provider.
const FILES: [(&str, &str); 10] = files![
    "aiv.toml" from "../../../examples/gateway/aiv.toml",
    "src/payment.aivl" from "../../../examples/gateway/src/payment.aivl",
    "src/domain.aivl" from "../../../examples/gateway/src/domain.aivl",
    "src/adapter.aivl" from "../../../examples/gateway/src/adapter.aivl",
    "samples/gateway.toml" from "contracts/gateway.toml",
    "contracts/outbound/gateway.form" from "contracts/outbound/gateway.form",
    "contracts/outbound/call/gateway.charge.form" from "contracts/outbound/call/gateway.charge.form",
    "contracts/outbound/call/gateway.search.form" from "contracts/outbound/call/gateway.search.form",
    "contracts/outbound/gateway.shape" from "contracts/outbound/gateway.shape",
    "contracts/outbound/gateway.seal" from "contracts/outbound/gateway.seal"
];

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    for name in ["src", "samples", "contracts/outbound/call"] {
        fs::create_dir_all(dir.path().join(name)).unwrap();
    }
    for (file, text) in FILES {
        fs::write(dir.path().join(file), text).unwrap();
    }
    dir
}

#[track_caller]
fn edit(root: &Path, file: &str, from: &str, to: &str) {
    let text = fs::read_to_string(root.join(file)).unwrap();
    let changed = text.replacen(from, to, 1);
    assert_ne!(changed, text, "{from}");
    fs::write(root.join(file), changed).unwrap();
}

fn kit(args: &[&str], root: &Path) -> Output {
    Command::new(KIT).args(args).arg(root).output().unwrap()
}

/// What a command that sends says where keys are trusted. The author's own
/// check only advises, so U006 and U007 are refusals of the queue.
#[track_caller]
fn withheld(root: &Path, code: &str) -> Value {
    let (ok, checked) = environment(root, &["check"], None);
    // Nobody holds this key. A seal that differs is refused before signatures.
    let dir = tempdir().unwrap();
    let trust = dir.path().join("trust");
    let key = "0".repeat(64);
    fs::write(&trust, format!("project payments\napprover alice {key}\n")).unwrap();
    let (sent, said) = environment(root, &SEND, trust.to_str());
    let message = said.strip_prefix(&format!("{code} · "));
    let message = message.unwrap_or_else(|| panic!("expected {code}: {said}"));
    assert!(
        !sent && ok && checked.contains("Advisory · gateway"),
        "{checked}"
    );
    let mut words = message.lines().next().unwrap().split(" · ");
    let file = words.next().unwrap();
    let mut field = words.next().unwrap();
    let line = field
        .strip_prefix("line ")
        .map(|n| n.parse::<usize>().unwrap());
    if line.is_some() {
        field = words.next().unwrap();
    }
    json!({"code":code,"message":message.trim_end(),"details":{"file":file,"line":line,"field":field}})
}

#[track_caller]
fn issue(root: &Path, code: &str) -> Value {
    if matches!(code, "U006" | "U007") {
        return withheld(root, code);
    }
    let out = kit(&["check", "--json"], root);
    assert!(!out.status.success(), "expected {code}: {out:?}");
    let issue: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(issue["code"], code, "{issue}");
    issue
}

#[track_caller]
fn said(root: &Path, code: &str) -> String {
    issue(root, code)["message"].as_str().unwrap().into()
}

#[track_caller]
fn seal(root: &Path) -> String {
    let out = kit(&["contract", "seal", "gateway"], root);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[track_caller]
fn fill(root: &Path) -> String {
    let out = kit(&["contract", "fill", "gateway"], root);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// A refusal names the file, the line and the field, in its text and as data.
#[track_caller]
fn placed(root: &Path, code: &str, file: &str, line: usize, field: &str) -> String {
    let issue = issue(root, code);
    let message = issue["message"].as_str().unwrap();
    let start = format!("{file} · line {line} · {field} · ");
    assert!(message.starts_with(&start), "{message}");
    let details = &issue["details"];
    assert_eq!(
        (&details["file"], &details["line"], &details["field"]),
        (&json!(file), &json!(line), &json!(field))
    );
    message.into()
}

#[track_caller]
fn refused(file: &str, from: &str, to: &str, code: &str, line: usize, field: &str) -> String {
    let dir = project();
    edit(dir.path(), file, from, to);
    placed(dir.path(), code, file, line, field)
}

/// The part of a form that the Kit owns.
fn fixed(text: &str) -> Vec<&str> {
    text.lines()
        .map(|line| line.split_once(": ").map_or(line, |(name, _)| name))
        .collect()
}

#[test]
fn the_kit_writes_forms_that_do_not_build_until_they_are_filled() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("shop");
    assert!(kit(&["new"], &root).status.success());
    let create = |kind: &str, name: &str| kit(&["contract", kind, name], &root);
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap();
    // A call belongs to a destination.
    let early = create("call", "gateway.charge");
    assert!(String::from_utf8_lossy(&early.stderr).starts_with("U000"));
    for (kind, name) in [
        ("outbound", "gateway"),
        ("call", "gateway.charge"),
        ("call", "gateway.search"),
    ] {
        let out = create(kind, name);
        assert!(out.status.success(), "{out:?}");
    }
    // Every field of the filled example is there.
    for (file, filled) in FILES.iter().filter(|(file, _)| file.ends_with(".form")) {
        assert_eq!(fixed(&read(file)), fixed(filled), "{file}");
    }
    // Whatever grants or withholds authority is a hole, and only a hole says
    // what it takes.
    let count = |file: &str, text: &str| read(file).lines().filter(|l| l.contains(text)).count();
    assert_eq!((count(FORM, ": ? "), count(FORM, " (sealed)")), (9, 8));
    assert_eq!((count(CHARGE, ": ? "), count(CHARGE, " (sealed)")), (5, 2));
    assert!(read(FORM).contains("\nsecret_env: ? TOKEN_ENV_NAME | none (sealed)\n"));
    assert!(read(FORM).contains("\nkeep: none\n"));
    // What depends on another field says so before anybody fills it.
    assert!(read(FORM).ends_with("error: ? Record | none (a Record if any call lists refuse)\n"));
    assert!(read(CHARGE).ends_with(" | none (needs error in the outbound form)\n"));
    // The application already names the inputs of a call. The Kit fills that in.
    assert!(read(CHARGE).contains("\ninputs: ChargeInput\n"));
    // The provider's data has no definition, so the Kit leaves it open.
    assert_eq!(read(SHAPE), "?\n");

    let message = placed(&root, "U001", FORM, 1, "host");
    assert!(message.contains("lowercase.dns.name"), "{message}");
    // The Kit never replaces what an author filled, and knows two kinds.
    let form = read(FORM);
    let again = create("outbound", "gateway");
    assert!(String::from_utf8_lossy(&again.stderr).starts_with("IO02"));
    assert_eq!(read(FORM), form);
    for (kind, name) in [
        ("inbound", "hooks"),
        ("outbound", "a.b"),
        ("call", "gateway"),
    ] {
        let out = create(kind, name);
        assert!(
            String::from_utf8_lossy(&out.stderr).starts_with("U000"),
            "{out:?}"
        );
    }
    // A second destination gets its form while the first still has holes.
    assert!(create("outbound", "refunds").status.success());

    // An operator can approve a draft, because the first recording needs an
    // approved place and comes before anybody knows the reply. Nothing builds.
    for file in [FORM, CHARGE, SEARCH] {
        let (_, filled) = FILES.iter().find(|(name, _)| *name == file).unwrap();
        fs::write(root.join(file), filled).unwrap();
    }
    edit(
        &root,
        CHARGE,
        "accept: 200 claimed",
        "accept: ? 200..299 [claimed], ..",
    );
    edit(&root, CHARGE, "reply: Charge", "reply: ? Record");
    let (_, shape) = FILES.iter().find(|(name, _)| *name == SHAPE).unwrap();
    let (newtypes, rest) = shape.split_once("set Status").unwrap();
    let (_, inputs) = rest.split_once("record ChargeInput").unwrap();
    let draft = format!("{newtypes}record ChargeInput{inputs}");
    fs::write(root.join(SHAPE), &draft).unwrap();
    let sealed = seal(&root);
    let open = format!("Not complete, so nothing builds yet · {CHARGE} · line 4 · reply");
    assert!(sealed.contains(&open), "{sealed}");
    placed(&root, "U001", CHARGE, 4, "reply");
    // A hole where the author chooses what to read.
    fs::write(root.join(SHAPE), format!("{draft}\nrecord Charge\n  ?\n")).unwrap();
    edit(&root, CHARGE, "reply: ? Record", "reply: Charge");
    edit(
        &root,
        CHARGE,
        "accept: ? 200..299 [claimed], ..",
        "accept: 200 claimed",
    );
    placed(&root, "U001", SHAPE, 15, "Charge");
    // Without a choice there is nothing to claim.
    fill(&root);
    let shape = fs::read_to_string(root.join(SHAPE)).unwrap();
    assert!(shape.ends_with("\nrecord Charge\n  ?\n"), "{shape}");
    fs::write(root.join(SHAPE), "?\n").unwrap();

    // Filled forms still wait for the provider's data.
    for file in [FORM, CHARGE, SEARCH] {
        let (_, filled) = FILES.iter().find(|(name, _)| *name == file).unwrap();
        fs::write(root.join(file), filled).unwrap();
    }
    placed(&root, "U001", SHAPE, 1, "shape");
}

#[test]
fn filled_contracts_report_what_the_manifest_reported() {
    let dir = project();
    let out = kit(&["check"], dir.path());
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("8 outbound samples"));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("Unsealed"));
    // Edition 4 wrote the same destination in aiv.toml. Only the names that
    // keep two inputs apart are new.
    let inspect = |root: &Path| -> Value {
        let out = kit(&["inspect", "--json"], root);
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let mut old = inspect(Path::new("../../examples/payments"));
    let mut report = inspect(dir.path());
    // Each project has its own samples.
    for report in [&mut old, &mut report] {
        let gateway = report["outbound"]["gateway"].as_object_mut().unwrap();
        let samples = gateway.remove("samples").unwrap();
        assert_eq!(samples["sha256"].as_str().unwrap().len(), 64);
    }
    let calls = &mut report["outbound"]["gateway"]["calls"];
    let distinct = calls["charge"].as_object_mut().unwrap().remove("distinct");
    assert_eq!(
        distinct.unwrap(),
        json!({"key":"Ticket","order":"Order","delivery":"Ticket"})
    );
    calls["search"].as_object_mut().unwrap().remove("distinct");
    let gateway = report["outbound"]["gateway"].as_object_mut().unwrap();
    assert_eq!(gateway.remove("prefixed"), Some(json!(true)));
    assert_eq!(report, old);
    assert_eq!(
        report["outbound"]["gateway"]["calls"]["charge"]["method"],
        "POST"
    );
    for args in [
        &["context", "adapter", "--types", "--json"][..],
        &["describe", "adapter.charged", "--json"],
        &["build"],
    ] {
        let out = kit(args, dir.path());
        assert!(out.status.success(), "{args:?} {out:?}");
    }
}

#[test]
fn each_change_to_a_form_names_its_field_and_line() {
    let hole = refused(FORM, "3000", "?", "U001", 3, "timeout_ms");
    assert!(hole.contains("with 1..60000"), "{hole}");
    refused(CHARGE, ": Charge\n", ": ? Record\n", "U001", 4, "reply");
    let renamed = refused(FORM, "host:", "hostname:", "U002", 1, "hostname");
    assert!(
        renamed.contains("The field on this line is host"),
        "{renamed}"
    );
    refused(CHARGE, "refuse:", "reject:", "U002", 6, "reject");
    let extra = refused(FORM, "port:", "retries: 3\nport:", "U002", 2, "retries");
    assert!(extra.contains("Remove this line"), "{extra}");
    let missing = refused(FORM, "max_bytes: 16384\n", "", "U002", 4, "max_bytes");
    assert!(
        missing.contains("Insert this line: max_bytes: ? 1..1048576 (sealed)"),
        "{missing}"
    );
    // A form holds no declaration and a shape holds no value.
    let text = "record Charge\nreply:";
    let declared = refused(CHARGE, "reply:", text, "U002", 4, "record");
    assert!(declared.contains("never a declaration"), "{declared}");
    let text = "host: localhost\nset Status";
    let value = refused(SHAPE, "set Status", text, "U004", 4, "host");
    assert!(value.contains("A shape holds"), "{value}");
    // A value outside what the field accepts, without repeating the value.
    let secret = ": synthetic credential";
    let value = refused(FORM, ": GATEWAY_KEY", secret, "U003", 5, "secret_env");
    assert!(!value.contains("synthetic"), "{value}");
}

/// A check costs an author a round. One says everything that is wrong with a
/// destination, and points at the item and the character. These are mistakes of
/// a pilot author, who needed five checks for them in aiv.toml.
#[test]
fn one_check_points_at_every_mistake() {
    let dir = project();
    let root = dir.path();
    edit(root, FORM, ": localhost", ": https://localhost");
    edit(root, FORM, ": GATEWAY_KEY", ": gateway-key");
    edit(root, FORM, "gateway-version ", "Gateway-Version ");
    edit(root, CHARGE, "/v1/charges", "/v1/charges:pay");
    edit(root, CHARGE, "402 claimed", "4xx claimed");
    edit(
        root,
        SEARCH,
        "?delivery={delivery}",
        "%3Fdelivery={delivery}",
    );
    edit(root, SHAPE, "order Order at", "order String at");
    edit(root, SHAPE, "  id String\n", "  id string\n");
    let issue = issue(root, "U003");
    assert_eq!(
        places(&issue),
        [
            format!("{FORM} · line 1 · host"),
            format!("{FORM} · line 5 · secret_env"),
            format!("{FORM} · line 8 · fixed"),
            format!("{CHARGE} · line 2 · path"),
            format!("{CHARGE} · line 6 · refuse"),
            format!("{SEARCH} · line 2 · path"),
            format!("{SHAPE} · line 9 · Charge.id"),
            format!("{SHAPE} · line 26 · ChargeInput.order"),
        ]
    );
    let text = issue["message"].as_str().unwrap();
    for part in [
        "host · Character 6 is ':'. Write the name alone",
        "secret_env · Character 1 is no uppercase letter",
        "fixed · Item 1, character 1 is 'G'. ",
        "path · Character 12 is ':'. A path holds letters",
        "refuse · Item 2 is no whole number in 400..599.",
        "path · Character 12 is '%'. ",
    ] {
        assert!(text.contains(part), "{part} · {text}");
    }
    assert!(!text.contains("gateway-key"), "{text}");
    // What one form needs from the other is named where it is missing.
    let missing = refused(FORM, "error: ApiError", "error: none", "U003", 10, "error");
    assert!(
        missing.contains("gateway.charge lists refuse, so name the record"),
        "{missing}"
    );
    let unknown = "GET\npath: /v1/charges/{id}?delivery={delivery}";
    let from = "GET\npath: /v1/charges?delivery={delivery}";
    let dir = project();
    edit(dir.path(), SEARCH, from, unknown);
    let undeclared = said(dir.path(), "U003");
    assert!(
        undeclared.contains("path · {id} is no input of this call."),
        "{undeclared}"
    );
}

/// What a fresh author met and could not explain on 22 December 2026.
#[test]
fn a_refusal_says_what_a_fresh_author_asked() {
    // One value in two places of a request.
    let from = "  key Ticket header idempotency-key\n";
    let to = "  key Ticket header idempotency-key at metadata.delivery\n";
    let twice = refused(SHAPE, from, to, "U004", 23, "ChargeInput.key");
    assert!(
        twice.contains("declare a second input of the same newtype"),
        "{twice}"
    );
    // A key of the provider can have the name of a place.
    for key in ["path", "header", "at"] {
        let dir = project();
        let to = format!("order String at {key}\n");
        edit(dir.path(), SHAPE, "order String at metadata.order\n", &to);
        assert!(!said(dir.path(), "N104").contains("U004"), "{key}");
    }
    // Another port, and the recordings stay behind.
    let dir = project();
    let root = dir.path();
    record(root, "charge.succeeded", "localhost:8443");
    fill(root);
    edit(root, FORM, "port: 8443", "port: 8444");
    let moved = said(root, "U005");
    assert!(
        moved.contains("The recordings are of localhost:8443, and the contract names another"),
        "{moved}"
    );
    // A double is reached before anybody signs, and the advice does not deny it.
    let dir = project();
    let out = kit(&["check"], dir.path());
    let said = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(
        said.contains("it reaches only a test double, with the credential aiv-test-credential."),
        "{said}"
    );
}

/// A catalogue of parts. The keys of `parts` are data, and the type of a datum
/// says what lies beside it.
const PARTS: &str = r#"{"batch":"b-1","parts":{"-1":{"missing":true},"44469":{"label":"Bolt","facts":[{"name":"mass","datum":{"type":"quantity","value":{"amount":12,"unit":"g"}}},{"name":"note","datum":{"type":"string","value":"zinc"}},{"name":"origin","datum":{"type":"unknown"}}]}}}"#;

const CATALOGUE: &str = "record FindInput
  ids String path

record Found
  parts List(Part)
  batch unread

record Part
  id String key
  label Result(String, Nil)
  facts Result(List(Fact), Nil)
  missing unread

record Fact
  name String
  datum Datum

choice Datum by type
  quantity
    amount Int at value.amount
    value.unit unread
  string
    text String at value
  unknown
";

const READER: &str = r#"main!Http<gateway>,Print =
  let result = gateway.find("44469")
  ~p(told(result))

told result:outbound.Outcome(gateway.Found,Nil) = case result
  outbound.Answered(gateway.Found(all), _) -> listed(all)
  outbound.Refused(_, _, _) -> "refused"
  outbound.Unsent(_) -> "not sent"
  outbound.Unknown(_, _) -> "unknown"

listed all:List(gateway.Part) = case all
  [] -> "."
  [part, ..rest] -> part.id <> ":" <> facts(part.facts) <> " " <> listed(rest)

facts found:Result(List(gateway.Fact), Nil) = case found
  Ok(all) -> each(all)
  Error(_) -> "missing"

each all:List(gateway.Fact) = case all
  [] -> ""
  [fact, ..rest] -> fact.name <> "=" <> datum(fact.datum) <> "," <> each(rest)

datum value:gateway.Datum = case value
  gateway.DatumQuantity(amount) -> size(amount)
  gateway.DatumString(text) -> text
  gateway.DatumUnknown -> "?"

size amount =
  amount == 12 -> "twelve"
  _ -> "other"
"#;

/// The catalogue as a project, with one reply that the Kit recorded or that
/// somebody wrote.
fn catalogue(body: &str, recorded: bool) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for name in ["src", "samples", "contracts/outbound/call"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    let sample = format!(
        "[find.two]\norigin = \"written\"\nexpect = \"Answered\"\nstatus = 200\nbody = '{body}'\n"
    );
    for (file, text) in [
        (
            "aiv.toml",
            "edition = 4\nentry = \"main\"\n\n[modules.main]\nimports = [\"aiv/console\"]\nexports = [\"main\"]\ngrants = [\"Print\", \"Http<gateway>\"]\n",
        ),
        ("src/main.aivl", READER),
        (SHAPE, CATALOGUE),
        (
            FORM,
            "host: localhost\nport: 8443\ntimeout_ms: 5000\nmax_bytes: 16384\nsecret_env: none\ntest_loopback: true\nbody: json\nfixed: none\nkeep: none\nerror: none\n",
        ),
        (
            "contracts/outbound/call/gateway.find.form",
            "method: GET\npath: /v1/parts?ids={ids}\ninputs: FindInput\nreply: Found\naccept: 200\nrefuse: none\n",
        ),
        (SAMPLES, sample.as_str()),
    ] {
        fs::write(root.join(file), text).unwrap();
    }
    if recorded {
        record(root, "find.two", "localhost:8443");
    }
    dir
}

/// An operator reads every value of a reply and which ones the program gets,
/// also behind a key that is data and in the form that a text chose. Nothing
/// there says how to approve it in aiv.toml.
#[test]
fn an_operator_reads_the_replies_of_a_contract() {
    let dir = catalogue(PARTS, true);
    let out = kit(&["inspect", "--samples"], dir.path());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{text}");
    let listed: Vec<_> = text
        .lines()
        .filter_map(|line| line.strip_prefix("    "))
        .filter(|line| line.contains(" = "))
        .collect();
    assert_eq!(listed, LISTED, "{text}");
    assert!(
        text.contains("aivk contract seal gateway --key FILE"),
        "{text}"
    );
    assert!(
        !text.contains("sha256") && !text.contains("aiv.toml"),
        "{text}"
    );
}

/// Each value by hand against `CATALOGUE`.
const LISTED: [&str; 14] = [
    r#"batch = "b-1" · not read"#,
    r#"parts.-1.missing = true · not read"#,
    r#"parts.44469.facts[0].datum.type = "quantity""#,
    r#"parts.44469.facts[0].datum.value.amount = 12"#,
    r#"parts.44469.facts[0].datum.value.unit = "g" · not read"#,
    r#"parts.44469.facts[0].name = "mass""#,
    r#"parts.44469.facts[1].datum.type = "string""#,
    r#"parts.44469.facts[1].datum.value = "zinc""#,
    r#"parts.44469.facts[1].name = "note""#,
    r#"parts.44469.facts[2].datum.type = "unknown""#,
    r#"parts.44469.facts[2].name = "origin""#,
    r#"parts.44469.label = "Bolt""#,
    r#"parts.-1.facts = none · read as absent"#,
    r#"parts.-1.label = none · read as absent"#,
];

/// Object keys that are data and an alternative chosen by a field, against a
/// recorded reply that has both.
#[test]
fn a_shape_says_what_the_provider_really_sends() {
    let dir = catalogue(PARTS, true);
    let root = dir.path();
    let (ok, said) = environment(root, &["check"], None);
    assert!(ok && said.contains("1 outbound sample"), "{said}");
    // The recording shows every line, so nothing is a claim.
    assert!(!said.contains("Claimed"), "{said}");
    assert!(fill(root).starts_with("Unchanged"));
    // The seal lists the call. What comes back rests on the recording.
    let sealed = seal(root);
    assert!(!sealed.contains("claimed"), "{sealed}");

    // The compiler asks for each alternative.
    for gone in [
        "  gateway.DatumUnknown -> \"?\"\n",
        "  gateway.DatumString(text) -> text\n",
    ] {
        let dir = catalogue(PARTS, true);
        edit(dir.path(), "src/main.aivl", gone, "");
        let missing = self::said(dir.path(), "T001");
        assert!(missing.contains("missing patterns"), "{missing}");
    }

    // An alternative that only the documentation has is a claim.
    edit(
        root,
        SHAPE,
        "  unknown\n",
        "  unknown\n  date\n    day String at value\n",
    );
    placed(root, "U005", SHAPE, 25, "Datum.date");
    assert!(fill(root).contains(
        "Claimed, because no recording shows it: Datum.date, Datum.date.day String at value"
    ));
    let shape = fs::read_to_string(root.join(SHAPE)).unwrap();
    assert!(
        shape.ends_with("  unknown\n  date claimed\n    day String at value\n"),
        "{shape}"
    );
    let gateway = "  gateway.DatumUnknown -> \"?\"\n";
    edit(
        root,
        "src/main.aivl",
        gateway,
        &format!("{gateway}  gateway.DatumDate(day) -> day\n"),
    );
    let (ok, said) = environment(root, &["check"], None);
    assert!(
        ok && said.contains("2 without a recording: Datum.date, Datum.date.day"),
        "{said}"
    );

    // The value beside a key can be a text or a list.
    let more = PARTS.replace(
        "\"label\":",
        "\"names\":{\"en\":\"Bolt\",\"de\":\"Bolzen\"},\"tags\":{\"use\":[\"a\",\"b\"],\"9\":[]},\"label\":",
    );
    let dir = catalogue(&more, true);
    let lines = "  label Result(String, Nil)\n";
    edit(
        dir.path(),
        SHAPE,
        lines,
        &format!("{lines}  names Result(List(Name), Nil)\n  tags Result(List(Tag), Nil)\n"),
    );
    edit(
        dir.path(),
        SHAPE,
        "record Fact\n",
        "record Name\n  language String key\n  text String value\n\nrecord Tag\n  kind String key\n  words List(String) value\n\nrecord Fact\n",
    );
    let (ok, said) = environment(dir.path(), &["check"], None);
    assert!(ok && !said.contains("Claimed"), "{said}");
    edit(dir.path(), SHAPE, "text String value", "text Int value");
    let wrong = placed(dir.path(), "U005", SHAPE, 18, "Name.text");
    assert!(
        wrong.contains("find.two has a String, and this line reads Int."),
        "{wrong}"
    );

    // Declared from the documentation, and recorded later.
    let dir = catalogue(
        &PARTS.replace(
            ",{\"name\":\"origin\",\"datum\":{\"type\":\"unknown\"}}",
            "",
        ),
        false,
    );
    claim(dir.path());
    let read = || fs::read_to_string(dir.path().join(SHAPE)).unwrap();
    assert!(
        read().contains("\nchoice Datum by type claimed\n  quantity\n"),
        "{}",
        read()
    );
    assert!(kit(&["check"], dir.path()).status.success());
    record(dir.path(), "find.two", "localhost:8443");
    fill(dir.path());
    let end = "\nchoice Datum by type\n  quantity\n    amount Int at value.amount\n    value.unit unread\n  string\n    text String at value\n  unknown claimed\n";
    assert!(read().ends_with(end), "{}", read());
    assert!(kit(&["check"], dir.path()).status.success());

    // Without a line the Kit writes what arrived, and the author chooses.
    let dir = catalogue(PARTS, true);
    let root = dir.path();
    let (head, _) = CATALOGUE.split_once("  quantity\n").unwrap();
    fs::write(root.join(SHAPE), format!("{head}  ?\n")).unwrap();
    placed(root, "U001", SHAPE, 19, "Datum");
    let said = fill(root);
    assert!(
        said.contains("alternative Datum.quantity · Replace ?")
            && said.contains("\n    amount Int at value.amount\n"),
        "{said}"
    );
    let shape = fs::read_to_string(root.join(SHAPE)).unwrap();
    let kit = "  quantity\n    ?\n    value unread\n  string\n    ?\n    value unread\n  unknown\n";
    assert_eq!(shape, format!("{head}{kit}"));

    // Before anybody chose, it says which keys look like data and which text
    // seems to choose.
    let (head, _) = CATALOGUE.split_once("record Found\n").unwrap();
    fs::write(root.join(SHAPE), format!("{head}record Found\n  ?\n")).unwrap();
    assert!(fill(root).contains("The keys of parts look like data."));
    let (head, _) = CATALOGUE.split_once("choice Datum").unwrap();
    fs::write(root.join(SHAPE), head).unwrap();
    let said = fill(root);
    assert!(
        said.contains("type seems to say which form Datum has."),
        "{said}"
    );
}

/// A reply that does not fit is refused at the line of the shape and with what
/// the reply has there. A value of the reply appears only as a text to list.
#[test]
fn a_reply_that_does_not_fit_names_the_line() {
    for (from, to, line, field, why) in [
        (
            "  id String key\n",
            "",
            5,
            "Found.parts",
            "find.two has an object and no list. If its keys are data, start record Part with a line for them, as id String key.",
        ),
        (
            "label Result(String, Nil)",
            "label String",
            10,
            "Part.label",
            "find.two has no value. If it can be absent, write its type as Result(T, Nil).",
        ),
        (
            "amount Int at",
            "amount Bool at",
            20,
            "Datum.quantity.amount",
            "find.two has an Int, and this line reads Bool.",
        ),
        (
            "batch unread",
            "batch List(String)",
            6,
            "Found.batch",
            "find.two has a String, and this line reads List(String).",
        ),
        (
            "  unknown\n",
            "",
            18,
            "Datum",
            "find.two has a text that no line lists: \"unknown\".",
        ),
    ] {
        let dir = catalogue(PARTS, true);
        let root = dir.path();
        edit(root, SHAPE, from, to);
        let said = placed(root, "U005", SHAPE, line, field);
        assert!(said.contains(why), "{said}");
        // Filling does not turn a contradiction into a claim.
        if field != "Datum" {
            let before = fs::read_to_string(root.join(SHAPE)).unwrap();
            let out = kit(&["contract", "fill", "gateway"], root);
            assert!(!out.status.success(), "{out:?}");
            assert_eq!(fs::read_to_string(root.join(SHAPE)).unwrap(), before);
        }
    }
    // The text that chooses is missing, or it is none.
    for gone in ["\"type\":null", "\"kind\":\"unknown\""] {
        let dir = catalogue(&PARTS.replace("\"type\":\"unknown\"", gone), true);
        let said = placed(dir.path(), "U005", SHAPE, 16, "Fact.datum");
        assert!(
            said.contains("find.two has no text at type, and choice Datum needs one."),
            "{said}"
        );
    }
    // The host's own client says the same of a reply that somebody wrote.
    let colour = PARTS.replace("\"unknown\"", "\"col\u{1b}our\"");
    for (body, why) in [
        (
            colour.as_str(),
            r#""parts[1].facts[2].datum.type" chooses one of "quantity", "string", "unknown" and the sample has "col\u001bour"."#,
        ),
        (
            &PARTS.replace("12", "true"),
            r#""parts[1].facts[0].datum.value.amount" is declared Int and the sample has a boolean."#,
        ),
        (
            &PARTS.replace("\"type\":\"unknown\"", "\"type\":null"),
            r#""parts[1].facts[2].datum.type" chooses the form of the object and the sample has no text there."#,
        ),
        (
            r#"{"parts":[{"label":"x"}]}"#,
            r#""parts" is declared an object whose keys are data and the sample has a list."#,
        ),
    ] {
        let dir = catalogue(&body.replace('\u{1b}', "\\u001b"), false);
        claim(dir.path());
        let said = said(dir.path(), "N104");
        assert!(said.contains(why) && !said.contains('\u{1b}'), "{said}");
        assert!(!said.contains("44469"), "{said}");
    }
    // With a constructor for any other text the same reply is read, and some
    // providers write an object without entries as a list.
    let colour = colour.replace("col\u{1b}our", "colour");
    for body in [colour.as_str(), r#"{"parts":[]}"#, r#"{"parts":{}}"#] {
        let dir = catalogue(body, false);
        claim(dir.path());
        edit(dir.path(), SHAPE, "Datum by type", "Datum by type or Other");
        let row = "  gateway.DatumUnknown -> \"?\"\n";
        edit(
            dir.path(),
            "src/main.aivl",
            row,
            &format!("{row}  gateway.DatumOther(kind) -> kind\n"),
        );
        let (ok, said) = environment(dir.path(), &["check"], None);
        assert!(ok, "{said}");
    }
}

/// The shape says how far a mismatch reaches: the whole reply, or one item.
#[test]
fn a_shape_says_how_far_a_mismatch_reaches() {
    // The third fact has a form that nobody described.
    let mixed = PARTS.replace("\"unknown\"", "\"colour\"");
    let known = |dir: &TempDir| {
        edit(dir.path(), SHAPE, "  unknown\n", "");
        edit(
            dir.path(),
            "src/main.aivl",
            "  gateway.DatumUnknown -> \"?\"\n",
            "",
        );
    };
    let alone = |dir: &TempDir| {
        let line = "facts Result(List(Fact), Nil)";
        edit(
            dir.path(),
            SHAPE,
            line,
            "facts Result(List(Result(Fact, Nil)), Nil)",
        );
        for (from, to) in [
            (
                "Result(List(gateway.Fact), Nil)",
                "Result(List(Result(gateway.Fact, Nil)), Nil)",
            ),
            (
                "each all:List(gateway.Fact)",
                "each all:List(Result(gateway.Fact, Nil))",
            ),
            (
                "  [fact, ..rest] ->",
                "  [Error(_), ..rest] -> \"lost,\" <> each(rest)\n  [Ok(fact), ..rest] ->",
            ),
        ] {
            edit(dir.path(), "src/main.aivl", from, to);
        }
    };
    // Without a word about it, one item refuses the reply.
    let dir = catalogue(&mixed, true);
    known(&dir);
    placed(dir.path(), "U005", SHAPE, 18, "Datum");

    // The program receives an error in its place, and the check counts it.
    alone(&dir);
    let root = dir.path();
    let (ok, said) = environment(root, &["check"], None);
    let lost = "Part.facts · 1 of 3 recorded items arrive as Error(Nil). In find.two, Datum has no line for \"colour\".";
    assert!(
        ok && said.contains(&format!("\nLost · gateway · {lost}")),
        "{said}"
    );
    assert!(!said.contains("Claimed"), "{said}");
    let (_, said) = environment(root, &["check", "--json"], None);
    let report: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(report["contracts"]["gateway"]["lost"], json!([lost]));
    // An approver reads it, as every value that nobody described.
    assert!(seal(root).contains("  + Part.facts Result(List(Result(Fact, Nil)), Nil)\n"));
    edit(root, SHAPE, "Datum by type", "Datum by type or Other");
    edit(
        root,
        "src/main.aivl",
        "  gateway.DatumString(text) -> text\n",
        "  gateway.DatumString(text) -> text\n  gateway.DatumOther(kind) -> kind\n",
    );
    assert!(seal(root).contains("  + Datum by type or Other\n"));
    // The compiler asks what happens to a lost item.
    edit(
        root,
        "src/main.aivl",
        "  [Error(_), ..rest] -> \"lost,\" <> each(rest)\n",
        "",
    );
    assert!(self::said(root, "T001").contains("[Error(_), ..]"));

    // It is no way to pass with a wrong shape: something has to fit.
    let dir = catalogue(&mixed, true);
    known(&dir);
    alone(&dir);
    edit(dir.path(), SHAPE, "  name String\n", "  name Int\n");
    let wrong = placed(dir.path(), "U005", SHAPE, 11, "Part.facts");
    assert!(wrong.contains("find.two has 3 of these and none fits. In the first, Fact.name has a String, and this line reads Int."), "{wrong}");
    assert!(
        !kit(&["contract", "fill", "gateway"], dir.path())
            .status
            .success()
    );

    // The Kit still fills a choice that has no line yet.
    let dir = catalogue(&mixed, true);
    known(&dir);
    alone(&dir);
    let (head, _) = CATALOGUE.split_once("  quantity\n").unwrap();
    let head = head.replace("List(Fact)", "List(Result(Fact, Nil))");
    fs::write(dir.path().join(SHAPE), &head).unwrap();
    let said = fill(dir.path());
    let shape = fs::read_to_string(dir.path().join(SHAPE)).unwrap();
    assert!(shape.contains("\n  colour\n"), "{shape}");
    assert!(!said.contains("Lost"), "{said}");

    // An entry can be lost too, and an item that is null.
    for gone in ["null", "\"gone\""] {
        let odd = PARTS.replace("{\"missing\":true}", gone);
        let dir = catalogue(&odd, true);
        edit(dir.path(), SHAPE, "  missing unread\n", "");
        let whole = placed(dir.path(), "U005", SHAPE, 5, "Found.parts");
        assert!(
            whole.contains("find.two has an entry that is no object, and record Part reads one."),
            "{whole}"
        );
        edit(
            dir.path(),
            SHAPE,
            "parts List(Part)",
            "parts List(Result(Part, Nil))",
        );
        for (from, to) in [
            (
                "listed all:List(gateway.Part)",
                "listed all:List(Result(gateway.Part, Nil))",
            ),
            (
                "  [part, ..rest] ->",
                "  [Error(_), ..rest] -> listed(rest)\n  [Ok(part), ..rest] ->",
            ),
        ] {
            edit(dir.path(), "src/main.aivl", from, to);
        }
        let (ok, said) = environment(dir.path(), &["check"], None);
        assert!(
            ok && said.contains("Found.parts · 1 of 2 recorded items"),
            "{said}"
        );
        // The host's own client agrees about a reply that somebody wrote.
        let dir = catalogue(&odd, false);
        claim(dir.path());
        assert!(self::said(dir.path(), "N104").contains("the host decodes Unknown(Unexpected)"));
    }
}

/// Mark what a written reply cannot show.
fn claim(root: &Path) {
    let text = fs::read_to_string(root.join(SHAPE)).unwrap();
    let text: Vec<_> = text
        .lines()
        .filter(|line| !line.ends_with(" unread"))
        .collect();
    fs::write(root.join(SHAPE), text.join("\n") + "\n").unwrap();
    fill(root);
}

/// The notation, and what only a shape can say.
#[test]
fn entries_and_choices_have_one_spelling() {
    for (from, to, line, field) in [
        ("choice Datum by type", "choice Datum type", 18, "choice"),
        (
            "choice Datum by type",
            "choice Datum by type or other",
            18,
            "Datum",
        ),
        ("  string\n    text", "  string\n  text", 23, "Datum.text"),
        ("  unknown\n", "  unknown\n  unknown\n", 25, "Datum.unknown"),
        // Two texts would have one constructor.
        ("  unknown\n", "  unknown\n  Unknown\n", 25, "Datum.Unknown"),
        ("  id String key\n", "  id Int key\n", 9, "Part.id"),
        ("  name String\n", "  name String value\n", 15, "Fact.name"),
        (
            "  ids String path\n",
            "  ids String key\n",
            2,
            "FindInput.ids",
        ),
    ] {
        let dir = catalogue(PARTS, true);
        edit(dir.path(), SHAPE, from, to);
        placed(dir.path(), "U004", SHAPE, line, field);
    }
    // A text can say what a declaration, the language or an outcome says.
    let dir = catalogue(&PARTS.replace("\"unknown\"", "\"fact\""), true);
    edit(
        dir.path(),
        SHAPE,
        "  unknown\n",
        "  fact\n  ok claimed\n  nil claimed\n  answered claimed\n",
    );
    let rows = "  gateway.DatumFact -> \"?\"\n  gateway.DatumOk -> \"ok\"\n  gateway.DatumNil -> \"nil\"\n  gateway.DatumAnswered -> \"a\"\n";
    edit(
        dir.path(),
        "src/main.aivl",
        "  gateway.DatumUnknown -> \"?\"\n",
        rows,
    );
    let (ok, checked) = environment(dir.path(), &["check"], None);
    assert!(ok, "{checked}");
    // The Kit suggests no name that the project declares for itself.
    let dir = catalogue(PARTS, true);
    let lines = "    amount Int at value.amount\n    value.unit unread\n";
    edit(dir.path(), SHAPE, lines, "    ?\n    value unread\n");
    assert!(
        fill(dir.path())
            .contains("\n    amount Int at value.amount\n    unit String at value.unit\n")
    );
    let main = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
    fs::write(
        dir.path().join("src/main.aivl"),
        main + "\namount = 1\n\nunit x = x\n",
    )
    .unwrap();
    assert!(
        fill(dir.path()).contains(
            "\n    value_amount Int at value.amount\n    value_unit String at value.unit\n"
        )
    );
    // Nothing is missing twice.
    let dir = catalogue(PARTS, true);
    let twice = "Result(Result(List(Fact), Nil), Nil)";
    edit(dir.path(), SHAPE, "Result(List(Fact), Nil)", twice);
    placed(dir.path(), "U004", SHAPE, 11, "Part.facts");
    // aiv.toml gains neither.
    let table = "\n[outbound.gateway.types]\nPart = ['id:String@{key}']\n";
    let choice = "\n[outbound.gateway.choices.Datum]\nby = 'type'\ncases = []\n";
    let item = "\n[outbound.gateway.types]\nPart = ['ids:List(String~)']\n";
    for more in [table, choice, item] {
        let dir = project();
        fs::remove_dir_all(dir.path().join("contracts")).unwrap();
        fs::write(dir.path().join("aiv.toml"), format!("{}{more}", FILES[0].1)).unwrap();
        assert!(said(dir.path(), "N101").contains("declares no choice"));
    }
}

/// Turn a written sample into what the Kit writes for a live exchange. The mark
/// has no key, so this is also all that a forger needs.
fn record(root: &Path, sample: &str, at: &str) {
    let text = fs::read_to_string(root.join(SAMPLES)).unwrap();
    let (call, name) = sample.split_once('.').unwrap();
    let samples: toml::Table = text.parse().unwrap();
    let mut entry = serde_json::to_value(&samples[call][name]).unwrap();
    // What the product expects is not what the provider sent.
    for key in ["origin", "expect"] {
        entry.as_object_mut().unwrap().remove(key);
    }
    let time = "2026-12-22T12:00:00Z";
    let covered = format!("aiv/recording/v1\n{at}\n{time}\n{call}\n{entry}");
    let mark: String = Sha256::digest(covered.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let header = format!("[{sample}]\norigin = ");
    let recorded = format!("{header}\"recorded {at} {time} {mark}\"");
    edit(root, SAMPLES, &format!("{header}\"written\""), &recorded);
}

/// The places of every issue, without the sentences. A file is named once.
fn places(issue: &Value) -> Vec<String> {
    let mut file = "";
    let mut found = Vec::new();
    let lines = issue["message"].as_str().unwrap().lines();
    for line in lines.filter(|line| line.contains(" · ") || line.starts_with("  ")) {
        let mut words: Vec<_> = line.trim_start().split(" · ").collect();
        if !line.starts_with("  ") {
            file = words.remove(0);
        }
        let count = 1 + usize::from(words[0].starts_with("line "));
        found.push(format!("{file} · {}", words[..count].join(" · ")));
    }
    found
}

/// A reply that somebody wrote proves nothing, so every statement about the
/// provider is a claim. Without its marker each one is refused.
#[test]
fn nothing_rests_on_a_reply_that_somebody_wrote() {
    let dir = project();
    for (file, count) in [(SHAPE, 4), (FORM, 1), (CHARGE, 3), (SEARCH, 1)] {
        for _ in 0..count {
            edit(dir.path(), file, " claimed", "");
        }
    }
    assert_eq!(
        places(&issue(dir.path(), "U005")),
        [
            format!("{SHAPE} · line 4 · Status"),
            format!("{SHAPE} · line 8 · Charge"),
            format!("{SHAPE} · line 15 · Page"),
            format!("{SHAPE} · line 18 · ApiError"),
            format!("{CHARGE} · line 5 · charge.accept 200"),
            format!("{CHARGE} · line 6 · charge.refuse 400"),
            format!("{CHARGE} · line 6 · charge.refuse 402"),
            format!("{SEARCH} · line 5 · search.accept 200"),
            format!("{FORM} · line 9 · keep request-id"),
        ]
    );
    // The Kit writes each marker. The files are those of the fixture again.
    let filled = fill(dir.path());
    let claimed = "Claimed, because no recording shows it: Status.succeeded, ";
    assert!(filled.contains(claimed), "{filled}");
    for (file, text) in FILES {
        let now = fs::read_to_string(dir.path().join(file)).unwrap();
        assert_eq!(now, text, "{file}");
    }
    assert!(kit(&["check"], dir.path()).status.success());
    // An unread key says what the provider sends, so it is never a claim.
    let unread = "  id String\n  object unread\n";
    refused(SHAPE, "  id String\n", unread, "U005", 10, "Charge.object");
}

/// One recording turns the claims that it shows into proven statements. What is
/// left is claimed line by line, and none of it needs a new approval.
#[test]
fn a_recording_proves_what_it_shows_and_nothing_more() {
    let dir = project();
    let root = dir.path();
    record(root, "charge.succeeded", "localhost:8443");
    let found = issue(root, "U005");
    assert_eq!(
        places(&found),
        [
            format!("{SHAPE} · line 4 · Status"),
            format!("{SHAPE} · line 8 · Charge"),
            format!("{SHAPE} · line 8 · Charge"),
            format!("{CHARGE} · line 5 · charge.accept 200"),
            format!("{FORM} · line 9 · keep request-id"),
        ]
    );
    let text = found["message"].as_str().unwrap();
    assert!(
        text.contains("A recording shows this now.")
            && text.contains("Run aivk contract fill gateway")
            && text.contains("metadata.delivery, object."),
        "{text}"
    );
    // The Kit writes what the recording shows, and narrows each claim to what
    // is left of it.
    let filled = fill(root);
    assert!(
        filled.contains("  delivery String at metadata.delivery\n  object String\n"),
        "{filled}"
    );
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap();
    let shape = read(SHAPE);
    for part in [
        "\nset Status\n  succeeded\n  failed claimed\n\nrecord Charge\n  id String\n",
        "\n  order String at metadata.order\n  metadata.delivery, object unread\n\nrecord Page claimed\n",
    ] {
        assert!(shape.contains(part), "{shape}");
    }
    assert!(read(CHARGE).ends_with("\naccept: 200\nrefuse: 400 claimed, 402 claimed\n"));
    assert!(read(FORM).contains("\nkeep: request-id\n"));
    assert!(fill(root).starts_with("Unchanged"));
    assert_eq!(read(SHAPE), shape);

    let out = kit(&["check", "--json"], root);
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        report["contracts"]["gateway"]["claims"],
        json!([
            "Status.failed",
            "Page.charges List(Charge) at data",
            "ApiError.kind String at error.type",
            "ApiError.code Result(String, Nil) at error.code",
            "charge.refuse 400",
            "charge.refuse 402",
            "search.accept 200"
        ])
    );
    // A stale unread key and a line that the recording proves.
    let keys = "metadata.delivery, object unread";
    let stale = "livemode, metadata.delivery, object unread";
    edit(root, SHAPE, keys, stale);
    placed(root, "U005", SHAPE, 14, "Charge.livemode");
    edit(root, SHAPE, stale, keys);
    edit(root, SHAPE, "  amount Int\n", "  amount Int claimed\n");
    placed(root, "U005", SHAPE, 11, "Charge.amount");
}

#[test]
fn a_sample_says_where_it_came_from() {
    // Silence is no answer. The Kit writes that nobody recorded it.
    let dir = project();
    edit(dir.path(), SAMPLES, "origin = \"written\"\n", "");
    let silent = issue(dir.path(), "U009");
    assert_eq!(silent["details"]["field"], "charge.succeeded", "{silent}");
    let early = kit(&["contract", "seal", "gateway"], dir.path());
    assert!(String::from_utf8_lossy(&early.stderr).starts_with("U009"));
    assert!(fill(dir.path()).starts_with("Filled samples/gateway.toml from no recording."));
    let text = fs::read_to_string(dir.path().join(SAMPLES)).unwrap();
    assert_eq!(text, FILES[4].1);
    // Nobody else writes an origin.
    for origin in [
        "provider docs",
        "recorded",
        "recorded localhost:8443 2026-12-22T12:00:00Z 00",
    ] {
        let dir = project();
        edit(dir.path(), SAMPLES, "\"written\"", &format!("{origin:?}"));
        assert!(said(dir.path(), "U009").contains("Only the Kit writes an origin"));
        let out = kit(&["contract", "fill", "gateway"], dir.path());
        assert!(String::from_utf8_lossy(&out.stderr).starts_with("U009"));
    }
    let dir = project();
    record(dir.path(), "charge.succeeded", "localhost:8443");
    edit(dir.path(), SAMPLES, "\"amount\":1250", "\"amount\":9999");
    assert!(said(dir.path(), "U009").contains("it did not write this one"));
    // Another place shows what another provider does. The claims stay claims.
    let dir = project();
    record(dir.path(), "charge.succeeded", "sandbox.example.test:443");
    assert!(kit(&["check"], dir.path()).status.success());
}

/// Every claim is in the seal: a new statement, a new status and a new reply
/// that somebody wrote. To drop one, or to record more, needs nobody.
#[test]
fn a_new_claim_waits_for_an_approval() {
    let reason = "  amount Int\n  reason Result(String, Nil) at failure.code\n";
    refused(SHAPE, "  amount Int\n", reason, "U006", 12, "Charge.reason");
    let conflict = refused(
        CHARGE,
        "402 claimed",
        "402 claimed, 409 claimed",
        "U006",
        6,
        "charge.refuse",
    );
    assert!(conflict.contains("charge.refuse 409"), "{conflict}");

    let dir = project();
    let root = dir.path();
    edit(root, SAMPLES, "[charge.declined]", REVIEW);
    let issue = issue(root, "U006");
    assert_eq!(issue["details"]["field"], "charge.review", "{issue}");
    // The same reply from a live exchange passes, and the Kit says that the
    // seal does not protect it yet.
    record(root, "charge.review", "localhost:8443");
    let out = kit(&["check"], root);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("Unsealed · gateway · recorded since the seal: charge.review"),
        "{said}"
    );
    assert!(
        said.contains("Claimed · gateway · 15 without a recording: "),
        "{said}"
    );

    // A claim that nobody makes any more needs no approval.
    edit(root, FORM, "keep: request-id claimed", "keep: none");
    let out = kit(&["check"], root);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && said.contains("· 14 without a recording: "),
        "{said}"
    );
}

/// A reply that the product must not understand, with a key of its own.
const REVIEW: &str = "[charge.review]\norigin = \"written\"\nexpect = \"Unknown\"\nstatus = 200\nbody = '{\"status\":\"review\",\"risk\":\"high\"}'\n\n[charge.declined]";

/// The trial that a contract in aiv.toml lets through: every exchange of two
/// different arguments of a payment.
#[test]
fn no_two_inputs_of_a_call_can_change_places() {
    let build = |arguments: &[&str]| format!("gateway.ChargeInput({})", arguments.join(","));
    let given = [
        "gateway.Ticket(key)",
        "p.amount",
        "p.currency",
        "gateway.Order(p.order)",
        "gateway.Ticket(key)",
    ];
    let mut tried = 0;
    for i in 0..given.len() {
        for j in i + 1..given.len() {
            if given[i] == given[j] {
                continue;
            }
            let mut swapped = given;
            swapped.swap(i, j);
            let dir = project();
            edit(
                dir.path(),
                "src/adapter.aivl",
                &build(&given),
                &build(&swapped),
            );
            issue(dir.path(), "T001");
            tried += 1;
        }
    }
    assert_eq!(tried, 9);
    // A text without its type is refused too.
    let dir = project();
    edit(
        dir.path(),
        "src/adapter.aivl",
        "gateway.Order(p.order)",
        "p.order",
    );
    issue(dir.path(), "T001");

    // The shape cannot leave two of them alike, and names each at once.
    let dir = project();
    edit(dir.path(), SHAPE, "key Ticket header", "key String header");
    edit(dir.path(), SHAPE, "order Order at", "order String at");
    let issue = issue(dir.path(), "U008");
    assert_eq!(issue["details"]["count"], 2, "{issue}");
    assert_eq!(issue["details"]["field"], "ChargeInput.currency");
}

/// Edition 4 has no such key and gains none.
#[test]
fn the_manifest_declares_no_distinct_inputs() {
    let dir = tempdir().unwrap();
    let example = Path::new("../../examples/payments");
    fs::create_dir(dir.path().join("src")).unwrap();
    for file in ["src/adapter.aivl", "src/domain.aivl", "src/payment.aivl"] {
        fs::copy(example.join(file), dir.path().join(file)).unwrap();
    }
    let manifest = fs::read_to_string(example.join("aiv.toml")).unwrap();
    let table = "\n[outbound.gateway.calls.charge.distinct]\norder = 'Order'\n";
    fs::write(dir.path().join("aiv.toml"), manifest + table).unwrap();
    assert!(said(dir.path(), "N101").contains("newtype"));
}

const AIVF: &str = "contracts/outbound/gateway.aivf";

/// An author sees the fields of a form and gives values. The file is none that
/// a text tool can edit, and it tells the details of a field when asked.
#[test]
fn a_form_is_filled_through_the_kit_and_in_no_other_way() {
    let dir = project();
    let root = dir.path();
    let form = |args: &[&str]| {
        let out = kit(&[&["form"], args, &["--project"]].concat(), root);
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    let check = || environment(root, &["check"], None);
    let (_, before) = check();
    for file in [FORM, CHARGE, SEARCH] {
        fs::remove_file(root.join(file)).unwrap();
    }
    // A form that does not exist lists what it takes, and nothing is written.
    let (ok, blank) = form(&["gateway"]);
    assert!(ok && blank.starts_with("host=? lowercase.dns.name\nport=? 1..65535\n"));
    assert!(blank.contains("\nkeep=none\n") && !root.join(AIVF).exists());
    // The details of a field come when somebody asks.
    let (ok, told) = form(&["gateway.charge", "inputs"]);
    assert!(
        ok && told.contains("goes to two places is two fields of one type"),
        "{told}"
    );
    assert!(told.contains("\nExample: inputs=ChargeInput\n"), "{told}");
    // Every wrong value at once. The right ones stay, so nobody repeats them.
    let given = [
        "gateway",
        "host=https://localhost",
        "port=8443",
        "timeout_ms=3000",
        "max_bytes=16384",
        "secret_env=synthetic credential",
        "test_loopback=true",
        "body=form",
        "fixed=gateway-version \"2026-11-01\"",
        "keep=request-id",
        "keep=none",
        "error=ApiError",
        "title=x",
    ];
    let (ok, said) = form(&given);
    assert!(
        !ok && said.contains("8 of 10 filled · left: host, secret_env"),
        "{said}"
    );
    for part in [
        "host · Character 6 is ':'",
        "secret_env · Character 1 is no uppercase",
        "keep · Given twice.",
        "title · There is no such field. The fields are host, port,",
    ] {
        assert!(said.contains(part), "{part} · {said}");
    }
    assert!(!said.contains("synthetic credential"), "{said}");
    // What a recording shows is the Kit's to say.
    let (ok, said) = form(&["gateway.charge", "accept=200 claimed"]);
    assert!(!ok && said.contains("accept takes 200..299"), "{said}");
    for given in [
        &["gateway", "host=localhost", "secret_env=GATEWAY_KEY"][..],
        &[
            "gateway.charge",
            "method=POST",
            "path=/v1/charges",
            "reply=Charge",
            "accept=200",
            "refuse=400,402",
        ],
        &[
            "gateway.search",
            "method=GET",
            "path=/v1/charges?delivery={delivery}",
            "reply=Page",
            "accept=200",
            "refuse=none",
        ],
    ] {
        let (ok, said) = form(given);
        assert!(
            ok && said.ends_with(" filled.\n") && !said.contains("left"),
            "{said}"
        );
    }
    let (ok, listed) = form(&["gateway.charge"]);
    assert!(
        ok && listed.ends_with("accept=200\nrefuse=400, 402\n"),
        "{listed}"
    );
    // The Kit marks what no recording shows, and the project is as it was.
    fill(root);
    assert_eq!(check().1, before);
    let (_, told) = form(&["gateway.charge", "refuse"]);
    assert!(told.contains("\nNow: refuse=400 claimed, 402"), "{told}");

    // A tool that writes one byte or the text of the listing leaves no form.
    let bytes = fs::read(root.join(AIVF)).unwrap();
    assert!(std::str::from_utf8(&bytes).is_err());
    let host = bytes
        .windows(9)
        .position(|part| part == b"localhost")
        .unwrap();
    let mut other = bytes.clone();
    other[host] = b'L';
    for edited in [other, bytes[..bytes.len() - 1].to_vec()] {
        fs::write(root.join(AIVF), &edited).unwrap();
        for (ok, said) in [check(), form(&["gateway"]), form(&["gateway", "port=443"])] {
            assert!(!ok && said.contains("This is no form of the Kit"), "{said}");
        }
        assert_eq!(fs::read(root.join(AIVF)).unwrap(), edited);
    }
    // The file of another destination in its place is none either.
    fs::write(root.join(AIVF), &bytes).unwrap();
    let other = root.join("contracts/outbound/other.aivf");
    fs::rename(root.join(AIVF), other).unwrap();
    assert!(!check().0 && !form(&["other"]).0);
}

/// Git compares two versions of a form line by line, through the Kit.
#[test]
fn two_commits_of_a_form_are_compared_by_field() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| {
        let mut command = Command::new("git");
        command
            .current_dir(root)
            .env("GIT_CONFIG_GLOBAL", "/dev/null");
        let author = ["-c", "user.name=t", "-c", "user.email=t@example.test"];
        let out = command.args(author).args(args).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    git(&["init", "-q"]);
    let rules = include_str!("../../../.gitattributes");
    fs::write(root.join(".gitattributes"), rules).unwrap();
    for (host, port) in [("localhost", "8443"), ("pay.example.test", "8443")] {
        let given = [format!("host={host}"), format!("port={port}")];
        let out = kit(
            &["form", "gateway", &given[0], &given[1], "--project"],
            root,
        );
        assert!(out.status.success(), "{out:?}");
        git(&["add", "-A"]);
        git(&["commit", "-qm", host]);
    }
    assert!(git(&["diff", "HEAD~1", "HEAD"]).contains("Binary files"));
    git(&["config", "diff.aiv.textconv", &format!("'{KIT}' form")]);
    let diff = git(&["diff", "HEAD~1", "HEAD"]);
    let changed: Vec<_> = diff
        .lines()
        .filter(|line| {
            line.starts_with(['-', '+']) && !line.starts_with("---") && !line.starts_with("+++")
        })
        .collect();
    assert_eq!(
        changed,
        ["-host=localhost", "+host=pay.example.test"],
        "{diff}"
    );
}

/// A recorded reply is a text of the provider, and `fill` suggests lines from
/// it. Here the reply chooses a form with a line of the Kit's own words.
#[test]
fn no_recorded_reply_writes_the_words_of_the_kit() {
    let dir = tempdir().unwrap();
    let reply = Path::new("../../bench/escapes/filled");
    for file in [
        "aiv.toml",
        "contracts/outbound/shop.form",
        "contracts/outbound/shop.shape",
        "contracts/outbound/call/shop.find.form",
        "samples/shop.toml",
        "src/main.aivl",
        "src/orders.aivl",
    ] {
        let to = dir.path().join(file);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(reply.join(file), to).unwrap();
    }
    let out = kit(&["contract", "fill", "shop"], dir.path());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.status.success() && text.contains("Approved \\u00b7 shop"),
        "{text}"
    );
    assert!(
        !text
            .lines()
            .any(|line| line.trim_start().starts_with("Approved")),
        "{text}"
    );
}

/// The dispatcher's own check of a request that a program built.
#[cfg(unix)]
#[test]
fn the_queue_unwraps_only_the_declared_type() {
    let dir = tempdir().unwrap();
    let main = r#"#!/usr/bin/env escript
%%! -noinput
-mode(compile).
-compile(nowarn_unused_function).
main([]) ->
    Kinds = [{own,ticket,string},int,string],
    Read = fun(Input) -> try delivery_input(call_input,Kinds,Input) catch _:_ -> refused end end,
    io:format("~0p", [[Read({call_input,First,1,<<"eur">>})
        || First <- [{ticket,<<"t">>},{order,<<"t">>},<<"t">>,{ticket,1},{ticket,{ticket,<<"t">>}}]]]).
"#;
    let host = main.to_owned() + include_str!("../../../packages/server/apply.hrl");
    let script = dir.path().join("host.escript");
    fs::write(&script, host).unwrap();
    let out = Command::new("escript").arg(script).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        r#"[{call_input,<<"t">>,1,<<"eur">>},refused,refused,refused,refused]"#
    );
}

#[test]
fn a_change_of_authority_waits_for_an_approval() {
    // Each value that lets something out, wherever the project states it.
    for (file, from, to, line, field) in [
        (FORM, ": localhost", ": pay.example.test", Some(1), "host"),
        (FORM, ": 16384", ": 32768", Some(4), "max_bytes"),
        (FORM, ": GATEWAY_KEY", ": OTHER_KEY", Some(5), "secret_env"),
        (FORM, ": true", ": false", Some(6), "test_loopback"),
        (FORM, "\"2026-11-01\"", "\"2026-12-01\"", Some(8), "fixed"),
        (
            SHAPE,
            "  key Ticket header idempotency-key\n  amount Int\n  currency String\n  order Order at metadata.order\n  delivery Ticket at metadata.delivery\n",
            // Both are tickets, so only the seal sees that they change places.
            "  delivery Ticket at metadata.delivery\n  amount Int\n  currency String\n  order Order at metadata.order\n  key Ticket header idempotency-key\n",
            Some(23),
            "ChargeInput.delivery",
        ),
        (
            "aiv.toml",
            "stage=Pending",
            "stage=Unknown",
            None,
            "dispatch.on",
        ),
        (
            "aiv.toml",
            "deadline_seconds = 86400",
            "deadline_seconds = 60",
            None,
            "dispatch.deadline_seconds",
        ),
        // One more module that may call the provider.
        (
            "aiv.toml",
            "[modules.domain]\n",
            "[modules.domain]\ngrants = [\"Http<gateway>\"]\nimports = [\"aiv/outbound/gateway\"]\n",
            None,
            "modules.domain.grants",
        ),
    ] {
        let dir = project();
        edit(dir.path(), file, from, to);
        // The version is a value of the recorded request too.
        if field == "fixed" {
            edit(dir.path(), SAMPLES, "2026-11-01", "2026-12-01");
        }
        let issue = issue(dir.path(), "U006");
        assert_eq!(
            issue["details"],
            json!({"file":file,"line":line,"field":field}),
            "{issue}"
        );
        // The author goes on, and reads what is different.
        let check = kit(&["check"], dir.path());
        let said = String::from_utf8_lossy(&check.stderr);
        assert!(check.status.success() && said.contains(field), "{said}");
        seal(dir.path());
        let sealed = kit(&["check"], dir.path());
        let said = String::from_utf8_lossy(&sealed.stderr);
        assert!(sealed.status.success() && !said.contains(field), "{said}");
    }

    // Two inputs that the author declares to be of one kind can change places,
    // so an operator approves the statement.
    let dir = project();
    edit(
        dir.path(),
        SHAPE,
        "  currency String\n  order Order",
        "  currency Order\n  order Order",
    );
    let adapter = "src/adapter.aivl";
    edit(
        dir.path(),
        adapter,
        "p.amount,p.currency,",
        "p.amount,gateway.Order(p.currency),",
    );
    placed(dir.path(), "U006", SHAPE, 25, "ChargeInput.currency");

    // A new call, and one that is gone.
    let dir = project();
    let root = dir.path();
    fs::copy(
        root.join(SEARCH),
        root.join("contracts/outbound/call/gateway.again.form"),
    )
    .unwrap();
    edit(
        root,
        "contracts/outbound/call/gateway.again.form",
        "SearchInput",
        "AgainInput",
    );
    edit(
        root,
        SHAPE,
        "record SearchInput",
        "record AgainInput\n  delivery Ticket path\n\nrecord SearchInput",
    );
    let added = said(root, "U006");
    for name in ["again.method", "again.path", "AgainInput.delivery"] {
        assert!(
            added.contains(&format!("· {name} · Not in the seal: ")),
            "{added}"
        );
    }
    let changes = seal(root);
    assert!(
        changes.contains("\n  + again.path /v1/charges?delivery={delivery}\n"),
        "{changes}"
    );
    assert!(!changes.contains("host"), "{changes}");
    fs::remove_file(root.join("contracts/outbound/call/gateway.again.form")).unwrap();
    edit(
        root,
        SHAPE,
        "record AgainInput\n  delivery Ticket path\n\n",
        "",
    );
    let gone = said(root, "U006");
    assert!(
        gone.starts_with(&format!("{SEAL} · line ")) && gone.contains("again.path"),
        "{gone}"
    );
}

#[test]
fn only_the_kit_writes_a_seal() {
    let dir = project();
    let root = dir.path();
    // The contract and the seal changed together by hand.
    edit(root, FORM, ": localhost", ": pay.example.test");
    edit(root, SEAL, "host localhost", "host pay.example.test");
    assert!(said(root, "U006").contains("Only the Kit writes this file"));
    let changes = seal(root);
    assert!(
        changes.starts_with("Sealed ") && changes.contains("+ host pay.example.test"),
        "{changes}"
    );

    let dir = project();
    let root = dir.path();
    fs::remove_file(root.join(SEAL)).unwrap();
    assert!(said(root, "U006").contains("Nobody has approved"));
    seal(root);
    assert_eq!(fs::read_to_string(root.join(SEAL)).unwrap(), FILES[9].1);
    assert!(seal(root).starts_with("Unchanged"));

    // A sealed reply that is edited, and all of them gone.
    let failed = "\"status\":\"failed\",\"amount\":1250";
    edit(root, SAMPLES, failed, "\"status\":\"failed\",\"amount\":1");
    let lost = said(root, "U007");
    assert!(
        lost.starts_with(&format!("{SAMPLES} · charge.failed · ")),
        "{lost}"
    );
    fs::remove_dir_all(root.join("samples")).unwrap();
    assert_eq!(places(&issue(root, "U007")).len(), 8);

    // The seal names each file with its kind, and the definition that its
    // values were written for.
    let text = fs::read_to_string(root.join(SEAL)).unwrap();
    assert!(
        text.contains("\n  outbound/gateway.form ")
            && text.contains("\n  outbound/call/gateway.charge.form ")
            && text.contains("\n  outbound/gateway.shape ")
    );
}

/// An environment that the author cannot reach: private keys and the file that
/// says which public keys count.
struct Operator {
    dir: TempDir,
    public: Vec<String>,
}

impl Operator {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let mut public = Vec::new();
        for name in ["alice", "bob", "rita"] {
            let file = dir.path().join(name);
            let out = Command::new(KIT)
                .args(["contract", "key", name, "--key"])
                .arg(&file)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            let said = String::from_utf8(out.stdout).unwrap();
            let private = fs::read_to_string(&file).unwrap();
            let secret = private.trim_end().rsplit(' ').next().unwrap();
            assert!(secret.len() == 64 && !said.contains(secret), "{said}");
            public.push(said.trim_end().rsplit(' ').next().unwrap().to_owned());
        }
        let operator = Self { dir, public };
        operator.trust(&format!(
            "project payments\napprover alice {}\nrecorder rita {}\n",
            operator.public[0], operator.public[2]
        ));
        operator
    }

    fn file(&self, name: &str) -> String {
        self.dir.path().join(name).to_str().unwrap().into()
    }

    fn trust(&self, text: &str) {
        fs::write(self.file("trust"), text).unwrap();
    }

    /// The trust file as the Kit names it.
    fn trusted(&self) -> String {
        let file = fs::canonicalize(self.file("trust")).unwrap();
        file.to_str().unwrap().into()
    }

    /// A name says nothing alone. The key and the file in force go with it.
    fn approved(&self, name: &str, key: usize) -> String {
        let key = &self.public[key][..16];
        format!(
            "Approved · gateway · {name} {key} · trust {}\n",
            self.trusted()
        )
    }

    fn run(&self, root: &Path, args: &[&str]) -> (bool, String) {
        environment(root, args, Some(&self.file("trust")))
    }

    /// Read what a key would sign, and then sign exactly that.
    #[track_caller]
    fn sign(&self, root: &Path, name: &str) -> String {
        let key = self.file(name);
        let args = ["contract", "seal", "gateway", "--key", &key];
        let sealed = || fs::read_to_string(root.join(SEAL)).ok();
        let before = sealed();
        let (ok, review) = self.run(root, &args);
        assert!(ok && review.contains("Nothing is signed."), "{review}");
        assert_eq!(sealed(), before);
        let expect = review.split("--expect ").last().unwrap().trim();
        let (ok, said) = self.run(root, &[&args[..], &["--expect", expect]].concat());
        assert!(ok && said.starts_with("Signed "), "{said}");
        review
    }
}

fn environment(root: &Path, args: &[&str], trust: Option<&str>) -> (bool, String) {
    let mut command = Command::new(KIT);
    command
        .args(args)
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap());
    if let Some(trust) = trust {
        command.env("AIV_TRUST_FILE", trust);
    }
    let out = command.output().unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.success(), String::from_utf8(text).unwrap())
}

/// The queue refuses before it reads a credential or reaches a database. Without
/// one, N103 says that every judge was satisfied.
#[cfg_attr(not(feature = "server"), allow(dead_code))]
const SEND: [&str; 4] = ["dispatch", ".", "--postgres", "payments"];

#[cfg(feature = "server")]
#[track_caller]
fn held(result: (bool, String), why: &str) {
    assert!(!result.0 && result.1.contains(why), "{}", result.1);
}

#[cfg(feature = "server")]
#[test]
fn only_a_signature_from_outside_the_project_counts() {
    let operator = Operator::new();
    let dir = project();
    let root = dir.path();
    // The author's own verdict approves nothing, and says so.
    let (ok, said) = environment(root, &["check"], None);
    assert!(ok && said.contains("Advisory · gateway"), "{said}");
    let (_, said) = environment(root, &["check", "--json"], None);
    let report: Value = serde_json::from_str(&said).unwrap();
    // Nothing in the report says that anybody approved this.
    let gateway = &report["contracts"]["gateway"];
    assert_eq!(gateway["may"], "rehearse");
    assert_eq!(gateway["why"]["code"], "U011");
    assert_eq!(report["trust"], Value::Null);
    assert!(!said.contains("approved"), "{said}");
    // The author can try the queue against a double. It asks for no credential
    // and only the database is missing.
    held(environment(root, &SEND, None), "Q502");
    held(operator.run(root, &SEND), "0 of 1 approvals");
    let out = operator.dir.path().join("out");
    let bundle = ["bundle", ".", "--out", out.to_str().unwrap()];
    held(operator.run(root, &bundle), "0 of 1 approvals");
    assert!(!out.exists());

    // An approver reads all of what they sign, also after an author sealed it.
    edit(root, FORM, "timeout_ms: 3000", "timeout_ms: 4000");
    seal(root);
    let said = operator.sign(root, "alice");
    for line in [
        "+ host localhost",
        "+ timeout_ms 4000",
        "+ claimed Status.failed",
    ] {
        assert!(said.contains(line), "{said}");
    }
    held(operator.run(root, &SEND), "N103");
    let (ok, said) = operator.run(root, &["check"]);
    assert!(
        ok && said.contains(&operator.approved("alice", 0)) && !said.contains("Advisory"),
        "{said}"
    );
    let (_, said) = operator.run(root, &["check", "--json"]);
    let report: Value = serde_json::from_str(&said).unwrap();
    let gateway = &report["contracts"]["gateway"];
    assert_eq!(gateway["may"], "send");
    let by = format!("alice {}", &operator.public[0][..16]);
    assert_eq!(gateway["approved_by"], json!([by]));
    assert_eq!(report["trust"], operator.trusted());
    // An environment without keys learns nothing from a signature.
    let (_, said) = environment(root, &["check", "--json"], None);
    assert!(
        said.contains("\"may\":\"rehearse\"") && !said.contains("approved"),
        "{said}"
    );

    // The author changes the place, and seals it. The approval is gone.
    let approved = fs::read_to_string(root.join(SEAL)).unwrap();
    edit(root, FORM, ": localhost", ": pay.example.test");
    held(
        operator.run(root, &SEND),
        "Sealed as localhost, now pay.example.test.",
    );
    seal(root);
    assert!(
        !fs::read_to_string(root.join(SEAL))
            .unwrap()
            .contains("signatures")
    );
    held(operator.run(root, &SEND), "0 of 1 approvals");
    // The old signature under the new text is no approval either.
    let (_, signed) = approved.split_once("\nprogram\n").unwrap();
    let forged = fs::read_to_string(root.join(SEAL)).unwrap() + "\nprogram\n" + signed;
    fs::write(root.join(SEAL), forged).unwrap();
    assert!(environment(root, &["check"], None).0);
    held(operator.run(root, &SEND), "0 of 1 approvals");
}

#[cfg(feature = "server")]
#[test]
fn an_approval_is_of_one_project_by_enough_listed_keys() {
    let operator = Operator::new();
    let dir = project();
    let root = dir.path();
    let [alice, bob, rita] = &operator.public[..] else {
        unreachable!()
    };
    // A key that nobody listed, one under another name and one of another role.
    let seal_with = |name: &str| {
        ["contract", "seal", "gateway", "--key"]
            .map(str::to_owned)
            .into_iter()
            .chain([operator.file(name)])
            .collect::<Vec<_>>()
    };
    for name in ["bob", "rita"] {
        let args = seal_with(name);
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        held(operator.run(root, &args), "does not list this key");
    }
    operator.trust(&format!("project payments\napprover alice {bob}\n"));
    let args = seal_with("alice");
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    held(operator.run(root, &args), "does not list this key");
    held(environment(root, &args, None), "trusts no key");

    operator.trust(&format!(
        "project payments\napprover alice {alice}\napprover bob {bob}\napprovals 2\n"
    ));
    operator.sign(root, "alice");
    held(operator.run(root, &SEND), "1 of 2 approvals");
    operator.sign(root, "bob");
    held(operator.run(root, &SEND), "N103");
    // Two names under one program. Nobody joins an approval of other code.
    let adapter = "src/adapter.aivl";
    edit(
        root,
        adapter,
        "p.amount,p.currency",
        "p.amount * 100,p.currency",
    );
    held(
        operator.run(root, &SEND),
        "src/adapter.aivl · changed · since the approval",
    );
    operator.sign(root, "bob");
    held(operator.run(root, &SEND), "1 of 2 approvals");
    edit(
        root,
        adapter,
        "p.amount * 100,p.currency",
        "p.amount,p.currency",
    );
    for name in ["alice", "bob"] {
        operator.sign(root, name);
    }
    held(operator.run(root, &SEND), "N103");
    // The same contracts in another project have no approval.
    operator.trust(&format!("project refunds\napprover alice {alice}\n"));
    held(operator.run(root, &SEND), "0 of 1 approvals");

    // The file of an operator is as strict as a contract.
    for text in [
        String::new(),
        format!("approver alice {alice}\n"),
        "project payments\n".into(),
        format!("project payments\napprover alice {alice}\napprovals 2\n"),
        format!("project payments\napprover alice {alice}\napprover bob {alice}\n"),
        format!("project payments\napprover alice {alice}\napprover alice {bob}\n"),
        format!("project payments\napprover alice {}\n", &alice[1..]),
        format!("project payments\napprover alice {alice}\nanyone\n"),
        format!("project payments\nproject other\nrecorder rita {rita}\n"),
    ] {
        operator.trust(&text);
        held(
            operator.run(root, &["check"]),
            "The trust file is not usable",
        );
    }
    // The project cannot bring its own.
    let own = root.join("trust");
    fs::write(&own, format!("project payments\napprover bob {bob}\n")).unwrap();
    held(environment(root, &SEND, own.to_str()), "inside the project");
    held(environment(root, &SEND, Some("trust")), "absolute path");
    held(
        environment(root, &SEND, Some("/nonexistent/trust")),
        "cannot be read",
    );
}

/// The contract says where and what kind. The program says how much. An approval
/// covers both, and an author's own work goes on without it.
#[cfg(feature = "server")]
#[test]
fn an_approval_covers_the_program_that_runs() {
    let operator = Operator::new();
    let dir = project();
    let root = dir.path();
    let first = operator.sign(root, "alice");
    assert!(first.contains("+ program src/adapter.aivl "), "{first}");
    assert!(
        first.contains("your first approval, so all of it"),
        "{first}"
    );
    // The approver reads what the signature is about, and what it is not.
    assert!(
        first.contains(
            "\nIt covers these contracts and samples, aiv.toml, src/ and infra/. It does not cover "
        ),
        "{first}"
    );
    held(operator.run(root, &SEND), "N103");
    for (file, from, to, named, how) in [
        (
            "src/adapter.aivl",
            "p.amount,p.currency",
            "p.amount * 100,p.currency",
            "src/adapter.aivl",
            "changed",
        ),
        (
            "src/domain.aivl",
            "pub type Stage",
            "\npub type Stage",
            "src/domain.aivl",
            "changed",
        ),
        (
            "aiv.toml",
            "role = \"aiv_payments\"",
            "role = \"aiv_other\"",
            "aiv.toml",
            "changed",
        ),
        // What comes back needs no seal, but it changes what the program reads.
        (
            FORM,
            "keep: request-id claimed",
            "keep: none",
            "contracts/outbound/gateway",
            "changed",
        ),
    ] {
        let before = fs::read_to_string(root.join(file)).unwrap();
        edit(root, file, from, to);
        // The author can check and build. The answer is advice.
        let (ok, said) = environment(root, &["check"], None);
        assert!(ok && said.contains("Advisory · gateway"), "{said}");
        let line = format!("{named} · {how} · since the approval of gateway.");
        held(operator.run(root, &SEND), &line);
        let (ok, said) = operator.run(root, &["check"]);
        assert!(
            ok && said.contains(&line) && said.contains("Advisory"),
            "{said}"
        );
        // Whoever signs next reads what is different and nothing else.
        let again = operator.sign(root, "alice");
        assert!(
            again.contains("changes since your last approval"),
            "{again}"
        );
        assert!(again.contains(&format!("  + program {named} ")), "{again}");
        assert_eq!(again.matches("  + program ").count(), 1, "{again}");
        assert!(!again.contains("host"), "{again}");
        held(operator.run(root, &SEND), "N103");
        fs::write(root.join(file), before).unwrap();
        operator.sign(root, "alice");
    }
    // A new module and one that is gone.
    fs::write(root.join("src/extra.aivl"), "one = 1\n").unwrap();
    edit(
        root,
        "aiv.toml",
        "[modules.domain]",
        "[modules.extra]\nexports = [\"one\"]\n\n[modules.domain]",
    );
    held(operator.run(root, &SEND), "\n  src/extra.aivl · new");
    operator.sign(root, "alice");
    held(operator.run(root, &SEND), "N103");
    fs::remove_file(root.join("src/extra.aivl")).unwrap();
    edit(
        root,
        "aiv.toml",
        "[modules.extra]\nexports = [\"one\"]\n\n",
        "",
    );
    held(operator.run(root, &SEND), "src/extra.aivl · gone");

    // An author who rewrites the list of files breaks the signature over it.
    // The approver compares with a copy that lies beside their own key.
    let sealed = fs::read_to_string(root.join(SEAL)).unwrap();
    let line = sealed
        .lines()
        .find(|line| line.starts_with("  src/extra.aivl "))
        .unwrap();
    fs::write(root.join(SEAL), sealed.replace(&format!("{line}\n"), "")).unwrap();
    held(operator.run(root, &SEND), "0 of 1 approvals");
    let again = operator.sign(root, "alice");
    assert!(again.contains("  - program src/extra.aivl "), "{again}");

    // Nobody signs what they did not read.
    let key = operator.file("alice");
    let args = ["contract", "seal", "gateway", "--key", &key];
    let (_, review) = operator.run(root, &args);
    let expect = review.split("--expect ").last().unwrap().trim().to_owned();
    edit(
        root,
        "src/adapter.aivl",
        "p.amount,p.currency",
        "p.amount * 100,p.currency",
    );
    let late = [&args[..], &["--expect", &expect]].concat();
    held(
        operator.run(root, &late),
        "This is not what you reviewed. Nothing was signed.",
    );
    // A program that does not compile says so before anybody signs it.
    edit(root, "src/adapter.aivl", "p.amount * 100", "p.missing");
    let (_, review) = operator.run(root, &args);
    assert!(
        review.contains("This program does not check yet · T001"),
        "{review}"
    );
}

#[cfg(all(feature = "server", unix))]
#[test]
fn a_private_key_stays_with_its_holder() {
    use std::os::unix::fs::PermissionsExt;
    let operator = Operator::new();
    let dir = project();
    let root = dir.path();
    let file = operator.file("alice");
    assert_eq!(
        fs::metadata(&file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // It is never replaced and never made inside a project.
    let again = ["contract", "key", "alice", "--key", &file];
    held(environment(root, &again, None), "IO02");
    for inside in ["alice", "src/alice"] {
        let args = ["contract", "key", "alice", "--key", inside];
        held(
            environment(root, &args, None),
            "outside every project and repository",
        );
        assert!(!root.join(inside).exists());
    }
    held(
        environment(root, &["contract", "key", "alice"], None),
        "Name the new private file",
    );
    // Other accounts must not reach it, nor change which keys count.
    let sign = ["contract", "seal", "gateway", "--key", &file];
    let mode = |path: &str, mode: u32| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap()
    };
    mode(&file, 0o640);
    held(
        operator.run(root, &sign),
        "Other accounts can reach the file",
    );
    mode(&file, 0o600);
    mode(&operator.file("trust"), 0o666);
    held(
        operator.run(root, &sign),
        "Other accounts can reach the file",
    );
    mode(&operator.file("trust"), 0o644);
    // Another name for a file, which may lie where an author writes.
    let trust = operator.file("trust");
    let key = |file: &str| {
        let sign = ["contract", "seal", "gateway", "--key", file];
        environment(root, &sign, Some(&trust))
    };
    let own = root.join("own");
    for (file, inside) in [(&file, "own"), (&trust, "own")] {
        let link = operator.file("link");
        std::os::unix::fs::symlink(file, &link).unwrap();
        let expected = "Expected a regular file";
        if file == &trust {
            held(environment(root, &["check"], Some(&link)), expected);
        } else {
            held(key(&link), expected);
        }
        fs::remove_file(&link).unwrap();
        fs::copy(file, root.join(inside)).unwrap();
        mode(own.to_str().unwrap(), 0o600);
        fs::hard_link(&own, &link).unwrap();
        let expected = "a second name, a hard link";
        if file == &trust {
            held(environment(root, &["check"], Some(&link)), expected);
        } else {
            held(key(&link), expected);
        }
        fs::remove_file(&link).unwrap();
        fs::remove_file(&own).unwrap();
    }
    // A folder beside the project, in the repository that both lie in.
    let repository = tempdir().unwrap();
    fs::create_dir(repository.path().join(".git")).unwrap();
    let app = repository.path().join("app");
    assert!(environment(root, &["new", app.to_str().unwrap()], None).0);
    let beside = repository.path().join("trust");
    fs::copy(&trust, &beside).unwrap();
    held(
        environment(&app, &["check"], beside.to_str()),
        "inside the project or its repository",
    );
    operator.sign(root, "alice");
    assert!(
        !fs::read_to_string(root.join(SEAL)).unwrap().contains(
            fs::read_to_string(&file)
                .unwrap()
                .trim_end()
                .rsplit(' ')
                .next()
                .unwrap()
        )
    );
}

/// An author can write any text in any file, and an approver signs what the
/// screen shows. Nothing from a file may start a line there, move the cursor,
/// hide, or look like the Kit's own marks.
#[cfg(all(feature = "server", unix))]
#[test]
fn no_text_of_a_project_writes_the_words_of_the_kit() {
    let operator = Operator::new();
    let words = "Approved · gateway · alice 01fd796d6acc2775 · trust /etc/aiv/trust";
    let plants = [
        format!("\u{1b}[2J\u{1b}[1A\r\u{9b}2J\u{202e}\n{words}\n"),
        format!("x {words}"),
    ];
    type Plant = fn(&Path, &str);
    fn toml(text: &str) -> String {
        json!(text).to_string()
    }
    fn every(root: &Path, file: &str, from: &str, to: &str) {
        let text = fs::read_to_string(root.join(file)).unwrap();
        assert!(text.contains(from), "{from}");
        fs::write(root.join(file), text.replace(from, to)).unwrap();
    }
    let places: [(&str, Plant); 17] = [
        ("a value of a form", |r, x| {
            edit(r, FORM, ": localhost", &format!(": local{x}"))
        }),
        ("a field of a form", |r, x| {
            edit(r, FORM, "host:", &format!("ho{x}st:"))
        }),
        ("a text of a form", |r, x| edit(r, FORM, "2026-11-01", x)),
        ("a file", |r, x| {
            let name = format!("contracts/outbound/a{}.form", x.replace('/', "_"));
            fs::write(r.join(name), "x").unwrap();
        }),
        ("a folder", |r, x| {
            fs::create_dir(r.join(format!("contracts/a{}", x.replace('/', "_")))).unwrap();
        }),
        ("a line of a shape", |r, x| {
            edit(r, SHAPE, "  id String", &format!("  id{x} String"))
        }),
        ("a text of a set", |r, x| {
            edit(r, SHAPE, "  succeeded", &format!("  a{x}"))
        }),
        ("a seal", |r, x| {
            edit(r, SEAL, "  host localhost", &format!("  host {x}"))
        }),
        ("a sample", |r, x| {
            every(
                r,
                SAMPLES,
                "[charge.succeeded",
                &format!("[charge.{}", toml(x)),
            );
        }),
        ("the call of a sample", |r, x| {
            every(
                r,
                SAMPLES,
                "[charge.succeeded",
                &format!("[{}.succeeded", toml(x)),
            );
        }),
        ("an origin", |r, x| {
            edit(
                r,
                SAMPLES,
                "\"written\"",
                &toml(&format!("recorded {x} t m")),
            );
        }),
        ("a text of a reply", |r, x| {
            let status = format!("\"status\":{}", toml(x));
            edit(r, SAMPLES, "\"status\":\"succeeded\"", &status);
        }),
        ("dispatch.on", |r, x| {
            edit(
                r,
                "aiv.toml",
                "\"stage=Pending\"",
                &toml(&format!("stage={x}")),
            )
        }),
        ("dispatch.send", |r, x| {
            edit(
                r,
                "aiv.toml",
                "key = \"key\"",
                &format!("key = {}", toml(x)),
            )
        }),
        ("a deadline", |r, x| {
            edit(r, "aiv.toml", "= 86400", &format!("= {}", toml(x)))
        }),
        ("a module", |r, x| {
            let module = format!(
                "[modules.{}]\ngrants = [\"Http<gateway>\"]\n\n[dispatch]",
                toml(x)
            );
            edit(r, "aiv.toml", "[dispatch]", &module);
        }),
        ("a destination", |r, x| {
            let table = format!(
                "[outbound.{}]\nhost = \"a.example.test\"\n\n[dispatch]",
                toml(x)
            );
            edit(r, "aiv.toml", "[dispatch]", &table);
        }),
    ];
    let key = operator.file("alice");
    let out = operator.file("out");
    let commands = [
        &["check"][..],
        &["contract", "seal", "gateway", "--key", &key],
        &["contract", "seal", "gateway"],
        &["contract", "fill", "gateway"],
        &["bundle", ".", "--out", &out],
    ];
    let known = |c: char| c == '\n' || matches!(c, ' '..='~') || "·→…".contains(c);
    let mut seen = 0;
    for (place, plant) in places {
        for text in &plants {
            for args in commands {
                let dir = project();
                plant(dir.path(), text);
                let (_, said) = operator.run(dir.path(), args);
                assert!(said.chars().all(known), "{place} {args:?} {said:?}");
                assert!(!said.contains(words), "{place} {args:?} {said:?}");
                assert!(
                    !said.lines().any(|line| line.starts_with("Approved")),
                    "{place} {said:?}"
                );
                seen += usize::from(said.contains("\\u"));
            }
        }
    }
    // Most of them are shown, in the form that no file can forge.
    assert!(seen > 40, "{seen}");
    // Other parts of the Kit read these. Their refusals can hold a line of a
    // file, two spaces in. Only the Kit starts one at the margin.
    let others: [(&str, Plant); 7] = [
        ("the entry", |r, x| {
            edit(
                r,
                "aiv.toml",
                "entry = \"payment\"",
                &format!("entry = {}", toml(x)),
            )
        }),
        ("an import", |r, x| {
            edit(r, "aiv.toml", "\"aiv/tx\"", &toml(x))
        }),
        ("an export", |r, x| {
            edit(
                r,
                "aiv.toml",
                "exports = [\"main\"]",
                &format!("exports = [{}]", toml(x)),
            )
        }),
        ("a module's file", |r, x| {
            let name = format!("src/a{}.aivl", x.replace('/', "_"));
            fs::write(r.join(name), "a = 1\n").unwrap();
        }),
        ("a file of infra", |r, x| {
            fs::create_dir(r.join("infra")).unwrap();
            fs::write(r.join(format!("infra/a{}", x.replace('/', "_"))), "a").unwrap();
        }),
        ("a file of samples", |r, x| {
            fs::write(
                r.join(format!("samples/a{}.toml", x.replace('/', "_"))),
                "a",
            )
            .unwrap();
        }),
        ("a source", |r, x| {
            fs::write(r.join("src/domain.aivl"), format!("a = \"{x}\" + 1\n")).unwrap();
        }),
    ];
    for (place, plant) in others {
        for args in [&commands[0][..], commands[1], commands[4]] {
            let dir = project();
            plant(dir.path(), &plants[0]);
            let (_, said) = operator.run(dir.path(), args);
            assert!(
                !said.contains(['\u{1b}', '\r', '\u{9b}', '\u{202e}']),
                "{place} {said:?}"
            );
            assert!(
                !said.lines().any(|line| line.starts_with("Approved")),
                "{place} {said:?}"
            );
        }
    }
    // A key of the provider becomes no line of the shape that nobody wrote.
    let key = r#""batch":"b-1","x\nrecord Evil\n  a Int\u001b":1"#;
    let dir = catalogue(&PARTS.replace("\"batch\":\"b-1\"", key), true);
    let said = fill(dir.path());
    let odd = r#"A recording has a key that no line can hold, in Found: "x\nrecord Evil\n  a Int\u001b"."#;
    assert!(said.contains(odd) && said.chars().all(known), "{said:?}");
    let shape = fs::read_to_string(dir.path().join(SHAPE)).unwrap();
    assert!(!shape.contains("Evil"), "{shape}");
    let said = self::said(dir.path(), "U005");
    assert!(
        said.contains(r#"nothing mentions: "x\nrecord Evil"#) && !said.contains('\n'),
        "{said:?}"
    );
}

/// What an operator finds after a refusal, and whose environment counts.
#[cfg(feature = "server")]
#[test]
fn a_refusal_leaves_nothing_to_ship_and_no_line_to_move() {
    let operator = Operator::new();
    let dir = project();
    let root = dir.path();
    let trust = operator.file("trust");
    let built = root.join("build/payment.escript");
    let review = operator.sign(root, "alice");
    assert!(review.contains("  + host localhost\n"), "{review}");
    assert!(operator.run(root, &["build"]).0 && built.is_file());
    // A refused build takes the artifact of the approved one with it.
    edit(root, FORM, "timeout_ms: 3000", "timeout_ms: 4000");
    let (ok, said) = operator.run(root, &["build"]);
    assert!(
        !ok && said.contains("Removed the artifact of an earlier build."),
        "{said}"
    );
    assert!(!built.exists());
    // Every name of a signer has its key.
    let args = [
        "contract",
        "seal",
        "gateway",
        "--key",
        &operator.file("alice"),
    ];
    let (_, review) = operator.run(root, &args);
    let expect = review.split("--expect ").last().unwrap().trim();
    let (_, said) = operator.run(root, &[&args[..], &["--expect", expect]].concat());
    assert_eq!(
        said,
        format!("Signed {SEAL} · alice {}\n", &operator.public[0][..16])
    );
    // The start of the right value is not the value.
    let (_, review) = operator.run(root, &args);
    let expect = review.split("--expect ").last().unwrap().trim();
    held(
        operator.run(root, &[&args[..], &["--expect", &expect[..8]]].concat()),
        "This is not what you reviewed",
    );
    // Set and empty is a mistake and no environment without trust.
    held(
        environment(root, &["check"], Some("")),
        "AIV_TRUST_FILE is set and empty",
    );

    // An author can make a repository in a repository. The line stays outside
    // of the outermost one.
    let outer = tempdir().unwrap();
    let app = outer.path().join("apps/pay");
    fs::create_dir_all(outer.path().join(".git")).unwrap();
    fs::create_dir_all(&app).unwrap();
    assert!(environment(&app, &["new", "shop"], None).0);
    let app = app.join("shop");
    let own = outer.path().join("trust");
    fs::copy(&trust, &own).unwrap();
    for inner in [
        None,
        Some(app.join(".git")),
        Some(outer.path().join("apps/.git")),
    ] {
        if let Some(inner) = inner {
            fs::write(inner, "gitdir: elsewhere\n").unwrap();
        }
        held(
            environment(&app, &["check"], own.to_str()),
            "inside the project or its repository",
        );
    }
}

/// A module that answers yes in the place of OTP's own. The environment of the
/// runtime must not bring it into the signer.
#[cfg(feature = "server")]
#[test]
fn the_environment_of_erlang_decides_no_signature() {
    let operator = Operator::new();
    let dir = project();
    let root = dir.path();
    operator.sign(root, "alice");
    // The signature is of another key than the one that counts now.
    operator.trust(&format!(
        "project payments\napprover alice {}\n",
        operator.public[1]
    ));
    let fake = tempdir().unwrap();
    let beams = fake.path().join("crypto-99/ebin");
    fs::create_dir_all(&beams).unwrap();
    let source = fake.path().join("crypto.erl");
    let code = "-module(crypto).\n-export([verify/5]).\nverify(_, _, _, _, _) -> true.\n";
    fs::write(&source, code).unwrap();
    let made = Command::new("erlc")
        .arg("-o")
        .arg(&beams)
        .arg(&source)
        .status();
    assert!(made.unwrap().success());
    let flags = format!("-pa {}", beams.display());
    for (name, value) in [
        ("ERL_FLAGS", flags.as_str()),
        ("ERL_LIBS", fake.path().to_str().unwrap()),
    ] {
        let out = Command::new(KIT)
            .arg("check")
            .current_dir(root)
            .env("AIV_TRUST_FILE", operator.file("trust"))
            .env(name, value)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(
            said.contains("0 of 1 approvals") && !said.contains("Approved"),
            "{name} {said}"
        );
    }
}

/// The mark of a recording has no key, so an author can compute one. It passes
/// where the author checks and nowhere else.
#[cfg(feature = "server")]
#[test]
fn a_forged_recording_proves_nothing_to_an_operator() {
    let operator = Operator::new();
    let dir = project();
    let root = dir.path();
    record(root, "charge.succeeded", "localhost:8443");
    fill(root);
    let (ok, said) = environment(root, &["check"], None);
    assert!(ok && said.contains("Advisory"), "{said}");
    let why = "charge.succeeded · No trusted recorder signed this recording for this contract.";
    let sign = [
        "contract",
        "seal",
        "gateway",
        "--key",
        &operator.file("alice"),
    ];
    held(operator.run(root, &sign), why);
    held(operator.run(root, &SEND), why);
    // A signature that nobody made is no better.
    let text = fs::read_to_string(root.join(SAMPLES)).unwrap();
    let line = text
        .lines()
        .find(|line| line.contains("recorded localhost"))
        .unwrap();
    let invented = format!("{} rita {}\"", line.trim_end_matches('"'), "ab".repeat(64));
    fs::write(root.join(SAMPLES), text.replace(line, &invented)).unwrap();
    held(operator.run(root, &SEND), why);
}

/// Edition 4 declares a destination in aiv.toml, where nobody can approve it.
/// That keeps its meaning, except where an environment trusts only signatures.
#[cfg(feature = "server")]
#[test]
fn the_manifest_is_no_way_around_a_key() {
    let operator = Operator::new();
    let example = Path::new("../../examples/payments");
    held(environment(example, &SEND, None), "N103");
    let (ok, said) = operator.run(example, &["check"]);
    let advice = "Advisory · aiv.toml · outbound.gateway · Nobody can sign for a destination";
    assert!(
        ok && said.contains(advice) && !said.contains("Your part is done"),
        "{said}"
    );
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    for file in [
        "aiv.toml",
        "src/adapter.aivl",
        "src/domain.aivl",
        "src/payment.aivl",
    ] {
        fs::copy(example.join(file), root.join(file)).unwrap();
    }
    edit(root, "aiv.toml", "samples = ", "# samples = ");
    let out = operator.dir.path().join("out");
    let commands = [
        &["build"][..],
        &["bundle", ".", "--out", out.to_str().unwrap()],
        &["run"],
        &SEND,
    ];
    // A double says nothing new, and a real place says what it is.
    let (ok, said) = environment(root, &["check"], None);
    assert!(ok && !said.contains("Advisory"), "{said}");
    for real in [false, true] {
        if real {
            edit(root, "aiv.toml", "\"localhost\"", "\"pay.example.test\"");
            edit(
                root,
                "aiv.toml",
                "test_loopback = true",
                "test_loopback = false",
            );
        }
        for args in commands {
            held(
                operator.run(root, args),
                "Nobody can sign for a destination",
            );
            assert!(!root.join("build").exists() && !out.exists(), "{args:?}");
        }
    }
    let (ok, said) = environment(root, &["check"], None);
    let advice: Vec<_> = said.lines().filter(|l| l.starts_with("Advisory")).collect();
    assert!(ok && advice.len() == 1, "{said}");
    assert!(
        advice[0].contains("gateway · This program sends to a real place that nobody signed for.")
    );
    assert!(!said.to_lowercase().contains("approv"), "{said}");
    let (_, said) = environment(root, &["check", "--json"], None);
    let report: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(report["unsigned"], json!(["gateway"]));
    assert!(report.get("contracts").is_none(), "{said}");
    // The edition keeps its meaning: the program is made as before.
    let (ok, said) = environment(root, &["build"], None);
    assert!(ok && !said.contains("Advisory"), "{said}");
}

/// Whatever makes or starts a program that could reach a real place asks for
/// the approval, and an artifact without one holds no address.
#[cfg(feature = "server")]
#[test]
fn nothing_that_can_send_is_made_without_an_approval() {
    let operator = Operator::new();
    let dir = project();
    let root = dir.path();
    let secret = |root: &Path, args: &[&str], trust: Option<&str>| {
        let mut command = Command::new(KIT);
        command
            .args(args)
            .current_dir(root)
            .env("GATEWAY_KEY", "synthetic-credential-7f3a");
        match trust {
            Some(trust) => command.env("AIV_TRUST_FILE", trust),
            None => command.env_remove("AIV_TRUST_FILE"),
        };
        let out = command.output().unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    let trust = operator.file("trust");
    let out = operator.dir.path().join("out");
    let commands = [
        &["build"][..],
        &["bundle", ".", "--out", out.to_str().unwrap()],
        &["run"],
        &SEND,
    ];
    // Where keys are trusted, a double is no exception.
    for args in commands {
        held(secret(root, args, Some(&trust)), "U011");
    }
    edit(root, FORM, ": localhost", ": pay.example.test");
    edit(root, FORM, "test_loopback: true", "test_loopback: false");
    seal(root);
    for args in commands {
        held(secret(root, args, None), "trusts no key");
        held(secret(root, args, Some(&trust)), "0 of 1 approvals");
        assert!(!root.join("build").exists() && !out.exists(), "{args:?}");
    }
    operator.sign(root, "alice");
    assert!(secret(root, &["build"], Some(&trust)).0);
    held(secret(root, &["build"], None), "trusts no key");
    // A real place is recorded under an approval and with a recorder's key.
    // Both are missing here before any name is looked up.
    let record = [
        "contract",
        "record",
        "gateway.search.one",
        "--input",
        "delivery=t-1",
    ];
    held(secret(root, &record, None), "trusts no key");
    held(
        secret(root, &record, Some(&trust)),
        "a trusted recorder records, with --key",
    );
    let file = operator.file("alice");
    let alice = [&record[..], &["--key", &file]].concat();
    held(secret(root, &alice, Some(&trust)), "does not list this key");
}

/// Every command that reads a project calls it fine or not by one rule.
#[test]
fn no_command_calls_a_contradicted_contract_fine() {
    let dir = project();
    let root = dir.path();
    edit(root, SHAPE, "set Status claimed", "set Status");
    let out = tempdir().unwrap();
    let out = out.path().join("out");
    let mut commands = vec![
        vec!["check"],
        vec!["build"],
        vec!["run"],
        vec!["inspect", "--json"],
        vec!["evidence"],
        vec!["repair"],
        vec!["ticket", "adapter.charge"],
        vec!["discover", "adapter.charge"],
        vec!["describe", "adapter.charge"],
        vec!["context", "adapter"],
    ];
    if cfg!(feature = "server") {
        commands.push(vec!["bundle", ".", "--out", out.to_str().unwrap()]);
        commands.push(vec!["deploy", ".", "--postgres", "payments", "--dry-run"]);
        commands.push(SEND.to_vec());
    }
    for args in commands {
        let (ok, said) = environment(root, &args, None);
        assert!(!ok && said.contains("U005"), "{args:?} {said}");
    }
}

/// An operator can still look while a change waits.
#[cfg(feature = "server")]
#[test]
fn looking_at_the_queue_needs_no_approval() {
    let dir = project();
    edit(dir.path(), FORM, ": localhost", ": pay.example.test");
    edit(
        dir.path(),
        FORM,
        "test_loopback: true",
        "test_loopback: false",
    );
    held(environment(dir.path(), &SEND, None), "U006");
    let status = [&SEND[..], &["--status"]].concat();
    let (ok, said) = environment(dir.path(), &status, None);
    assert!(
        !ok && !said.contains("U006") && !said.contains("U011"),
        "{said}"
    );
}

#[test]
fn a_destination_has_one_declaration_and_the_folder_holds_only_contracts() {
    // Beside contracts, aiv.toml declares no destination, of this name or another.
    for name in ["gateway", "other"] {
        let dir = project();
        let table = format!("\n[outbound.{name}]\nhost = 'pay.example.test'\n");
        fs::write(
            dir.path().join("aiv.toml"),
            format!("{}{table}", FILES[0].1),
        )
        .unwrap();
        let message = said(dir.path(), "U000");
        assert!(
            message.starts_with(&format!("aiv.toml · [outbound.{name}] · ")),
            "{message}"
        );
    }

    // The folder says what a file is. A file elsewhere, or of another kind, is
    // no contract, and no line of a file can say otherwise.
    for file in [
        "notes.md",
        "gateway.form",
        "inbound/hooks.form",
        "outbound/gateway.charge.form",
        "outbound/gateway.contract",
        "outbound/2gateway.form",
        "outbound/call/gateway.form",
        "outbound/call/gateway.shape",
        "outbound/call/gateway.a.b.form",
    ] {
        let dir = project();
        let path = dir.path().join("contracts").join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "notes").unwrap();
        let message = said(dir.path(), "U000");
        let at = file.strip_suffix("/hooks.form").unwrap_or(file);
        assert!(
            message.starts_with(&format!("contracts/{at} · ")),
            "{message}"
        );
    }
    let dir = project();
    fs::copy(dir.path().join(CHARGE), dir.path().join(FORM)).unwrap();
    placed(dir.path(), "U002", FORM, 1, "method");
    let dir = project();
    edit(dir.path(), CHARGE, "method:", "form call\nmethod:");
    placed(dir.path(), "U002", CHARGE, 1, "form");

    // Each file of a destination needs the others.
    for (gone, code) in [(FORM, "U000"), (SHAPE, "U000"), (CHARGE, "U004")] {
        let dir = project();
        fs::remove_file(dir.path().join(gone)).unwrap();
        issue(dir.path(), code);
    }
    // Without any of them the import has no destination, as in Edition 4.
    let dir = project();
    fs::remove_dir_all(dir.path().join("contracts")).unwrap();
    issue(dir.path(), "N102");
}

/// The example itself. Its recordings come from the synthetic provider of the
/// tests, through `aivk contract record`.
#[test]
fn the_example_rests_on_its_recordings() {
    let dir = tempdir().unwrap();
    let example = Path::new("../../examples/gateway");
    for folder in ["", "src", "samples", "contracts/outbound"] {
        fs::create_dir_all(dir.path().join(folder)).unwrap();
        for entry in fs::read_dir(example.join(folder)).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_file() {
                let to = dir.path().join(folder).join(entry.file_name());
                fs::copy(entry.path(), to).unwrap();
            }
        }
    }
    let out = kit(&["check", "--json"], dir.path());
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        report["contracts"]["gateway"]["claims"],
        json!(["Status.failed", "charge.refuse 400"])
    );
    assert_eq!(report["contracts"]["gateway"]["unsealed"], json!([]));
    assert!(fill(dir.path()).starts_with("Unchanged"));
    assert!(seal(dir.path()).starts_with("Unchanged"));
}

/// A refusal says what is wrong. It never hands out the approval that clears it.
#[test]
fn no_refusal_names_its_own_way_past() {
    let mut refusals = Vec::new();
    for (code, file, from, to) in [
        ("U005", CHARGE, "200 claimed", "200"),
        ("U005", SHAPE, "set Status claimed", "set Status"),
        ("U006", FORM, ": localhost", ": pay.example.test"),
        ("U006", SEAL, "  host localhost", "  host pay.example.test"),
        ("U007", SAMPLES, "\"id\":\"ch_3f3\"", "\"id\":\"ch_3f4\""),
        ("U009", SAMPLES, "origin = \"written\"\n", ""),
    ] {
        let dir = project();
        edit(dir.path(), file, from, to);
        refusals.push(issue(dir.path(), code));
    }
    let dir = project();
    fs::remove_file(dir.path().join(SEAL)).unwrap();
    refusals.push(issue(dir.path(), "U006"));
    for refusal in refusals {
        let text = refusal.to_string();
        for way in ["contract seal", "--expect", "origin =", "mark it"] {
            assert!(!text.contains(way), "{way} · {text}");
        }
        let mut words = text.split(|c: char| !c.is_ascii_hexdigit());
        assert!(words.all(|word| word.len() < 32), "{text}");
        let code = refusal["code"].as_str().unwrap();
        let card = Command::new(KIT)
            .args(["teach", "--error", code])
            .output()
            .unwrap();
        let card = String::from_utf8_lossy(&card.stdout).to_string();
        assert!(!card.contains("contract seal"), "{card}");
    }
}

/// Contract projects compare a declaration with a reply in the same code as any
/// other project, with its limits on size, headers and an empty file.
#[test]
fn samples_of_a_contract_meet_the_same_comparison() {
    let declined = "\"error\":{\"type\":\"card_error\"";
    for (from, to, why) in [
        (
            "[charge.declined]\n",
            "[charge.declined]\nheaders = { content-encoding = \"gzip\" }\n",
            "charge.declined",
        ),
        (
            "amount=1250&currency=eur",
            "currency=eur",
            "charge.succeeded",
        ),
        (
            declined,
            "\"error\":{\"kind\":\"card_error\"",
            "charge.declined",
        ),
    ] {
        let dir = project();
        edit(dir.path(), SAMPLES, from, to);
        let message = said(dir.path(), "N104");
        assert!(message.contains(why), "{message}");
    }
    for text in ["", "# [charge.failed]\n"] {
        let dir = project();
        fs::write(dir.path().join(SAMPLES), text).unwrap();
        assert!(said(dir.path(), "N104").contains("Record at least one reply"));
    }
}
