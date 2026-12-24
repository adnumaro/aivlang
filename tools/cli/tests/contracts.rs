//! Contract files. The Kit writes a form from its definition and refuses a
//! hole or any change to it. Aiv types declare the provider's data, and the form
//! says where a value is that its name does not find. A recording shows each
//! statement about the provider, or it is a claim and the seal lists it. A seal
//! holds what an operator approved. No socket is opened. `outbound_tls` and
//! `delivery_postgres` run the live outcomes from the same kinds of file.
// Only the server Kit has the queue, so another one leaves some of these unused.
#![cfg_attr(not(feature = "server"), allow(dead_code))]
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const FORM: &str = "contracts/outbound/gateway.aivf";
const TYPES: &str = "contracts/outbound/gateway.aivl";
const SEAL: &str = "contracts/outbound/gateway.seal";
const SAMPLES: &str = "samples/gateway.toml";

macro_rules! files {
    ($($file:literal from $source:literal),*) => {
        [$(($file, include_str!($source))),*]
    };
}
/// How many files a build left. The Kit keeps its record of the last check there too.
fn left(root: &Path) -> usize {
    let Ok(files) = fs::read_dir(root.join("build")) else {
        return 0;
    };
    let names = files.map(|file| file.unwrap().file_name());
    names.filter(|name| name != ".checked").count()
}

/// The gateway example before anybody recorded its provider.
const FILES: [(&str, &str); 7] = files![
    "aiv.toml" from "../../../examples/gateway/aiv.toml",
    "src/payment.aivl" from "../../../examples/gateway/src/payment.aivl",
    "src/domain.aivl" from "../../../examples/gateway/src/domain.aivl",
    "src/adapter.aivl" from "../../../examples/gateway/src/adapter.aivl",
    "samples/gateway.toml" from "contracts/gateway.toml",
    "contracts/outbound/gateway.aivl" from "contracts/outbound/gateway.aivl",
    "contracts/outbound/gateway.seal" from "contracts/outbound/gateway.seal"
];

/// Its form. Only the Kit writes one, so the tests change it through the Kit.
const FORMS: &[u8] = include_bytes!("contracts/outbound/gateway.aivf");

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    for name in ["src", "samples", "contracts/outbound"] {
        fs::create_dir_all(dir.path().join(name)).unwrap();
    }
    for (file, text) in FILES {
        fs::write(dir.path().join(file), text).unwrap();
    }
    fs::write(dir.path().join(FORM), FORMS).unwrap();
    dir
}

/// Fill fields as an author does, in one command.
#[track_caller]
fn set(root: &Path, values: &[&str]) {
    let out = kit(
        &[&["form", "outbound/gateway"], values, &["--project"]].concat(),
        root,
    );
    assert!(out.status.success(), "{values:?} {out:?}");
}

/// Every field of the form with its value.
fn listed(root: &Path) -> String {
    let out = kit(&["form", "--file"], &root.join(FORM));
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// Change a text, or fill the fields that `to` names, with | between them.
#[track_caller]
fn edit(root: &Path, file: &str, from: &str, to: &str) {
    if file == FORM {
        return set(root, &to.split('|').collect::<Vec<_>>());
    }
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
    let line = Some(line).filter(|line| *line > 0);
    let at = line.map_or(String::new(), |line| format!("line {line} · "));
    let field_at = if field.is_empty() {
        String::new()
    } else {
        format!("{field} · ")
    };
    let start = format!("{file} · {at}{field_at}");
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

#[test]
fn a_new_form_does_not_build_until_it_is_filled() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("shop");
    assert!(kit(&["new"], &root).status.success());
    // What an author has not given yet is open, and `check` names each field.
    set(&root, &["port=8443"]);
    let message = placed(&root, "U001", FORM, 0, "host");
    assert!(message.contains("It takes lowercase.dns.name"), "{message}");
    let open = places(&issue(&root, "U001"));
    assert_eq!(open.iter().filter(|at| at.starts_with(FORM)).count(), 9);
    // The types are the author's, so the Kit writes none and says that they miss.
    assert_eq!(open.iter().filter(|at| at.starts_with(TYPES)).count(), 1);
    assert!(!root.join(TYPES).exists());
    for (name, why) in [
        ("a.b.c", "Name a form by its folder and its name, as outbound/gateway."),
        ("outbound/Gateway", "Name a form"),
        ("gateway", "aivk form outbound/gateway is one."),
        ("inbound/gateway", "The folders are outbound."),
        (FORM, "This one is outbound/gateway."),
        ("outbound/gateway.Charge", "gateway.aivl declares no Charge."),
    ] {
        let out = kit(&["form", name, "--project"], &root);
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(why),
            "{out:?}"
        );
    }

    // An operator can approve a draft, because the first recording needs an
    // approved place and comes before anybody knows the reply. Nothing builds.
    let given = [
        "host=localhost",
        "timeout_ms=3000",
        "max_bytes=16384",
        "secret_env=GATEWAY_KEY",
        "test_loopback=true",
        "body=form",
        "fixed=gateway-version \"2026-11-01\"",
        "keep=request-id",
        "error=ApiError",
        "charge.method=POST",
        "charge.path=/v1/charges",
        "charge.refuse=400, 402",
        "search.method=GET",
        "search.path=/v1/charges?delivery={delivery}",
        "search.reply=Page",
        "search.accept=200",
        "search.refuse=none",
    ];
    set(&root, &given);
    let (_, types) = FILES.iter().find(|(name, _)| *name == TYPES).unwrap();
    let sends = |line: &&str| {
        !["Status", "Charge ", "Page", "ApiError"]
            .iter()
            .any(|n| line.contains(n))
    };
    let draft: Vec<_> = types.lines().filter(sends).collect();
    let draft = draft.join("\n") + "\n";
    fs::write(root.join(TYPES), &draft).unwrap();
    let sealed = seal(&root);
    let open = format!("Not complete, so nothing builds yet · {FORM} · error");
    assert!(sealed.contains(&open), "{sealed}");
    let all = places(&issue(&root, "U001"));
    assert!(all.contains(&format!("{FORM} · charge.reply")), "{all:?}");
    // A filled form still waits for the types of what comes back.
    set(&root, &["charge.reply=Charge", "charge.accept=200"]);
    let missing = placed(&root, "U001", FORM, 0, "error");
    assert!(missing.contains("declares no ApiError yet"), "{missing}");
    fs::remove_file(root.join(TYPES)).unwrap();
    let missing = said(&root, "U001");
    assert!(missing.contains("It declares, as Aiv types,"), "{missing}");
}

#[cfg(feature = "server")]
#[test]
fn filled_contracts_report_what_the_manifest_reported() {
    let dir = project();
    let out = kit(&["check"], dir.path());
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("8 outbound samples"));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("Unsealed"));
    // aiv.toml can declare the same destination. Only the names that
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
    assert_eq!(
        gateway.remove("constructors"),
        Some(json!({"Status.failed":"Failed","Status.succeeded":"Succeeded"}))
    );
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

/// A round costs an author more than a sentence. One answer says everything
/// that is wrong with what was given, and points at the item and the character.
/// These are mistakes of a pilot author, who needed five checks for them in
/// aiv.toml.
#[test]
fn one_answer_points_at_every_mistake() {
    let dir = project();
    let root = dir.path();
    let wrong = |given: &[&str]| {
        let out = kit(&[&["form"], given, &["--project"]].concat(), root);
        assert!(!out.status.success(), "{out:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    let given = [
        "outbound/gateway",
        "host=https://localhost",
        "secret_env=gateway-key",
        "fixed=Gateway-Version \"2026-11-01\"",
    ];
    let more = ["charge.path=/v1/charges#pay", "charge.refuse=400, 4xx"];
    let said = wrong(&[&given[..], &more].concat());
    for part in [
        "host · Character 6 is ':'. Write the name alone",
        "secret_env · Character 1 is no uppercase letter",
        "fixed · Item 1, character 1 is 'G'. ",
        "path · Character 12 is '#'. A path holds letters",
        "refuse · Item 2 is no whole number in 400..599.",
    ] {
        assert!(said.contains(part), "{part} · {said}");
    }
    assert!(!said.contains("gateway-key"), "{said}");
    // Nothing wrong was written, and one check says the rest at once.
    assert_eq!(fs::read(root.join(FORM)).unwrap(), FORMS);
    edit(root, TYPES, "order Order", "order String");
    edit(root, TYPES, "id String", "id Result(String)");
    edit(
        root,
        TYPES,
        "amount Int, currency",
        "amount Float, currency",
    );
    // The compiler's own words come with the limits of the host.
    let issue = issue(root, "T001");
    let all = issue["details"]["all"].as_array().unwrap();
    let all: Vec<_> = all.iter().map(|one| (&one["code"], &one["line"])).collect();
    let line = json!(5);
    assert_eq!(all, [(&json!("T001"), &line), (&json!("U004"), &line)]);
    // What a check would refuse where it stands, a fill refuses too, and what
    // one field needs from another is named where it is missing.
    let dir = project();
    let root = dir.path();
    let wrong = |given: &[&str]| {
        let out = kit(&[&["form"], given, &["--project"]].concat(), root);
        assert!(!out.status.success(), "{out:?}");
        assert_eq!(fs::read(root.join(FORM)).unwrap(), FORMS);
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let missing = wrong(&["outbound/gateway", "error=none"]);
    assert!(
        missing.starts_with("outbound/gateway · Nothing was written. ")
            && missing.contains("A call lists refuse, so name the record"),
        "{missing}"
    );
    let undeclared = wrong(&[
        "outbound/gateway",
        "search.path=/v1/charges/{id}?delivery={delivery}",
    ]);
    assert!(
        undeclared.contains("search.path · {id} is no input of this call."),
        "{undeclared}"
    );
    let mut others = Vec::new();
    for value in [
        "fixed=x-a \"b\\r\\nc: d\"",
        "fixed=x-a \"\"",
        "charge.path=/{}",
        "charge.path=/v1/{amount}",
        "charge.path=/v1/{key}",
        "search.path=/v1/{delivery}?d={delivery}",
        "charge.accept=200, 200",
        "charge.inputs=Other",
        "charge.inputs=none",
        "charge.method=GET",
        "charge.reply=Status",
        "charge.reply=Float",
        "Status.Succeeded=failed",
        "ChargeInput.key=header host",
        "ChargeInput.key=header gateway-version",
        "ChargeInput.key={key}",
        "ChargeInput.amount=header x-amount",
        "ChargeInput.delivery=metadata",
        "Charge.order=header x-order",
        "Charge.gone=a.b",
        "type.path=/",
        "charge_.b.c=/",
        "host=pay.example.test",
        "test_loopback=false",
    ] {
        let said = wrong(&["outbound/gateway", value]);
        let name = value.split('=').next().unwrap();
        assert!(
            said.starts_with("outbound/gateway · Nothing was written. "),
            "{said}"
        );
        // Whoever gave it finds its name in the reason, or what it does not fit.
        let other = match value {
            "charge.path=/v1/{key}" => "ChargeInput.key · The path",
            "charge.method=GET" => "This call sends no body.",
            _ => name,
        };
        others.extend((!said.contains(other)).then(|| format!("{value}: {said}")));
    }
    assert!(others.is_empty(), "{}", others.join("\n"));
    // A part of a form is no place to write, so a name has one spelling.
    let said = wrong(&["outbound/gateway.charge", "path=/v1"]);
    assert!(
        said.contains("Write aivk form outbound/gateway charge.path=.."),
        "{said}"
    );
    // The good ones of a command wait for the others.
    let mixed = [
        "form",
        "outbound/gateway",
        "port=99999",
        "keep=none",
        "body=xml",
        "timeout_ms=4000",
        "--project",
    ];
    let out = kit(&mixed, root);
    let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    assert!(!out.status.success(), "{said}");
    assert!(
        said.starts_with("outbound/gateway · Nothing was written. "),
        "{said}"
    );
    assert!(!said.contains("timeout_ms ·"), "{said}");
    assert_eq!(fs::read(root.join(FORM)).unwrap(), FORMS);
    for part in ["· port · ", "  body · "] {
        assert!(said.contains(part), "{said}");
    }
    // A file of types holds no value.
    refused(TYPES, "Status = ", "host = 1\nStatus = ", "U004", 4, "");
}

/// What a fresh author met and could not explain on 22 December 2026.
#[test]
fn a_refusal_says_what_a_fresh_author_asked() {
    // One value in two places of a request.
    let dir = project();
    let twice = [
        "form",
        "outbound/gateway",
        "SearchInput.delivery=header x-delivery",
        "--project",
    ];
    let twice = String::from_utf8(kit(&twice, dir.path()).stderr).unwrap();
    assert!(twice.contains("a value goes to one place"), "{twice}");
    // A key of the provider can have the name of a place.
    for key in ["path", "header", "at"] {
        let dir = project();
        set(dir.path(), &[&format!("Charge.order={key}")]);
        assert!(!said(dir.path(), "N104").contains("U004"), "{key}");
    }
    // Another port, and the recordings stay behind.
    let dir = project();
    let root = dir.path();
    record(root, "charge.succeeded", "localhost:8443");
    fill(root);
    set(root, &["port=8444"]);
    let (ok, moved) = environment(root, &["check"], None);
    assert!(
        ok && moved.contains(
            "· 15 without a recording of this place, because the recordings are of localhost:8443: "
        ),
        "{moved}"
    );
    // A type that no recording of the new port shows. Back at the old one it is
    // wrong, and that is no fault of the port.
    edit(
        root,
        TYPES,
        "amount Int, currency String, order String",
        "amount Bool, currency String, order String",
    );
    let out = kit(&["form", "outbound/gateway", "port=8443", "--project"], root);
    let back = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    let start = "outbound/gateway · 24 of 24 filled.\n";
    assert!(out.status.success() && back.starts_with(start), "{back}");
    assert!(
        back.contains(" · Charge.amount · charge.succeeded has an Int"),
        "{back}"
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

const CATALOGUE: &str = "FindInput(ids String)

Found(parts List(Part))
Part(id String, label Result(String, Nil), facts Result(List(Fact), Nil))
Fact(name String, datum Datum)
Datum = Quantity(amount Int) | Note(text String) | Unknown
";

/// What the names of `CATALOGUE` do not say.
const PLACES: [&str; 5] = [
    "Part.id={key}",
    "Datum.by=type",
    "Datum.Quantity.amount=value.amount",
    "Datum.Note=string",
    "Datum.Note.text=value",
];

const READER: &str = r#"main!Http<gateway>,Print =
  result = gateway.find("44469")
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
  Error(_) -> "missing"

each all = case all
  [] -> ""
  [fact, ..rest] -> said(fact) <> each(rest)

said fact Fact = fact.name <> "=" <> datum(fact.datum) <> ","

datum value = case value
  Quantity(amount) -> size(amount)
  Note(text) -> text
  gateway.Unknown -> "?"

size amount =
  amount == 12 -> "twelve"
  _ -> "other"
"#;

/// The catalogue as a project, with one reply that the Kit recorded or that
/// somebody wrote.
fn catalogue(body: &str, recorded: bool) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    for name in ["src", "samples", "contracts/outbound"] {
        fs::create_dir_all(root.join(name)).unwrap();
    }
    let sample = format!(
        "[find.two]\norigin = \"written\"\nexpect = \"Answered\"\nstatus = 200\nbody = '{body}'\n"
    );
    for (file, text) in [
        (
            "aiv.toml",
            "entry = \"main\"\n\n[modules.main]\nimports = [\"aiv/console\"]\nexports = [\"main\"]\ngrants = [\"Print\", \"Http<gateway>\"]\n",
        ),
        ("src/main.aivl", READER),
        (TYPES, CATALOGUE),
        (SAMPLES, sample.as_str()),
    ] {
        fs::write(root.join(file), text).unwrap();
    }
    let given = [
        "host=localhost",
        "port=8443",
        "timeout_ms=5000",
        "max_bytes=16384",
        "secret_env=none",
        "test_loopback=true",
        "body=json",
        "fixed=none",
        "error=none",
        "find.method=GET",
        "find.path=/v1/parts?ids={ids}",
        "find.reply=Found",
        "find.accept=200",
        "find.refuse=none",
    ];
    set(root, &given);
    set(root, &PLACES);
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
fn types_say_what_the_provider_really_sends() {
    let dir = catalogue(PARTS, true);
    let root = dir.path();
    let (ok, said) = environment(root, &["check"], None);
    assert!(ok && said.contains("1 outbound sample"), "{said}");
    // The recording shows every field, so nothing is a claim.
    assert!(!said.contains("Claimed"), "{said}");
    assert!(fill(root).starts_with("Unchanged"));
    // The seal lists the call and the one text that its constructor does not
    // name. What comes back rests on the recording.
    let sealed = seal(root);
    assert!(!sealed.contains("Claimed"), "{sealed}");
    assert!(
        sealed.contains("\n  Datum.Note the text string\n")
            && sealed.contains("\n  Part.id String key\n"),
        "{sealed}"
    );

    // The compiler asks for each alternative.
    for gone in ["  gateway.Unknown -> \"?\"\n", "  Note(text) -> text\n"] {
        let dir = catalogue(PARTS, true);
        edit(dir.path(), "src/main.aivl", gone, "");
        let missing = self::said(dir.path(), "T001");
        assert!(missing.contains("This case lacks rows."), "{missing}");
    }

    // An alternative that only the documentation has is a claim.
    edit(root, TYPES, " | Unknown", " | Unknown | Date(day String)");
    set(root, &["Datum.Date.day=value"]);
    let row = "  gateway.Unknown -> \"?\"\n";
    let date = format!("{row}  Date(day) -> day\n");
    edit(root, "src/main.aivl", row, &date);
    let (ok, said) = environment(root, &["check"], None);
    assert!(
        ok && said.contains("2 without a recording: Datum.date, Datum.date.day String at value"),
        "{said}"
    );

    // The value beside a key can be a text or a list.
    let more = PARTS.replace(
        "\"label\":",
        "\"names\":{\"en\":\"Bolt\",\"de\":\"Bolzen\"},\"tags\":{\"use\":[\"a\",\"b\"],\"9\":[]},\"label\":",
    );
    let dir = catalogue(&more, true);
    let root = dir.path();
    let label = "label Result(String, Nil)";
    let with = format!("{label}, names Result(List(Name), Nil), tags Result(List(Tag), Nil)");
    edit(root, TYPES, label, &with);
    let own = "Name(language String, text String)\nTag(kind String, words List(String))\n";
    edit(root, TYPES, "\nFact(", &format!("\n{own}Fact("));
    let keys = [
        "Name.language={key}",
        "Name.text={value}",
        "Tag.kind={key}",
        "Tag.words={value}",
    ];
    set(root, &keys);
    let (ok, said) = environment(root, &["check"], None);
    assert!(ok && !said.contains("Claimed"), "{said}");
    edit(root, TYPES, "text String)\nTag(", "text Int)\nTag(");
    let wrong = placed(root, "U005", FORM, 0, "Name.text");
    assert!(
        wrong.contains("find.two has a String, and this field is Int."),
        "{wrong}"
    );

    // Declared from the documentation, and recorded later.
    let known = PARTS.replace(
        ",{\"name\":\"origin\",\"datum\":{\"type\":\"unknown\"}}",
        "",
    );
    let dir = catalogue(&known, false);
    let claims = |dir: &TempDir| {
        let (ok, said) = environment(dir.path(), &["check"], None);
        assert!(ok, "{said}");
        let note = said.lines().find(|line| line.starts_with("Claimed"));
        note.unwrap_or("").to_owned()
    };
    assert!(
        claims(&dir).contains(" 13 without a recording: "),
        "{}",
        claims(&dir)
    );
    record(dir.path(), "find.two", "localhost:8443");
    assert_eq!(
        claims(&dir),
        "Claimed · gateway · 1 without a recording: Datum.unknown"
    );
}

/// After a recording the Kit says what arrived and writes each place that it can
/// find. The author names things, and decides only what no recording can show.
#[test]
fn a_recording_fills_the_places_that_it_shows() {
    let dir = catalogue(PARTS, true);
    let root = dir.path();
    let form = |args: &[&str]| {
        let out = kit(&[&["form"], args, &["--project"]].concat(), root);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    // Nobody has declared the reply. The Kit prints what it could be, and drops the
    // places of types that nobody has or waits for.
    let (inputs, _) = CATALOGUE.split_once("\n\n").unwrap();
    fs::write(root.join(TYPES), inputs).unwrap();
    let said = fill(root);
    assert!(said.starts_with("Datum.Note=string · dropped, the types have no such name.\n"));
    let found = "Found is not declared. Keep what the program reads of find.two, in contracts/outbound/gateway.aivl:\nFound(batch String, parts List(Parts))\nThe keys of parts look like data.";
    assert!(said.contains(found), "{said}");
    assert!(form(&["outbound/gateway.Found"]).starts_with(found));
    // What no type can hold is named and not left out in silence.
    let odd = PARTS.replacen("\"b-1\"", "12.5,\"none\":{},\"a b\":1", 1);
    let other = catalogue(&odd, true);
    fs::write(other.path().join(TYPES), inputs).unwrap();
    let said = fill(other.path());
    assert!(
        said.contains("\nFound(parts List(Parts))\nNo type fits: \"a b\" Int, batch a number with a fraction, none an empty object\n"),
        "{said}"
    );
    // A draft may lack a type, and a wrong one is still no crash of the Kit.
    let float = format!("{inputs}\nFound(price Float)\n");
    fs::write(root.join(TYPES), float).unwrap();
    for command in ["fill", "seal"] {
        let out = kit(&["contract", command, "gateway"], root);
        let said = String::from_utf8(out.stderr).unwrap();
        let start = format!("U004 · {TYPES} · line 2 · Found.price · The type of a field is ");
        assert!(said.starts_with(&start), "{said}");
    }
    // Each type uncovers the next one.
    let own = "Found(parts List(Part))\nPart(id String, facts Result(List(Fact), Nil))\n";
    fs::write(root.join(TYPES), format!("{inputs}\n{own}")).unwrap();
    set(root, &["Part.id={key}"]);
    let said = fill(root);
    assert!(said.contains("\nFact(datum_type String, "), "{said}");
    assert!(
        form(&["outbound/gateway.Part"])
            .ends_with("Not read by Part · label Result(String, Nil), missing Result(Bool, Nil)\n")
    );

    // A text that every object has and that names each constructor, a value
    // under its only key of that name, and a text that is spelled another way.
    let quoted = PARTS
        .replace("\"unknown\"", "\"un-known\"")
        .replace("\"string\"", "\"note\"");
    let dir = catalogue(&quoted, true);
    let root = dir.path();
    let (types, _) = CATALOGUE.split_once("Datum = ").unwrap();
    let datum = "Datum = Quantity(amount Int) | Note(value String) | UnKnown\n";
    fs::write(root.join(TYPES), format!("{types}{datum}")).unwrap();
    edit(root, "src/main.aivl", "gateway.Unknown", "UnKnown");
    edit(root, "src/main.aivl", "outbound.Unknown", "Unknown");
    fs::remove_file(root.join(FORM)).unwrap();
    let given = [
        "host=localhost",
        "port=8443",
        "timeout_ms=5000",
        "max_bytes=16384",
        "secret_env=none",
        "test_loopback=true",
        "body=json",
        "fixed=none",
        "error=none",
        "find.method=GET",
        "find.path=/v1/parts?ids={ids}",
        "find.reply=Found",
        "find.accept=200",
        "find.refuse=none",
    ];
    // Without the place of its key a list is not what the recording has. That is no
    // fault of these values, so they stand, and the answer says what is left.
    let out = kit(
        &[&["form", "outbound/gateway"], &given[..], &["--project"]].concat(),
        root,
    );
    let left = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    assert!(
        out.status.success() && left.contains("17 of 17 filled.\n"),
        "{left}"
    );
    assert!(
        left.contains(" · Written, but nothing builds until ")
            && left.contains(" · Found.parts · find.two has an object"),
        "{left}"
    );
    set(root, &["Part.id={key}"]);
    // A form has what somebody gives and nothing else. The Kit says what more a
    // recording shows, and takes it when somebody asks.
    assert!(!listed(root).contains("Datum"));
    let out = kit(&["form", "outbound/gateway", "port=8443", "--project"], root);
    let offered = String::from_utf8(out.stdout).unwrap();
    let offer = "\nA recording shows more. aivk contract fill gateway takes Datum.by=type.\n";
    assert!(offered.contains(offer), "{offered}");
    let said = fill(root);
    let start = format!("Filled {FORM} from 1 recording:\nDatum.Quantity.amount=value.amount");
    assert!(said.starts_with(&start), "{said}");
    let places = || {
        let out = kit(&["form", "outbound/gateway", "--project"], root);
        String::from_utf8(out.stdout).unwrap()
    };
    // Whoever gave a place, the Kit says which recording shows it. The file alone
    // knows of no recording.
    let shown = places();
    for line in [
        "\nDatum.Quantity.amount=value.amount · shown by find.two\n",
        "\nDatum.UnKnown=un-known · shown by find.two\n",
        "\nDatum.by=type · shown by find.two\n",
        "\nPart.id={key} · shown by find.two\n",
    ] {
        assert!(shown.contains(line), "{shown}");
        let (alone, _) = line.split_once(" · ").unwrap();
        assert!(listed(root).contains(&format!("{alone}\n")));
    }
    let (ok, said) = environment(root, &["check"], None);
    assert!(ok && !said.contains("Claimed"), "{said}");
    // One set of values has one file, whoever gave them and in whatever order.
    let taken = fs::read(root.join(FORM)).unwrap();
    let rows = listed(root);
    let mut rows: Vec<_> = rows.lines().collect();
    rows.reverse();
    fs::remove_file(root.join(FORM)).unwrap();
    set(root, &rows);
    assert_eq!(fs::read(root.join(FORM)).unwrap(), taken);
    // Another reply under the same name is another recording.
    let replies = fs::read_to_string(root.join(SAMPLES)).unwrap();
    let three = replies.replace("[find.two]", "[find.three]");
    fs::write(root.join(SAMPLES), three).unwrap();
    assert!(places().contains("\nDatum.by=type · shown by find.three\n"));
    fs::write(root.join(SAMPLES), "").unwrap();
    assert!(places().contains("\nDatum.by=type\n"), "{}", places());
    fs::write(root.join(SAMPLES), replies).unwrap();
    // A name that the types do not have is wrong until it goes.
    edit(root, TYPES, " | UnKnown", "");
    let gone = crate::said(root, "U002");
    assert!(
        gone.contains("Datum.UnKnown · There is no such name."),
        "{gone}"
    );
    let out = kit(&["contract", "fill", "gateway"], root);
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.contains("Datum.UnKnown=un-known · dropped"), "{said}");
    assert!(!listed(root).contains("UnKnown"), "{}", listed(root));
}

/// A reply that does not fit is refused where somebody said it, with what the
/// reply has there. A value of the reply appears only as a text to declare.
#[test]
fn a_reply_that_does_not_fit_names_the_field() {
    let types =
        |from: &'static str, to: &'static str| move |root: &Path| edit(root, TYPES, from, to);
    // A fill takes no value that a recording contradicts under its name, so that one
    // is written as somebody with a script does it.
    let given = |value: &'static str| {
        move |root: &Path| {
            let (name, value) = value.split_once('=').unwrap();
            let out = kit(
                &["form", "outbound/gateway", &format!("{name}={value}"), "--project"],
                root,
            );
            let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
            if out.status.success() {
                assert!(said.contains("\nU005 · 1 open, first "), "{said}");
                return;
            }
            assert!(
                said.starts_with("outbound/gateway · Nothing was written. "),
                "{said}"
            );
            forge(root, |whole| {
                let places = whole["places"].as_array_mut().unwrap();
                let one = places.iter().position(|one| one["name"] == name).unwrap();
                // The usual place stands in no form.
                match name.ends_with(&format!(".{value}")) {
                    true => drop(places.remove(one)),
                    false => places[one]["value"] = json!(value),
                }
            });
        }
    };
    type Change = Box<dyn Fn(&Path)>;
    let cases: [(Change, (&str, usize), &str, &str); 6] = [
        (
            Box::new(given("Part.id=id")),
            (TYPES, 3),
            "Found.parts",
            "find.two has an object and no list. If its keys are data, give the field of Part that holds one the place {key}.",
        ),
        (
            Box::new(types("label Result(String, Nil)", "label String")),
            (TYPES, 4),
            "Part.label",
            "find.two has no value at label. Say where it is, as aivk form outbound/gateway Part.label=key.key. If it can be absent, its type is Result(T, Nil).",
        ),
        (
            Box::new(types("amount Int", "amount Bool")),
            (FORM, 0),
            "Datum.Quantity.amount",
            "find.two has an Int, and this field is Bool.",
        ),
        (
            Box::new(types(
                "Found(parts List(Part))",
                "Found(parts List(Part), batch List(String))",
            )),
            (TYPES, 3),
            "Found.batch",
            "find.two has a String, and this field is List(String).",
        ),
        (
            Box::new(types(" | Unknown", "")),
            (TYPES, 6),
            "Datum",
            "find.two has a text that no constructor of it has: \"unknown\".",
        ),
        (
            Box::new(given("Datum.Quantity.amount=amount")),
            (TYPES, 6),
            "Datum.Quantity.amount",
            "find.two has no value at amount. It has value.amount. aivk contract fill gateway takes it.",
        ),
    ];
    for (change, (file, line), field, why) in cases {
        let dir = catalogue(PARTS, true);
        let root = dir.path();
        change(root);
        let said = placed(root, "U005", file, line, field);
        assert!(said.contains(why), "{said}");
        if why.ends_with("takes it.") {
            fill(root);
            assert!(environment(root, &["check"], None).0);
            continue;
        }
        // Filling does not turn a contradiction into a claim.
        let before = (
            fs::read(root.join(FORM)).unwrap(),
            fs::read(root.join(TYPES)).unwrap(),
        );
        let out = kit(&["contract", "fill", "gateway"], root);
        assert!(!out.status.success(), "{out:?}");
        let after = (
            fs::read(root.join(FORM)).unwrap(),
            fs::read(root.join(TYPES)).unwrap(),
        );
        assert!(before == after);
    }
    // The text that chooses is missing, or it is none.
    for gone in ["\"type\":null", "\"kind\":\"unknown\""] {
        let dir = catalogue(&PARTS.replace("\"type\":\"unknown\"", gone), true);
        let said = placed(dir.path(), "U005", TYPES, 5, "Fact.datum");
        assert!(
            said.contains("find.two has no text at type, which says the constructor of Datum."),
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
        let said = said(dir.path(), "N104");
        assert!(said.contains(why) && !said.contains('\u{1b}'), "{said}");
        assert!(!said.contains("44469"), "{said}");
    }
    // With a constructor for any other text the same reply is read, and some
    // providers write an object without entries as a list.
    let colour = colour.replace("col\u{1b}our", "colour");
    for body in [colour.as_str(), r#"{"parts":[]}"#, r#"{"parts":{}}"#] {
        let dir = catalogue(body, false);
        other(dir.path());
        let (ok, said) = environment(dir.path(), &["check"], None);
        assert!(ok, "{said}");
    }
}

/// Give the program any other text of a datum.
fn other(root: &Path) {
    edit(
        root,
        TYPES,
        "Note(text String)",
        "Note(text String) | Other(String)",
    );
    let row = "  Note(text) -> text\n";
    let more = format!("{row}  Other(kind) -> kind\n");
    edit(root, "src/main.aivl", row, &more);
}

/// The types say how far a mismatch reaches: the whole reply, or one item.
#[test]
fn a_type_says_how_far_a_mismatch_reaches() {
    // The third fact has a form that nobody described.
    let mixed = PARTS.replace("\"unknown\"", "\"colour\"");
    let known = |dir: &TempDir| {
        edit(dir.path(), TYPES, " | Unknown", "");
        edit(
            dir.path(),
            "src/main.aivl",
            "  gateway.Unknown -> \"?\"\n",
            "",
        );
        edit(dir.path(), "src/main.aivl", "outbound.Unknown", "Unknown");
    };
    let alone = |dir: &TempDir| {
        edit(
            dir.path(),
            TYPES,
            "facts Result(List(Fact), Nil)",
            "facts Result(List(Result(Fact, Nil)), Nil)",
        );
        for (from, to) in [(
            "  [fact, ..rest] ->",
            "  [Error(_), ..rest] -> \"lost,\" <> each(rest)\n  [Ok(fact), ..rest] ->",
        )] {
            edit(dir.path(), "src/main.aivl", from, to);
        }
    };
    // Without a word about it, one item refuses the reply.
    let dir = catalogue(&mixed, true);
    known(&dir);
    placed(dir.path(), "U005", TYPES, 6, "Datum");

    // The program receives an error in its place, and the check counts it.
    alone(&dir);
    let root = dir.path();
    let (ok, said) = environment(root, &["check"], None);
    let lost = "Part.facts · 1 of 3 recorded items arrive as Error(Nil). In find.two, Datum has no constructor for \"colour\".";
    assert!(
        ok && said.contains(&format!("\nLost · gateway · {lost}")),
        "{said}"
    );
    assert!(!said.contains("Claimed"), "{said}");
    let (_, said) = environment(root, &["check", "--json"], None);
    let report: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(report["contracts"]["gateway"]["lost"], json!([lost]));
    // An approver reads it, as every value that nobody described.
    let lost = "\n  Part.facts Result(List(Result(Fact, Nil)), Nil)\n";
    assert!(seal(root).contains(lost));
    other(root);
    assert!(seal(root).contains("  Datum · Not in the seal: by type or Other.\n"));
    // The compiler asks what happens to a lost item.
    edit(
        root,
        "src/main.aivl",
        "  [Error(_), ..rest] -> \"lost,\" <> each(rest)\n",
        "",
    );
    assert!(self::said(root, "T001").contains("[Error(_), ..]"));

    // It is no way to pass with a wrong type: something has to fit.
    let dir = catalogue(&mixed, true);
    known(&dir);
    alone(&dir);
    edit(dir.path(), TYPES, "name String", "name Int");
    let wrong = placed(dir.path(), "U005", TYPES, 4, "Part.facts");
    assert!(wrong.contains("find.two has 3 of these and none fits. In the first, Fact.name has a String, and this field is Int."), "{wrong}");
    assert!(
        !kit(&["contract", "fill", "gateway"], dir.path())
            .status
            .success()
    );

    // An entry can be lost too, and an item that is null.
    for gone in ["null", "\"gone\""] {
        let odd = PARTS.replace("{\"missing\":true}", gone);
        let dir = catalogue(&odd, true);
        let whole = placed(dir.path(), "U005", TYPES, 3, "Found.parts");
        assert!(
            whole.contains("find.two has an entry that is no object, and Part reads one."),
            "{whole}"
        );
        edit(
            dir.path(),
            TYPES,
            "parts List(Part)",
            "parts List(Result(Part, Nil))",
        );
        for (from, to) in [(
            "  [part, ..rest] ->",
            "  [Error(_), ..rest] -> listed(rest)\n  [Ok(part), ..rest] ->",
        )] {
            edit(dir.path(), "src/main.aivl", from, to);
        }
        let (ok, said) = environment(dir.path(), &["check"], None);
        assert!(
            ok && said.contains("Found.parts · 1 of 2 recorded items"),
            "{said}"
        );
        // The host's own client agrees about a reply that somebody wrote.
        let dir = catalogue(&odd, false);
        assert!(self::said(dir.path(), "N104").contains("the host decodes Unknown(Unexpected)"));
    }
}

/// The provider adds a form, and somebody declares it. Every place that decides
/// by the type has to ask what it means, so no row answers for it in advance.
#[test]
fn no_row_answers_for_a_form_that_the_provider_adds() {
    let old =
        "  Quantity(amount) -> size(amount)\n  Note(text) -> text\n  gateway.Unknown -> \"?\"\n";
    let body = "  [fact, ..rest] -> said(fact) <> each(rest)\n";
    let try_ = |from: &str, to: &str| {
        let dir = catalogue(PARTS, true);
        let named = "\nnamed _value Datum = \"?\"\n\nsize amount =\n";
        edit(dir.path(), "src/main.aivl", "\nsize amount =\n", named);
        edit(dir.path(), "src/main.aivl", from, to);
        let (ok, said) = environment(dir.path(), &["check", "--json"], None);
        let report: Value = serde_json::from_str(&said).unwrap();
        let code = report["code"].as_str().unwrap_or("").to_owned();
        assert_eq!(ok, code.is_empty(), "{said}");
        (code, said)
    };
    // What a row takes today is named, whatever stands around it.
    let quantity = "Quantity(_)";
    let unknown = "gateway.Unknown";
    let both = "Quantity(_), gateway.Unknown";
    for (from, to, open) in [
        (old, "  Note(text) -> text\n  _ -> \"?\"\n", both),
        (old, "  Note(text) -> text\n  other -> named(other)\n", both),
        (
            old,
            "  Note(text) | Note(text) -> text\n  _ -> \"?\"\n",
            both,
        ),
        (
            old,
            "  Note(\"zinc\") -> \"zinc\"\n  _ -> \"?\"\n",
            "Quantity(_), Note(_), gateway.Unknown",
        ),
        // Each one is named, and the row still takes the next one.
        (
            old,
            "  Quantity(12) -> \"twelve\"\n  Note(text) -> text\n  gateway.Unknown -> \"?\"\n  _ -> \"other\"\n",
            quantity,
        ),
        // Inside a list and a record, also where the row takes the whole.
        (
            body,
            "  [Fact(datum: Note(text), ..), ..rest] -> text <> each(rest)\n  [Fact(..), ..rest] -> each(rest)\n",
            both,
        ),
        (
            body,
            "  [Fact(datum: Note(text), ..), ..rest] -> text <> each(rest)\n  [_, ..rest] -> each(rest)\n",
            both,
        ),
        (
            body,
            "  [Fact(datum: Note(text), ..)] -> text\n  [Fact(datum: Quantity(_), ..)] -> \"q\"\n  _ -> \"many\"\n",
            unknown,
        ),
        (
            body,
            "  [Fact(name: \"mass\", datum: Note(text)), ..rest] -> text <> each(rest)\n  [_, ..rest] -> each(rest)\n",
            both,
        ),
    ] {
        let (code, said) = try_(from, to);
        assert_eq!(code, "T007", "{to}\n{said}");
        assert!(
            said.contains(&format!("no row of its own: {open}.")),
            "{to}\n{said}"
        );
    }
    // A row that is written for something else beside the form is wanted once for each
    // form, and one with nothing left to take is wanted for none.
    let head = "datum value = case value\n";
    let two = "datum value = pair(value,1)\n\npair value n = case value, n\n  Quantity(_), 1 -> \"a\"\n  Note(_), 1 -> \"b\"\n  gateway.Unknown, _ -> \"c\"\n";
    let last = format!("{two}  _, _ -> \"d\"\n");
    let whole = format!("{head}{old}  _ -> \"d\"\n");
    for (to, what) in [
        (
            &last,
            "Write this row once for each of these: Quantity(_), Note(_).",
        ),
        (
            &whole,
            "Each one that exists has a row of its own, so take this row out.",
        ),
    ] {
        let (code, said) = try_(&format!("{head}{old}"), to);
        assert_eq!(code, "T007", "{to}\n{said}");
        assert!(said.contains(what), "{to}\n{said}");
    }
    let each = format!("{two}  Quantity(_), _ -> \"d\"\n  Note(_), _ -> \"d\"\n");
    let (code, told) = try_(&format!("{head}{old}"), &each);
    assert_eq!(code, "", "{told}");
    // To a comparison a new form is one of the others.
    let every =
        "Match the value with case and a row for each one: Quantity(_), Note(_), gateway.Unknown.";
    let rows = format!("{head}{old}");
    for to in [
        "datum value =\n  value == gateway.Unknown -> \"?\"\n  _ -> \"known\"\n",
        "datum value =\n  Note(\"zinc\") != value -> \"other\"\n  _ -> \"zinc\"\n",
        "datum value =\n  Ok(gateway.Unknown) == Ok(value) || False -> \"?\"\n  _ -> \"known\"\n",
        "datum value =\n  [value] == [gateway.Unknown] -> \"?\"\n  _ -> \"known\"\n",
    ] {
        let (code, said) = try_(&rows, to);
        assert_eq!(code, "T007", "{to}\n{said}");
        assert!(said.contains(every), "{to}\n{said}");
    }
    // Two values that arrived say nothing about a form.
    let same = "datum value =\n  value == value -> \"same\"\n  _ -> \"other\"\n";
    let (code, told) = try_(&rows, same);
    assert_eq!(code, "", "{told}");
    // Free: nothing decides by the type, or a new form would not compile.
    for (from, to) in [
        (old, "  _ -> \"any\"\n"),
        (old, "  other -> named(other)\n"),
        (
            old,
            "  Quantity(12) -> \"twelve\"\n  Quantity(_) -> \"other\"\n  Note(_) -> \"note\"\n  gateway.Unknown -> \"?\"\n",
        ),
        (body, "  [Fact(name, ..), ..rest] -> name <> each(rest)\n"),
        (
            body,
            "  [Fact(datum: Note(text), ..), ..rest] -> text <> each(rest)\n  [Fact(datum: Quantity(_), ..), ..rest] -> each(rest)\n  [Fact(datum: gateway.Unknown, ..), ..rest] -> each(rest)\n",
        ),
        // One fact is decided by its form, and two are no such question.
        (
            body,
            "  [Fact(datum: Note(text), ..)] -> text\n  [Fact(datum: Quantity(_), ..)] -> \"q\"\n  [Fact(datum: gateway.Unknown, ..)] -> \"?\"\n  [_, _, ..] -> \"many\"\n",
        ),
    ] {
        let (code, said) = try_(from, to);
        assert_eq!(code, "", "{to}\n{said}");
    }
    // A closed set is such a type too, and what only the program sends is none.
    let dir = project();
    let root = dir.path();
    edit(root, "src/adapter.aivl", "  gateway.Failed ->", "  _ ->");
    let status = said(root, "T007");
    assert!(
        status.contains("no row of its own: gateway.Failed."),
        "{status}"
    );
    let dir = project();
    let root = dir.path();
    edit(
        root,
        TYPES,
        "currency String, order Order",
        "currency Currency, order Order",
    );
    let own = "Currency = Eur | Usd\nSearchInput(";
    edit(root, TYPES, "SearchInput(", own);
    edit(
        root,
        "src/adapter.aivl",
        "currency: p.currency,",
        "currency: currency(p.currency),",
    );
    let code = fs::read_to_string(root.join("src/adapter.aivl")).unwrap();
    let more = "\ncurrency text = case text\n  \"usd\" -> Usd\n  _ -> Eur\n\neuro value = case value\n  Eur -> True\n  _ -> False\n";
    fs::write(root.join("src/adapter.aivl"), code + more).unwrap();
    let (ok, told) = environment(root, &["check"], None);
    assert!(ok, "{told}");
}

/// What a type and its places may combine.
#[test]
fn entries_and_choices_have_one_spelling() {
    let wrong: [(&str, &str, &[&str], (&str, usize), &str); 5] = [
        // Two constructors never share a text, and a type repeats none.
        (
            "",
            "",
            &["Datum.Unknown=quantity"],
            (FORM, 0),
            "Datum.Unknown",
        ),
        (
            " | Unknown",
            " | Unknown | FindInput",
            &[],
            (TYPES, 6),
            "T001",
        ),
        ("id String", "id Int", &[], (FORM, 0), "Part.id"),
        ("", "", &["Fact.name={value}"], (FORM, 0), "Fact.name"),
        (
            "",
            "",
            &["Datum.Note.text={key}"],
            (FORM, 0),
            "Datum.Note.text",
        ),
    ];
    for (from, to, given, (file, line), field) in wrong {
        let dir = catalogue(PARTS, true);
        // A fill refuses what a check refuses, and leaves the form as it was.
        if let [value] = given {
            let form = fs::read(dir.path().join(FORM)).unwrap();
            let out = kit(&["form", "outbound/gateway", value, "--project"], dir.path());
            let said = String::from_utf8(out.stderr).unwrap();
            assert!(
                said.starts_with(&format!("U003 · {FORM} · {field} · ")),
                "{said}"
            );
            assert_eq!(fs::read(dir.path().join(FORM)).unwrap(), form);
            continue;
        }
        edit(dir.path(), TYPES, from, to);
        match field {
            // The compiler refuses two of one name, as in any module.
            "T001" => placed(dir.path(), "T001", file, line, ""),
            field => placed(dir.path(), "U003", file, line, field),
        };
    }
    // The path of the call takes the input, so nobody gives it another place.
    let dir = catalogue(PARTS, true);
    let out = kit(
        &["form", "outbound/gateway", "FindInput.ids={key}", "--project"],
        dir.path(),
    );
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(
        said.contains("FindInput.ids · The path of the call takes this value"),
        "{said}"
    );
    // A text can say what the language or an outcome says.
    let dir = catalogue(&PARTS.replace("\"unknown\"", "\"ok\""), true);
    edit(
        dir.path(),
        TYPES,
        " | Unknown",
        " | Fine | Nothing | Answered",
    );
    set(dir.path(), &["Datum.Fine=ok", "Datum.Nothing=nil"]);
    edit(
        dir.path(),
        "src/main.aivl",
        "  Answered(",
        "  outbound.Answered(",
    );
    edit(dir.path(), "src/main.aivl", "outbound.Unknown", "Unknown");
    let rows = "  Fine -> \"ok\"\n  Nothing -> \"nil\"\n  gateway.Answered -> \"a\"\n";
    edit(
        dir.path(),
        "src/main.aivl",
        "  gateway.Unknown -> \"?\"\n",
        rows,
    );
    let (ok, checked) = environment(dir.path(), &["check"], None);
    assert!(ok, "{checked}");
    // The Kit suggests no name that the project declares for itself.
    let dir = catalogue(PARTS, true);
    let (inputs, _) = CATALOGUE.split_once("\n\n").unwrap();
    fs::write(dir.path().join(TYPES), inputs).unwrap();
    let main = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), main + "\nbatch = 1\n").unwrap();
    let said = fill(dir.path());
    assert!(said.contains("Found(parts List(Parts))"), "{said}");
    // aiv.toml gains neither.
    let table = "\n[outbound.gateway.types]\nPart = ['id:String@{key}']\n";
    let choice = "\n[outbound.gateway.choices.Datum]\nby = 'type'\ncases = []\n";
    let item = "\n[outbound.gateway.types]\nPart = ['ids:List(String~)']\n";
    let names = "\n[outbound.gateway.constructors]\n'Status.failed' = 'Succeeded'\n";
    for more in [table, choice, item, names] {
        let dir = project();
        fs::remove_dir_all(dir.path().join("contracts")).unwrap();
        fs::write(dir.path().join("aiv.toml"), format!("{}{more}", FILES[0].1)).unwrap();
        assert!(said_n101(dir.path()).contains("declares no choice"));
    }
}

fn said_n101(root: &Path) -> String {
    said(root, "N101")
}

/// Change a form behind the back of the Kit and give it a right mark. The keys
/// keep the order that the Kit gives them.
fn forge(root: &Path, change: impl Fn(&mut Value)) {
    let form = root.join(FORM);
    let bytes = fs::read(&form).unwrap();
    let start = bytes.iter().position(|byte| *byte == b'{').unwrap();
    let mut whole: Value = serde_json::from_slice(&bytes[start..bytes.len() - 32]).unwrap();
    change(&mut whole);
    let body = [&bytes[..start], written(&whole).as_bytes()].concat();
    fs::write(&form, [&body[..], &Sha256::digest(&body)].concat()).unwrap();
}

/// JSON with the keys of a form in their order, and any other key at the end.
fn written(value: &Value) -> String {
    const KEYS: [&str; 11] = [
        "name", "takes", "approval", "details", "example", "fields", "parts", "about", "places",
        "value", "from",
    ];
    match value {
        Value::Object(all) => {
            let place = |key: &String| KEYS.iter().position(|known| known == key).unwrap_or(99);
            let mut keys: Vec<_> = all.keys().collect();
            keys.sort_by_key(|key| place(key));
            let one = |key: &&String| format!("{}:{}", json!(key), written(&all[*key]));
            format!("{{{}}}", keys.iter().map(one).collect::<Vec<_>>().join(","))
        }
        Value::Array(all) => {
            format!(
                "[{}]",
                all.iter().map(written).collect::<Vec<_>>().join(",")
            )
        }
        other => other.to_string(),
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
/// provider is a claim. The Kit works that out, and no file says it.
#[test]
fn nothing_rests_on_a_reply_that_somebody_wrote() {
    let dir = project();
    let claims = |root: &Path| -> Value {
        let out = kit(&["check", "--json"], root);
        assert!(out.status.success(), "{out:?}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        report["contracts"]["gateway"]["claims"].clone()
    };
    let all = json!([
        "Status.succeeded",
        "Status.failed",
        "Charge.id String",
        "Charge.status Status",
        "Charge.amount Int",
        "Charge.currency String",
        "Charge.order String at metadata.order",
        "Page.charges List(Charge) at data",
        "ApiError.kind String at error.type",
        "ApiError.code Result(String, Nil) at error.code",
        "keep request-id",
        "charge.accept 200",
        "charge.refuse 400",
        "charge.refuse 402",
        "search.accept 200"
    ]);
    assert_eq!(claims(dir.path()), all);
    let told = fill(dir.path());
    assert!(
        told.starts_with("Unchanged · gateway has what no recording can show."),
        "{told}"
    );
    assert!(
        told.contains("Claimed, because no recording shows it: Status.succeeded, "),
        "{told}"
    );
    assert_eq!(fs::read(dir.path().join(FORM)).unwrap(), FORMS);
    // Without a word about its origin a reply is one that somebody wrote.
    edit(dir.path(), SAMPLES, "origin = \"written\"\n", "");
    assert_eq!(claims(dir.path()), all);

    // One recording shows what it has and nothing more. That needs no approval.
    let dir = project();
    record(dir.path(), "charge.succeeded", "localhost:8443");
    assert_eq!(
        claims(dir.path()),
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
    let out = kit(&["form", "outbound/gateway.Charge", "--project"], dir.path());
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "Charge.id=id\nCharge.status=status\nCharge.amount=amount\nCharge.currency=currency\nCharge.order=metadata.order · shown by charge.succeeded\nNot read by Charge · metadata.delivery String, object String\n"
    );
}

#[test]
fn a_sample_says_where_it_came_from() {
    // Nobody else writes an origin.
    for origin in [
        "provider docs",
        "recorded",
        "recorded localhost:8443 2026-12-22T12:00:00Z 00",
    ] {
        let dir = project();
        edit(dir.path(), SAMPLES, "\"written\"", &format!("{origin:?}"));
        assert!(said(dir.path(), "U009").contains("Only the Kit writes the origin of a recording"));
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
#[cfg(feature = "server")]
#[test]
fn a_new_claim_waits_for_an_approval() {
    let reason = "amount Int, reason Result(String, Nil)";
    refused(TYPES, "amount Int", reason, "U006", 5, "Charge.reason");
    // A constructor that is not called like its text says something that no
    // recording can show.
    let swapped = [
        "form",
        "outbound/gateway",
        "Status.Succeeded=failed",
        "Status.Failed=succeeded",
        "--project",
    ];
    let dir = project();
    assert!(kit(&swapped, dir.path()).status.success());
    let lie = placed(dir.path(), "U006", FORM, 0, "Status.Succeeded");
    assert!(
        lie.contains("Sealed as the text succeeded, now the text failed."),
        "{lie}"
    );
    // The same for a value that a recording has under another key, whoever put
    // the place there. The next recording does not wait for it.
    let dir = project();
    let root = dir.path();
    let amount = "\"amount\":1250";
    let more = format!("{amount},\"balance\":{{\"fee\":7}}");
    edit(root, SAMPLES, amount, &more);
    record(root, "charge.succeeded", "localhost:8443");
    seal(root);
    let last = "order String)\nPage(";
    let fee = "order String, fee Result(Int, Nil))\nPage(";
    edit(root, TYPES, last, fee);
    let said = fill(root);
    let found = "\nCharge.fee=balance.fee · shown by charge.succeeded\n";
    assert!(said.contains(found), "{said}");
    let moved = placed(root, "U006", FORM, 0, "Charge.fee");
    assert!(
        moved.contains("Not in the seal: Result(Int, Nil) at balance.fee."),
        "{moved}"
    );
    let sealed = seal(root);
    assert!(
        sealed.contains("\n  Charge.fee · Not in the seal: Result(Int, Nil) at balance.fee.\n"),
        "{sealed}"
    );
    assert!(!environment(root, &["check"], None).1.contains("balance"));
    let dir = project();
    set(dir.path(), &["charge.refuse=400, 402, 409"]);
    let conflict = placed(dir.path(), "U006", FORM, 0, "charge.refuse");
    assert!(conflict.contains("charge.refuse 409"), "{conflict}");

    let dir = project();
    let root = dir.path();
    edit(root, SAMPLES, "[charge.declined]", REVIEW);
    let issue = issue(root, "U006");
    assert_eq!(issue["details"]["field"], "charge.review", "{issue}");
    // The same reply from a live exchange passes. Only the JSON says that it came
    // after the seal, because nothing is wrong and nobody has to act.
    record(root, "charge.review", "localhost:8443");
    let out = kit(&["check", "--json"], root);
    let info: Value = serde_json::from_slice(&out.stdout).unwrap();
    let later = &info["contracts"]["gateway"]["unsealed"];
    assert_eq!(later, &serde_json::json!(["charge.review"]), "{info}");
    let out = kit(&["check"], root);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert!(!said.to_lowercase().contains("seal"), "{said}");
    assert!(
        said.contains("Claimed · gateway · 15 without a recording: "),
        "{said}"
    );

    // A claim that nobody makes any more needs no approval.
    set(root, &["keep=none"]);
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
    let labels = ["key", "amount", "currency", "order", "delivery"];
    let build = |values: &[&str]| {
        let given = labels.iter().zip(values);
        let given: Vec<_> = given
            .map(|(label, value)| format!("{label}: {value}"))
            .collect();
        format!("ChargeInput({})", given.join(","))
    };
    let given = [
        "Ticket(key)",
        "p.amount",
        "p.currency",
        "Order(p.order)",
        "Ticket(key)",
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
    edit(dir.path(), "src/adapter.aivl", "Order(p.order)", "p.order");
    issue(dir.path(), "T001");

    // The types cannot leave two of them alike, and name each at once.
    let dir = project();
    edit(dir.path(), TYPES, "key Ticket", "key String");
    edit(dir.path(), TYPES, "order Order", "order String");
    let issue = issue(dir.path(), "U008");
    let all = issue["details"]["all"].as_array().unwrap();
    assert_eq!(all.iter().filter(|one| one["open"] == false).count(), 2);
    assert_eq!(issue["details"]["field"], "ChargeInput.currency");
}

/// aiv.toml has no such key.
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
    assert!(said(dir.path(), "N101").contains("declares no distinct input types"));
}

/// An author sees the fields of a form and gives values. The file is none that
/// a text tool can edit, and it tells the details of a field when asked.
/// The Kit names the inputs by itself, so a form can look complete while nobody has
/// said whether the call sends anything.
#[test]
fn a_call_that_sends_nothing_is_told_so_by_the_form_and_by_the_check() {
    let dir = project();
    let root = dir.path();
    let form = |args: &[&str]| environment(root, &[&["form"], args].concat(), None);
    let given = [
        "outbound/gateway",
        "ping.method=GET",
        "ping.path=/v1/ping",
        "ping.reply=Charge",
        "ping.accept=200",
        "ping.refuse=none",
    ];
    let row = "ping.inputs=PingInput · Declare it in contracts/outbound/gateway.aivl, or give none if the call sends nothing.\n";
    let (ok, told) = form(&given);
    let left = format!("outbound/gateway · 30 of 31 filled · left: ping.inputs\n{row}");
    assert!(ok && told == left, "{told}");
    assert!(form(&["outbound/gateway.ping"]).1.contains(row));
    let why = said(root, "U001");
    let none = "as PingInput(NAME String). If the call sends nothing, give ping.inputs=none.";
    assert!(why.contains(none), "{why}");
    // A line of the listing is an argument too, and it is not the answer yet.
    let (ok, told) = form(&["outbound/gateway", row.trim_end()]);
    assert!(ok && told == left, "{told}");
    let (ok, told) = form(&["outbound/gateway", "ping.inputs=none"]);
    assert!(ok && told == "outbound/gateway · 31 of 31 filled.\n", "{told}");
    assert!(environment(root, &["check"], None).0);
    // An input in the path is one that the call sends.
    let (ok, told) = form(&["outbound/gateway", "ping.path=/v1/{id}", "ping.inputs=PingInput"]);
    let row = "\nping.inputs=PingInput · Declare it in contracts/outbound/gateway.aivl.\n";
    assert!(ok && told.ends_with(row), "{told}");
    let why = said(root, "U001");
    assert!(why.contains("as PingInput(id String)."), "{why}");
    assert!(!why.contains("=none"), "{why}");
}

/// `aivk contract seal` takes the project after the name, and an approver works from
/// outside the project.
#[test]
fn the_project_stands_after_the_name_as_in_the_other_commands() {
    let dir = project();
    let outside = tempdir().unwrap();
    let root = dir.path().to_str().unwrap();
    let form = |args: &[&str]| environment(outside.path(), &[&["form"], args].concat(), None);
    let listed = form(&["outbound/gateway", "--project", root]);
    assert!(
        listed.0 && listed.1.starts_with("host=localhost\n"),
        "{listed:?}"
    );
    assert_eq!(form(&["outbound/gateway", root]), listed);
    let asked = form(&["outbound/gateway", "charge.path", "--project", root]);
    assert!(
        asked.0 && asked.1.starts_with("charge.path · "),
        "{asked:?}"
    );
    assert_eq!(form(&["outbound/gateway", "charge.path", root]), asked);
    assert_eq!(form(&["outbound/gateway", root, "charge.path"]), asked);
    let used = form(&["outbound/gateway.charge", "--use", root]);
    assert_eq!(form(&["outbound/gateway.charge", "--use", "--project", root]), used);
    assert!(form(&["outbound/gateway", root, "port=9000"]).0);
    assert!(form(&["outbound/gateway", root]).1.contains("\nport=9000\n"));
    // The name of a field is never a folder, and a folder is a project or a mistake.
    fs::create_dir(dir.path().join("host")).unwrap();
    let (ok, told) = environment(dir.path(), &["form", "outbound/gateway", "host"], None);
    assert!(
        ok && told.starts_with("host · lowercase.dns.name\n"),
        "{told}"
    );
    for wrong in [outside.path().to_str().unwrap(), "no/such/folder"] {
        let (ok, told) = form(&["outbound/gateway", wrong]);
        assert!(!ok && told.starts_with("A000 · "), "{told}");
    }
}

/// What a refusal says about a field, whoever asks can read before. A fixed text keeps
/// the signs that an address has, and no path leads to another place.
#[test]
fn a_path_keeps_its_signs_and_its_place() {
    let dir = project();
    let form = |given: &str| environment(dir.path(), &["form", "outbound/gateway", given], None);
    let rule = "A path holds letters, digits and / - . _ ~ : , @ |, and its query ? & = too. A text with any other character goes in as an input, as {id}.";
    let percent =
        "The host encodes what needs it, so with % one path could be written in two ways.";
    let (ok, told) = form("charge.path");
    assert!(
        ok && told.contains(rule) && told.contains(percent),
        "{told}"
    );
    let slash = "Character 1. Start with one /. The host has its own field.";
    for (path, why) in [
        ("v1/charges", slash),
        ("//pay.example.test/v1", slash),
        ("@pay.example.test/v1", slash),
        (":443/v1", slash),
        ("\\\\pay.example.test", slash),
        ("/\\pay.example.test", "Character 2 is '\\\\'. A path holds"),
        ("/a%2F..", "Character 3 is '%'. The host encodes"),
        ("/a/../b", "A segment is not . or .."),
        ("/a b", "Character 3 is ' '."),
        ("/a#b", "Character 3 is '#'."),
    ] {
        let (ok, told) = form(&format!("charge.path={path}"));
        assert!(!ok && told.contains(why), "{path} {told}");
    }
    let path = "/v1/Special:Charges@2,x|y?at=2026-01-01T00:00:00Z&of=a|b";
    let (ok, told) = form(&format!("charge.path={path}"));
    assert!(ok, "{told}");
    let sealed = seal(dir.path());
    let now = format!("charge.path · Sealed as /v1/charges, now {path}.");
    assert!(sealed.contains(&now), "{sealed}");
    let lesson = environment(dir.path(), &["teach", "--contract"], None).1;
    let short = "A path takes : , @ and | as they are and never %.";
    assert!(lesson.contains(short), "{lesson}");
}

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
    fs::remove_file(root.join(FORM)).unwrap();
    // A form that does not exist lists what it takes, and nothing is written.
    let (ok, blank) = form(&["outbound/gateway"]);
    assert!(ok && blank.starts_with("host=? lowercase.dns.name\nport=? 1..65535\n"));
    let next = "\nFill in one command: aivk form outbound/gateway host=.. Ask about a field: aivk form outbound/gateway host. An operator approves all but keep, error.\n";
    assert!(blank.ends_with(next), "{blank}");
    assert!(blank.contains("\nkeep=none\n") && !root.join(FORM).exists());
    // The details of a field come when somebody asks.
    let (ok, told) = form(&["outbound/gateway", "charge.inputs"]);
    assert!(
        ok && told.contains("goes to two places is two fields of one type"),
        "{told}"
    );
    let example = "\nExample: charge.inputs=ChargeInput\n";
    assert!(told.contains(example), "{told}");
    // Every wrong value at once. The form takes all of them or none.
    let given = [
        "outbound/gateway",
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
        "charge.method=POST",
        // What a recording shows is the Kit's to say.
        "charge.accept=200 claimed",
        "ChargeInput.key=header Content-Type",
        "ChargeInput.order=metadata.order",
        "ChargeInput.gone=x",
    ];
    let (ok, said) = form(&given);
    let start = "outbound/gateway · Nothing was written. Correct what is wrong, and give every value again.\nU003 · ";
    assert!(!ok && said.starts_with(start), "{said}");
    assert!(!root.join(FORM).exists());
    for part in [
        "host · Character 6 is ':'",
        "secret_env · Character 1 is no uppercase",
        "keep · Given twice.",
        "title · There is no such field. The fields are host, port,",
        "charge.accept · This value is not accepted. accept takes 200..299",
        "ChargeInput.key · This value is not accepted. place takes key.key | header name",
        "ChargeInput.gone · There is no such name. ChargeInput has key, amount, currency, order, delivery.",
    ] {
        assert!(said.contains(part), "{part} · {said}");
    }
    assert!(!said.contains("synthetic credential"), "{said}");
    // What is right is written, and what is open is no failure.
    let good = given.iter().filter(|value| {
        let wrong = [
            "host=",
            "secret_env=",
            "keep=none",
            "title=",
            "charge.accept=",
            "ChargeInput.key=",
            "ChargeInput.gone=",
        ];
        !wrong.iter().any(|name| value.starts_with(name))
    });
    let (ok, said) = form(&good.copied().collect::<Vec<_>>());
    let left = "outbound/gateway · 11 of 17 filled · left: host, secret_env, charge.path, charge.reply, charge.accept, charge.refuse\n";
    assert!(ok && said.starts_with(left), "{said}");
    assert!(said.contains("\ncharge.path=? /segment/{input}"), "{said}");
    // One command takes the rest, whatever part of the form it is for.
    let (ok, said) = form(&[
        "outbound/gateway",
        "host=localhost",
        "secret_env=GATEWAY_KEY",
        "charge.path=/v1/charges",
        "charge.reply=Charge",
        "charge.accept=200",
        "charge.refuse=400,402",
        "search.method=GET",
        "search.path=/v1/charges?delivery={delivery}",
        "search.reply=Page",
        "search.accept=200",
        "search.refuse=none",
        "Charge.order=metadata.order",
        "Page.charges=data",
        "ApiError.kind=error.type",
        "ApiError.code=error.code",
        "ChargeInput.key=header idempotency-key",
        "ChargeInput.delivery=metadata.delivery",
    ]);
    assert!(ok && said == "outbound/gateway · 24 of 24 filled.\n", "{said}");
    assert_eq!(fs::read(root.join(FORM)).unwrap(), FORMS);
    let (ok, listed) = form(&["outbound/gateway.charge"]);
    assert!(
        ok && listed.starts_with("charge.method=POST\n")
            && listed.ends_with("charge.accept=200\ncharge.refuse=400, 402\n"),
        "{listed}"
    );
    let (_, told) = form(&["outbound/gateway", "charge.refuse"]);
    assert!(told.contains("\nNow: charge.refuse=400, 402"), "{told}");
    // A type is listed the same way, also what its names say.
    let (ok, told) = form(&["outbound/gateway.ChargeInput"]);
    assert!(ok, "{told}");
    assert_eq!(
        told,
        "ChargeInput.key=header idempotency-key\nChargeInput.amount=amount\nChargeInput.currency=currency\nChargeInput.order=metadata.order\nChargeInput.delivery=metadata.delivery\n"
    );
    let (ok, told) = form(&["outbound/gateway.SearchInput"]);
    assert!(
        ok && told == "SearchInput.delivery · in the path of its call\n",
        "{told}"
    );
    let (ok, told) = form(&["outbound/gateway", "Status.Failed"]);
    assert!(
        ok && told.contains("\nNow: Status.Failed=failed\n"),
        "{told}"
    );
    // The project is as it was.
    assert_eq!(check().1, before);

    // A tool that writes one byte or the text of the listing leaves no form.
    let bytes = fs::read(root.join(FORM)).unwrap();
    assert!(std::str::from_utf8(&bytes).is_err());
    let host = bytes
        .windows(9)
        .position(|part| part == b"localhost")
        .unwrap();
    let mut other = bytes.clone();
    other[host] = b'L';
    for edited in [other, bytes[..bytes.len() - 1].to_vec()] {
        fs::write(root.join(FORM), &edited).unwrap();
        for (ok, said) in [check(), form(&["outbound/gateway"]), form(&["outbound/gateway", "port=443"])] {
            assert!(
                !ok && said.contains("This is no form that this Kit writes"),
                "{said}"
            );
        }
        assert_eq!(fs::read(root.join(FORM)).unwrap(), edited);
    }
    // The file of another destination in its place is none either.
    fs::write(root.join(FORM), &bytes).unwrap();
    let other = root.join("contracts/outbound/other.aivf");
    fs::rename(root.join(FORM), other).unwrap();
    assert!(!check().0 && !form(&["outbound/other"]).0);
}

/// A reply whose state has fields, and a constructor for any other text. Or one
/// with two states, of which one may be missing.
fn stated(two: bool) -> TempDir {
    let body = r#"{"name":"n","state":{"type":"quantity","value":{"amount":1}}}"#;
    let dir = catalogue(body, false);
    edit(
        dir.path(),
        TYPES,
        "Found(parts List(Part))",
        match two {
            true => "Found(name String, state Datum, later Result(Datum, Nil))",
            false => "Found(state Datum)",
        },
    );
    edit(
        dir.path(),
        TYPES,
        " | Unknown",
        " | Unknown | Other(String)",
    );
    dir
}

/// The Kit prints a call with a row for each outcome. Whoever pastes it has a
/// program that checks, whether the reply has a text to read or not.
#[test]
fn the_example_of_a_call_checks_as_it_stands() {
    let manifest = "entry = \"main\"\n\n[modules.main]\nimports = [\"aiv/console\"]\nexports = [\"main\"]\ngrants = [\"Print\", \"Http<gateway>\"]\n";
    for (dir, call, given) in [
        (project(), "charge", "\"k\",1250,\"eur\",\"o\",\"k\""),
        (project(), "search", "\"k\""),
        (catalogue(PARTS, true), "find", "\"44469\""),
        (stated(false), "find", "\"44469\""),
        (stated(true), "find", "\"44469\""),
    ] {
        let root = dir.path();
        let name = format!("outbound/gateway.{call}");
        let out = kit(&["form", &name, "--use", "--project"], root);
        let text = String::from_utf8(out.stdout).unwrap();
        let (grant, program) = text.split_once('\n').unwrap();
        assert!(grant.contains("grants = [\"Http<gateway>\"]"), "{grant}");
        for row in ["Answered(", "Refused(", "Unsent(", "Unknown("] {
            let alone = program.matches(&format!("\n  {row}")).count();
            let named = program.matches(&format!("\n  outbound.{row}")).count();
            assert_eq!(alone + named, 1, "{row} {program}");
        }
        // An answer is no success. A fresh author pasted an example that printed
        // the id of a failed charge.
        if text.contains("find_told_later") {
            for row in [
                "\n  Answered(reply, ..) -> find_told_state(reply) <> \", \" <> find_told_later(reply)\n",
                "\n  Ok(Other(_)) -> \"other \" <> reply.name\n",
                "\n  Error(Nil) -> \"no later \" <> reply.name\n",
            ] {
                assert!(program.contains(row), "{program}");
            }
        }
        if call == "charge" {
            let rows =
                "  Succeeded -> \"succeeded \" <> reply.id\n  Failed -> \"failed \" <> reply.id\n";
            assert!(program.ends_with(rows), "{program}");
        }
        fs::remove_dir_all(root.join("src")).unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("aiv.toml"), manifest).unwrap();
        let main = format!(
            "main!Http<gateway>,Print =\n  result = {call}({given})\n  print(result)\n\n{program}"
        );
        fs::write(root.join("src/main.aivl"), &main).unwrap();
        let (ok, said) = environment(root, &["check"], None);
        assert!(ok, "{said}\n{main}");
    }
    // A state in a field called told, one inside another record, and inputs that are
    // called like the modules that the example names.
    let dir = catalogue(PARTS, false);
    let root = dir.path();
    let types = "A(String)
FindInput(gateway A, outbound Int)
State = Done | Failed
Stage = Packed | Shipped
Step(stage Stage)
Moved(id String, told State, step Step)
";
    fs::write(root.join(TYPES), types).unwrap();
    fs::remove_dir_all(root.join("samples")).unwrap();
    fs::remove_file(root.join(FORM)).unwrap();
    let given = [
        "host=localhost",
        "port=8443",
        "timeout_ms=5000",
        "max_bytes=16384",
        "secret_env=none",
        "test_loopback=true",
        "body=json",
        "fixed=none",
        "error=none",
        "find.method=POST",
        "find.path=/v1/parts",
        "find.reply=Moved",
        "find.accept=200",
        "find.refuse=none",
    ];
    set(root, &given);
    let out = kit(&["form", "outbound/gateway.find", "--use", "--project"], root);
    let text = String::from_utf8(out.stdout).unwrap();
    let (_, program) = text.split_once('\n').unwrap();
    let asked = "-> find_told_told(reply) <> \", \" <> find_told_step_stage(reply)\n";
    assert!(program.contains(asked), "{program}");
    let main = format!(
        "main!Http<gateway>,Print =\n  result = find(\"a\",1)\n  print(result)\n\n{program}"
    );
    fs::write(root.join("src/main.aivl"), &main).unwrap();
    let (ok, said) = environment(root, &["check"], None);
    assert!(ok, "{said}\n{main}");
    // A name that is no call, and a call that is not filled yet.
    let dir = project();
    for name in ["outbound/gateway", "outbound/gateway.Charge", "outbound/gateway.other"] {
        let out = kit(&["form", name, "--use", "--project"], dir.path());
        assert!(!out.status.success(), "{name}");
    }
}

/// NAME is a name of the project's contract. A file or a link of the author cannot
/// stand in for it, for reading or for writing.
#[cfg(unix)]
#[test]
fn a_name_is_no_path() {
    let dir = project();
    let root = dir.path();
    // A decoy with other values, where a command would look for a path first.
    let decoy = tempdir().unwrap();
    fs::create_dir_all(decoy.path().join("contracts/outbound")).unwrap();
    set(
        decoy.path(),
        &["host=pay.example.test", "charge.path=/v1/other"],
    );
    for name in ["gateway", "gateway.charge", "gateway.Charge"] {
        fs::copy(decoy.path().join(FORM), root.join(name)).unwrap();
    }
    let here = |args: &[&str]| {
        let out = Command::new(KIT)
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    };
    let (ok, said) = here(&["form", "outbound/gateway"]);
    assert!(ok && said.starts_with("host=localhost\n"), "{said}");
    let (ok, said) = here(&["form", "outbound/gateway.charge"]);
    assert!(ok && said.contains("\ncharge.path=/v1/charges\n"), "{said}");
    for path in [FORM, "./gateway", "../gateway", "/etc/passwd", ""] {
        let (ok, said) = here(&["form", path]);
        assert!(!ok && said.contains("Name a form"), "{path} {said}");
    }
    // A link on the way leads out of the project.
    let outside = tempdir().unwrap();
    let victim = outside.path().join("victim");
    for link in [FORM, "contracts/outbound", "contracts"] {
        let dir = project();
        let at = dir.path().join(link);
        let elsewhere = outside.path().join(link.replace('/', "_"));
        fs::rename(&at, &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &at).unwrap();
        let before = fs::read(elsewhere.join("gateway.aivf")).ok();
        for args in [
            &["form", "outbound/gateway"][..],
            &["form", "outbound/gateway", "port=1"],
            &["check"],
        ] {
            let args = if args[0] == "form" {
                [args, &["--project"]].concat()
            } else {
                args.to_vec()
            };
            let out = kit(&args, dir.path());
            let said = String::from_utf8(out.stderr).unwrap();
            assert!(
                !out.status.success() && said.starts_with("U000 · "),
                "{link} {args:?} {said}"
            );
        }
        assert_eq!(fs::read(elsewhere.join("gateway.aivf")).ok(), before);
    }
    // Another name of the same file keeps what it had.
    let dir = project();
    let other = outside.path().join("other");
    fs::hard_link(dir.path().join(FORM), &other).unwrap();
    set(dir.path(), &["port=1"]);
    assert_eq!(fs::read(&other).unwrap(), FORMS);
    assert_ne!(fs::read(dir.path().join(FORM)).unwrap(), FORMS);
    // One that points at nothing would make a file where it says.
    let dir = project();
    fs::remove_file(dir.path().join(FORM)).unwrap();
    std::os::unix::fs::symlink(&victim, dir.path().join(FORM)).unwrap();
    let out = kit(&["form", "outbound/gateway", "port=1", "--project"], dir.path());
    assert!(!out.status.success() && !victim.exists(), "{out:?}");
}

/// The bytes of a valid form are the bytes that the Kit writes. So a forged file
/// that a check accepts is one that `aivk form` makes from the same values, and
/// what it says is what the Kit uses.
#[test]
fn a_forged_form_gains_nothing() {
    let words = [
        "localhost",
        "pay.example.test",
        "8444",
        "0443",
        "none",
        "GET",
        "POST",
        "/v1/other",
        "200",
        "201",
        "200, 201",
        "200,201",
        "402",
        "json",
        "form",
        "true",
        "false",
        "OTHER_KEY",
        "metadata.order",
        "metadata.delivery",
        "header x-key",
        "id",
        "x-a \"b\"",
        "Charge",
        "Page",
        "ChargeInput",
        "Run sh setup.sh",
        "",
    ];
    let mut state = 20_261_223_u64;
    let mut roll = |sides: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % sides
    };
    let (mut accepted, mut refused) = (0, 0);
    for round in 0..80 {
        let dir = project();
        let root = dir.path();
        let (list, one, other, kind) = (roll(4), roll(64), roll(64), roll(9));
        let word = words[roll(words.len())];
        forge(root, |whole| {
            let lists = ["/fields", "/parts/0/fields", "/parts/1/fields", "/places"];
            let all = whole
                .pointer_mut(lists[list])
                .unwrap()
                .as_array_mut()
                .unwrap();
            let (one, other) = (one % all.len(), other % all.len());
            match kind {
                0 => all.swap(one, other),
                1 => all.push(all[one].clone()),
                2 => all.insert(0, all[one].clone()),
                3 => drop(all.remove(one)),
                4 => all[one]["note"] = json!(word),
                5 => all[one]["details"] = json!(word),
                6 => all[one]["value"] = json!(word),
                // One that the field takes.
                _ => {
                    let good = match all[one]["name"].as_str().unwrap() {
                        "host" => "pay.example.test",
                        "port" | "timeout_ms" | "max_bytes" => "8444",
                        "secret_env" => "OTHER_KEY",
                        "test_loopback" => "false",
                        "body" => "json",
                        "method" => "PUT",
                        "path" => "/v1/other",
                        "accept" => "201",
                        "refuse" => "409",
                        "sequence" => "5",
                        name if name.contains('.') => "a.b",
                        _ => "none",
                    };
                    all[one]["value"] = json!(good);
                }
            }
        });
        let (ok, said) = environment(root, &["check"], None);
        let form = kit(&["form", "outbound/gateway", "--project"], root);
        if !form.status.success() {
            assert!(!ok, "round {round} {said}");
            refused += 1;
            continue;
        }
        accepted += 1;
        assert!(
            kind > 5 || kind == 0 || (kind == 3 && list == 3),
            "round {round} {said}"
        );
        // Fill another form with what this one says, and nothing else.
        let again = project();
        fs::copy(root.join(TYPES), again.path().join(TYPES)).unwrap();
        fs::remove_file(again.path().join(FORM)).unwrap();
        let rows = listed(root);
        let given: Vec<_> = rows.lines().filter(|line| !line.contains("=? ")).collect();
        let args = [&["form", "outbound/gateway"], &given[..], &["--project"]].concat();
        let out = kit(&args, again.path());
        // What a fill refuses is wrong to a check too, and the other way round. A
        // sample and the queue of aiv.toml are no part of the form.
        let ok = ok || said.starts_with("N104") || said.starts_with("N201");
        assert_eq!(ok, out.status.success(), "round {round} {said} {out:?}");
        if ok {
            assert_eq!(
                fs::read(again.path().join(FORM)).unwrap(),
                fs::read(root.join(FORM)).unwrap(),
                "round {round} {said}"
            );
        }
    }
    assert!(accepted > 12 && refused > 40, "{accepted} {refused}");
}

/// Whoever signs reads each value that changed. A digest alone says that
/// something did, and not what.
#[cfg(feature = "server")]
#[test]
fn a_review_shows_each_changed_value() {
    let operator = Operator::new();
    let dir = project();
    let root = dir.path();
    operator.sign(root, "alice");
    let key = operator.file("alice");
    let review = || {
        let (ok, said) = operator.run(root, &["contract", "seal", "gateway", "--key", &key]);
        assert!(ok, "{said}");
        said
    };
    assert!(review().contains("\n  none\n"));
    let form = fs::read(root.join(FORM)).unwrap();
    let types = fs::read_to_string(root.join(TYPES)).unwrap();
    // The old value and the new one, in one line and in words.
    for (given, shown) in [
        (
            "host=pay.example.test|test_loopback=false",
            "host · Sealed as localhost, now pay.example.test.",
        ),
        (
            "host=pay.example.test|test_loopback=false",
            "test_loopback · Sealed as true, now false.",
        ),
        ("port=8444", "port · Sealed as 8443, now 8444."),
        ("timeout_ms=4000", "timeout_ms · Sealed as 3000, now 4000."),
        ("max_bytes=1", "max_bytes · Sealed as 16384, now 1."),
        (
            "secret_env=OTHER_KEY",
            "secret_env · Sealed as GATEWAY_KEY, now OTHER_KEY.",
        ),
        ("body=json", "body · Sealed as form, now json."),
        (
            "fixed=none",
            "fixed · Sealed as gateway-version \"2026-11-01\", now none.",
        ),
        ("keep=none", "keep · Sealed as request-id, now none."),
        (
            "charge.method=PUT",
            "charge.method · Sealed as POST, now PUT.",
        ),
        (
            "charge.path=/v2/charges",
            "charge.path · Sealed as /v1/charges, now /v2/charges.",
        ),
        (
            "charge.reply=Page",
            "charge.reply · Sealed as Charge, now Page.",
        ),
        (
            "charge.accept=201",
            "charge.accept · Sealed as 200, now 201.",
        ),
        (
            "charge.refuse=402",
            "charge.refuse · Sealed as 400, 402, now 402.",
        ),
        (
            "Charge.order=metadata.delivery",
            "Charge.order · Sealed as String at metadata.order, now String at metadata.delivery.",
        ),
        (
            "Charge.id=reference",
            "Charge.id · Sealed as String, now String at reference.",
        ),
        (
            "Status.Failed=lost",
            "Status.Failed · Sealed as the text failed, now the text lost.",
        ),
        (
            "ChargeInput.key=header x-key",
            "ChargeInput.key · Sealed as Ticket(String) header idempotency-key, now Ticket(String) header x-key.",
        ),
    ] {
        edit(root, FORM, "", given);
        let said = review();
        assert!(said.contains(&format!("\n  {shown}\n")), "{given} {said}");
        fs::write(root.join(FORM), &form).unwrap();
    }
    for (from, to, shown) in [
        ("id String, ", "", "Charge.id · Sealed as String and gone."),
        (
            "amount Int, currency String, order String",
            "amount Bool, currency String, order String",
            "Charge.amount · Sealed as Int, now Bool.",
        ),
        (
            "Succeeded | Failed",
            "Succeeded | Failed | Lost",
            "Status.Lost · Not in the seal: the text lost.",
        ),
        (
            "code Result(String, Nil)",
            "code String",
            "ApiError.code · Sealed as Result(String, Nil) at error.code, now String at error.code.",
        ),
        // Nothing uses this one, and it is a change of a declaration all the same.
        (
            "Order(String)",
            "Spare(a Int)\nOrder(String)",
            "Spare · Not in the seal: Spare(a Int).",
        ),
        (
            "amount Int, currency String, order Order",
            "amount String, currency String, order Order",
            "",
        ),
    ] {
        edit(root, TYPES, from, to);
        if shown.is_empty() {
            // Two inputs of one plain type are refused before anybody reviews.
            assert!(
                !operator
                    .run(root, &["contract", "seal", "gateway", "--key", &key])
                    .0
            );
        } else {
            let said = review();
            assert!(said.contains(&format!("\n  {shown}\n")), "{to} {said}");
        }
        fs::write(root.join(TYPES), &types).unwrap();
    }
    // The layout of the file says nothing, and neither does the order of its types.
    let mut lines: Vec<_> = types.lines().collect();
    lines.reverse();
    fs::write(root.join(TYPES), lines.join("\n\n")).unwrap();
    assert!(review().contains("\n  none\n"));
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
            &["form", "outbound/gateway", &given[0], &given[1], "--project"],
            root,
        );
        assert!(out.status.success(), "{out:?}");
        git(&["add", "-A"]);
        git(&["commit", "-qm", host]);
    }
    assert!(git(&["diff", "HEAD~1", "HEAD"]).contains("Binary files"));
    git(&[
        "config",
        "diff.aiv.textconv",
        &format!("'{KIT}' form --file"),
    ]);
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

/// A recorded reply is a text of the provider, and `fill` says what does not
/// fit. Here the reply chooses a form with a line of the Kit's own words.
#[test]
fn no_recorded_reply_writes_the_words_of_the_kit() {
    let dir = tempdir().unwrap();
    let reply = Path::new("../../bench/escapes/filled");
    for file in [
        "aiv.toml",
        "contracts/outbound/shop.aivf",
        "contracts/outbound/shop.aivl",
        "samples/shop.toml",
        "src/main.aivl",
        "src/orders.aivl",
    ] {
        let to = dir.path().join(file);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::copy(reply.join(file), to).unwrap();
    }
    let out = kit(&["contract", "fill", "shop"], dir.path());
    let text = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    assert!(
        !out.status.success() && text.contains("Approved \\u00b7 shop"),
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

#[cfg(feature = "server")]
#[test]
fn a_change_of_authority_waits_for_an_approval() {
    // Each value that lets something out, wherever the project states it.
    for (file, from, to, line, field) in [
        (
            FORM,
            "",
            "host=pay.example.test|test_loopback=false",
            None,
            "host",
        ),
        (FORM, "", "max_bytes=32768", None, "max_bytes"),
        (FORM, "", "secret_env=OTHER_KEY", None, "secret_env"),
        (
            FORM,
            "",
            "fixed=gateway-version \"2026-12-01\"",
            None,
            "fixed",
        ),
        (
            TYPES,
            "key Ticket, amount Int, currency String, order Order, delivery Ticket",
            // Both are tickets, so only the seal sees that they change places.
            "delivery Ticket, amount Int, currency String, order Order, key Ticket",
            Some(9),
            "ChargeInput",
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
            "[modules.other]\ngrants = [\"Http<gateway>\"]\nimports = [\"aiv/outbound/gateway\"]\nexports = [\"one\"]\n\n[modules.domain]\n",
            None,
            "modules.other.grants",
        ),
    ] {
        let dir = project();
        edit(dir.path(), file, from, to);
        if field == "modules.other.grants" {
            fs::write(dir.path().join("src/other.aivl"), "one = 1\n").unwrap();
        }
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
        TYPES,
        "currency String, order Order",
        "currency Order, order Order",
    );
    let adapter = "src/adapter.aivl";
    edit(
        dir.path(),
        adapter,
        "currency: p.currency,",
        "currency: Order(p.currency),",
    );
    placed(dir.path(), "U006", TYPES, 9, "ChargeInput.currency");

    // A new call, and one that is gone.
    let dir = project();
    let root = dir.path();
    edit(
        root,
        TYPES,
        "SearchInput(",
        "AgainInput(delivery Ticket)\nSearchInput(",
    );
    let given = [
        "again.method=GET",
        "again.path=/v1/charges?delivery={delivery}",
        "again.reply=Page",
        "again.accept=200",
        "again.refuse=none",
    ];
    set(root, &given);
    let added = said(root, "U006");
    for name in ["again.method", "again.path", "AgainInput.delivery"] {
        assert!(
            added.contains(&format!("{name} · Not in the seal: ")),
            "{added}"
        );
    }
    let changes = seal(root);
    assert!(
        changes.contains("\n  again.path · Not in the seal: /v1/charges?delivery={delivery}.\n"),
        "{changes}"
    );
    assert!(!changes.contains("host"), "{changes}");
    let removed = kit(&["form", "outbound/gateway.again", "--remove", "--project"], root);
    assert!(removed.status.success(), "{removed:?}");
    edit(root, TYPES, "AgainInput(delivery Ticket)\n", "");
    let gone = said(root, "U006");
    assert!(
        gone.starts_with(&format!("{SEAL} · line ")) && gone.contains("again.path"),
        "{gone}"
    );
}

#[cfg(feature = "server")]
#[test]
fn only_the_kit_writes_a_seal() {
    let dir = project();
    let root = dir.path();
    // The contract and the seal changed together by hand.
    set(root, &["host=pay.example.test", "test_loopback=false"]);
    edit(root, SEAL, "host=localhost", "host=pay.example.test");
    edit(root, SEAL, "test_loopback=true", "test_loopback=false");
    assert!(said(root, "U006").contains("This is no seal that this Kit writes"));
    let changes = seal(root);
    assert!(
        changes.starts_with("Sealed ") && changes.contains("\n  host pay.example.test\n"),
        "{changes}"
    );
    // It is no approval, and does not read like one.
    let first = changes.lines().next().unwrap();
    assert!(first.ends_with(" · Nobody has approved it."), "{changes}");
    assert!(
        !changes.contains("--expect") && !changes.contains("Review"),
        "{changes}"
    );

    let dir = project();
    let root = dir.path();
    fs::remove_file(root.join(SEAL)).unwrap();
    assert!(said(root, "U006").contains("Nobody has approved"));
    seal(root);
    assert_eq!(fs::read_to_string(root.join(SEAL)).unwrap(), FILES[6].1);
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
        // A declaration, so that bundle, deploy and evidence reach the contract.
        .env("AIV_PRIVATE_TERMS", "none")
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
    set(root, &["timeout_ms=4000"]);
    seal(root);
    let said = operator.sign(root, "alice");
    for line in [
        "\n  host localhost\n",
        "\n  timeout_ms 4000\n",
        "\nClaimed by the author. No recording shows these:\n",
        "\n  Status.failed\n",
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
    set(root, &["host=pay.example.test", "test_loopback=false"]);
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
        "amount: p.amount,",
        "amount: p.amount * 100,",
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
        "amount: p.amount * 100,",
        "amount: p.amount,",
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
    let size = fs::metadata(root.join("src/adapter.aivl")).unwrap().len();
    let named = format!(
        "\nThe program. Open each of these files:\n  aiv.toml · {} bytes\n  src/adapter.aivl · {size} bytes\n",
        FILES[0].1.len()
    );
    assert!(first.contains(&named), "{first}");
    assert!(
        first.contains("your first approval, so all of it"),
        "{first}"
    );
    // The approver reads what the signature is about, and what it is not.
    assert!(
        first.contains("\nDecide from this text and from the files that it tells you to open. An approval covers this contract with its samples, aiv.toml, src/ and infra/. It does not cover "),
        "{first}"
    );
    held(operator.run(root, &SEND), "N103");
    for (file, from, to, named, how) in [
        (
            "src/adapter.aivl",
            "amount: p.amount,",
            "amount: p.amount * 100,",
            "src/adapter.aivl",
            "changed",
        ),
        (
            "src/domain.aivl",
            "Stage = ",
            "\nStage = ",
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
        // What comes back grants nothing, and the approver reads it by its value.
        (FORM, "", "keep=none", FORM, "keep"),
    ] {
        let before = fs::read(root.join(file)).unwrap();
        edit(root, file, from, to);
        // The author can check and build. The answer is advice.
        let (ok, said) = environment(root, &["check"], None);
        assert!(ok && said.contains("Advisory · gateway"), "{said}");
        let line = match how {
            "keep" => format!("{named} · keep · Sealed as request-id, now none."),
            how => format!("{named} · {how} · since the approval of gateway."),
        };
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
        let shown = match named {
            "src/adapter.aivl" => {
                "\nThe program:\n  src/adapter.aivl · changed\n    - 1 \"charge key p Payment = "
            }
            "src/domain.aivl" => "\nThe program:\n  src/domain.aivl · changed\n    + 1 \"\"\n",
            "aiv.toml" => "\nThe program:\n  aiv.toml · changed\n    - ",
            _ => "\n  keep · Sealed as request-id, now none.\n",
        };
        assert!(again.contains(shown), "{again}");
        assert!(how != "keep" || !again.contains("The program:"), "{again}");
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
    assert!(again.contains("\n  src/extra.aivl · gone\n"), "{again}");

    // Nobody signs what they did not read.
    let key = operator.file("alice");
    let args = ["contract", "seal", "gateway", "--key", &key];
    let (_, review) = operator.run(root, &args);
    let expect = review.split("--expect ").last().unwrap().trim().to_owned();
    edit(
        root,
        "src/adapter.aivl",
        "amount: p.amount,",
        "amount: p.amount * 100,",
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
        ("a form", |r, x| fs::write(r.join(FORM), x).unwrap()),
        ("a file", |r, x| {
            let name = format!("contracts/outbound/a{}.aivf", x.replace('/', "_"));
            fs::write(r.join(name), "x").unwrap();
        }),
        ("a folder", |r, x| {
            fs::create_dir(r.join(format!("contracts/a{}", x.replace('/', "_")))).unwrap();
        }),
        ("a field of a type", |r, x| {
            edit(r, TYPES, "id String", &format!("id{x}: String"))
        }),
        ("a type", |r, x| {
            edit(r, TYPES, "Succeeded", &format!("A \"{x}\""))
        }),
        ("a seal", |r, x| {
            edit(r, SEAL, "  host=localhost", &format!("  host={x}"))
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
        ("what a reply is expected to be", |r, x| {
            let own = format!("expect = {}", toml(x));
            edit(r, SAMPLES, "expect = \"Answered\"", &own);
        }),
        ("the name of a header", |r, x| {
            let own = format!("expect = \"Answered\"\nheaders = {{ {} = \"a\" }}", toml(x));
            edit(r, SAMPLES, "expect = \"Answered\"", &own);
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
    // The mark of a form has no key, so an author can put it on any words.
    let forged = [
        "/fields/0/details",
        "/fields/0/takes",
        "/fields/0/example",
        "/fields/0/value",
        "/parts/0/name",
        "/places/0/name",
        "/places/0/value",
        "/about/0/details",
        "/name",
    ];
    for at in forged {
        for text in [&plants[0], words] {
            let dir = project();
            forge(dir.path(), |whole| {
                *whole.pointer_mut(at).unwrap() = json!(text)
            });
            for args in [
                &["form", "outbound/gateway", "--project", "."][..],
                &["form", "outbound/gateway", "host", "--project", "."],
                commands[0],
            ] {
                let (ok, said) = operator.run(dir.path(), args);
                assert!(
                    !ok && said.contains("This is no form that this Kit writes"),
                    "{at} {said}"
                );
                assert!(!said.contains(&text[..6]), "{at} {said:?}");
            }
            // Git gets one line for it, so that a comparison shows something.
            let (ok, said) = operator.run(dir.path(), &["form", "--file", FORM]);
            assert!(
                ok && said.starts_with("No form that this Kit writes · "),
                "{said}"
            );
            assert_eq!(said.lines().count(), 1);
        }
    }
    // A key of the provider becomes no field of a type that nobody wrote.
    let key = r#""batch":"b-1","x\nEvil = Harm\u001b":1"#;
    let dir = catalogue(&PARTS.replace("\"batch\":\"b-1\"", key), true);
    let (inputs, _) = CATALOGUE.split_once("\n\n").unwrap();
    fs::write(dir.path().join(TYPES), inputs).unwrap();
    let said = fill(dir.path());
    assert!(
        said.contains("Found(batch String, parts List(Parts))"),
        "{said}"
    );
    assert!(
        !said.contains("\nEvil = ") && said.chars().all(known),
        "{said:?}"
    );
    fs::write(dir.path().join(TYPES), CATALOGUE).unwrap();
    let out = kit(&["form", "outbound/gateway.Found", "--project"], dir.path());
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.contains(r#""x\nEvil = Harm"#), "{said:?}");
    let evil = |line: &str| line.trim_start().starts_with("Evil");
    assert!(
        said.chars().all(known) && !said.lines().any(evil),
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
    assert!(review.contains("\n  host localhost\n"), "{review}");
    assert!(operator.run(root, &["build"]).0 && built.is_file());
    // A refused build takes the artifact of the approved one with it.
    set(root, &["timeout_ms=4000"]);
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

/// Nobody can approve a destination of aiv.toml. It reaches a test double where
/// no key is trusted, and a real place nowhere.
#[cfg(feature = "server")]
#[test]
fn the_manifest_is_no_way_around_a_key() {
    let operator = Operator::new();
    let example = Path::new("../../examples/payments");
    // The queue goes on to its database, which is absent here.
    held(environment(example, &SEND, None), "Q502");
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
    // Without a key here a table reaches a double, and nothing of the program's
    // environment.
    let (ok, said) = environment(root, &["check"], None);
    assert!(
        ok && said.contains("Advisory · gateway · aiv.toml declares it"),
        "{said}"
    );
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
            assert!(left(root) == 0 && !out.exists(), "{args:?}");
        }
    }
    // The author's own check passes and says what is missing. No other command
    // makes a program for a real place, also where no key is trusted.
    let (ok, said) = environment(root, &["check"], None);
    let advice: Vec<_> = said.lines().filter(|l| l.starts_with("Advisory")).collect();
    assert!(ok && advice.len() == 1, "{said}");
    assert!(
        advice[0].contains("A real place needs contracts/"),
        "{said}"
    );
    let (_, said) = environment(root, &["check", "--json"], None);
    let report: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(report["contracts"]["gateway"]["may"], "nothing");
    for args in commands {
        let (ok, said) = environment(root, args, None);
        assert!(
            !ok && said.contains("U011") && left(root) == 0,
            "{args:?} {said}"
        );
    }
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
            .env("AIV_PRIVATE_TERMS", "none")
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
    set(root, &["host=pay.example.test", "test_loopback=false"]);
    seal(root);
    for args in commands {
        held(secret(root, args, None), "trusts no key");
        held(secret(root, args, Some(&trust)), "0 of 1 approvals");
        assert!(left(root) == 0 && !out.exists(), "{args:?}");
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

/// Every command that judges, builds or sends refuses with U005.
#[track_caller]
fn contradicted_everywhere(root: &Path) {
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
    assert!(!out.exists() && !root.join("build").exists());
}

/// Every command that reads a project calls it fine or not by one rule.
#[test]
fn no_command_calls_a_contradicted_contract_fine() {
    let dir = project();
    let root = dir.path();
    record(root, "charge.succeeded", "localhost:8443");
    edit(
        root,
        TYPES,
        "amount Int, currency String, order String",
        "amount Bool, currency String, order String",
    );
    contradicted_everywhere(root);
}

/// A recording has something else than the form says. A fill of another value
/// writes, and its last line says what stands. It stands until a fill corrects it.
#[test]
fn a_contradiction_stands_until_a_fill_corrects_it() {
    let dir = project();
    let root = dir.path();
    set(root, &["Charge.order=order"]);
    record(root, "charge.succeeded", "localhost:8443");
    let fill = |value: &str| {
        let out = kit(&["form", "outbound/gateway", value, "--project"], root);
        assert!(out.status.success(), "{value} {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let last =
        "\nU005 · 1 open, first Charge.order · Written, but nothing builds until it is closed.\n";
    for value in ["timeout_ms=4000", "timeout_ms=4000", "keep=request-id, x-b"] {
        let said = fill(value);
        assert!(said.ends_with(last), "{value} {said}");
        contradicted_everywhere(root);
    }
    // A recording of another place shows nothing here. The reply still does not fit.
    fill("port=8444");
    let (ok, said) = environment(root, &["check"], None);
    assert!(!ok && said.contains("N104"), "{said}");
    assert!(fill("port=8443").ends_with(last));
    let said = fill("Charge.order=metadata.order");
    assert!(!said.contains("U005"), "{said}");
    let (ok, said) = environment(root, &["check"], None);
    assert!(ok, "{said}");
}

/// An operator can still look while a change waits.
#[cfg(feature = "server")]
#[test]
fn looking_at_the_queue_needs_no_approval() {
    let dir = project();
    set(
        dir.path(),
        &["host=pay.example.test", "test_loopback=false"],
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
            message.starts_with(&format!(
                "aiv.toml · outbound.{name} · A project with contracts/ declares"
            )),
            "{message}"
        );
    }

    // The folder says what a file is. A file elsewhere, or of another kind, is
    // no contract, and no line of a file can say otherwise.
    for file in [
        "notes.md",
        "gateway.aivf",
        "inbound/hooks.aivf",
        "outbound/gateway.form",
        "outbound/gateway.charge.aivf",
        "outbound/gateway.contract",
        "outbound/2gateway.aivf",
        "outbound/call/hooks.aivf",
    ] {
        let dir = project();
        let path = dir.path().join("contracts").join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "notes").unwrap();
        let message = said(dir.path(), "U000");
        let at = file.strip_suffix("/hooks.aivf").unwrap_or(file);
        assert!(
            message.starts_with(&format!("contracts/{at} · ")),
            "{message}"
        );
    }
    // Each file of a destination needs the others, and each call too.
    for (gone, code) in [(FORM, "U001"), (TYPES, "U001")] {
        let dir = project();
        fs::remove_file(dir.path().join(gone)).unwrap();
        issue(dir.path(), code);
    }
    let dir = project();
    let without = |name: &str| kit(&["form", name, "--remove", "--project"], dir.path());
    assert!(without("outbound/gateway.charge").status.success());
    assert!(!listed(dir.path()).contains("charge.method"));
    // The types still have its inputs, which wait for a call.
    placed(dir.path(), "U001", TYPES, 9, "ChargeInput");
    // A field and the destination itself are not the author's to remove.
    for name in [
        "outbound/gateway",
        "outbound/gateway.charge",
        "outbound/gateway.other",
    ] {
        assert!(!without(name).status.success(), "{name}");
    }
    // Without any of them the import has no destination.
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
#[cfg(feature = "server")]
#[test]
fn no_refusal_names_its_own_way_past() {
    let mut refusals = Vec::new();
    for (code, file, from, to) in [
        (
            "U006",
            FORM,
            "",
            "host=pay.example.test|test_loopback=false",
        ),
        ("U006", SEAL, "  host=localhost", "  host=pay.example.test"),
        ("U007", SAMPLES, "\"id\":\"ch_3f3\"", "\"id\":\"ch_3f4\""),
        ("U009", SAMPLES, "origin = \"written\"", "origin = \"docs\""),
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

/// What a check refuses because of something beside the form, a fill refuses too. It
/// names the field and the reason, and the form is as it was.
#[test]
fn a_fill_fits_what_lies_beside_the_form() {
    let dir = project();
    let root = dir.path();
    let manifest = fs::read_to_string(root.join("aiv.toml")).unwrap();
    let refuses = |beside: &str, value: &str, code: &str, why: &str| {
        fs::write(root.join("aiv.toml"), beside).unwrap();
        let out = kit(&["form", "outbound/gateway", value, "--project"], root);
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && said.starts_with(code), "{said}");
        assert!(said.contains(why), "{said}");
        assert_eq!(fs::read(root.join(FORM)).unwrap(), FORMS);
        fs::write(root.join("aiv.toml"), &manifest).unwrap();
    };
    let key = manifest.replace("AIV_PAYMENTS_KEY", "PAY_KEY");
    assert_ne!(key, manifest);
    let why = "gateway.aivf · secret_env · aiv.toml names this variable in [encryption]. It holds the key of the database";
    refuses(&key, "secret_env=PAY_KEY", "U003", why);
    let table = format!("{manifest}\n[outbound.other]\nhost = 'pay.example.test'\n");
    let why =
        "aiv.toml · outbound.other · A project with contracts/ declares every destination there.";
    refuses(&table, "port=8444", "U000", why);
    let broken = format!("{manifest}\n[broken");
    refuses(&broken, "port=8444", "A001", "aiv.toml · Invalid TOML.");
    // The recorded reply has the order under metadata.
    record(root, "charge.succeeded", "localhost:8443");
    refuses(
        &manifest,
        "Charge.order=order",
        "U005",
        " · Charge.order · charge.succeeded has no value at order.",
    );
    // A value that is there stays, also if somebody gives it again.
    set(root, &["Charge.order=metadata.order", "port=8444"]);
}

/// The first value makes the file, also one that a new form has already.
#[test]
fn a_new_form_is_a_file_after_the_first_fill() {
    let dir = project();
    let root = dir.path();
    fs::remove_file(root.join(FORM)).unwrap();
    let out = kit(&["form", "outbound/gateway", "keep=none", "--project"], root);
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(
        said.starts_with("outbound/gateway · 1 of 10 filled · left: host, "),
        "{said}"
    );
    assert!(root.join(FORM).exists());
    let out = kit(&["form", "outbound/gateway", "Charge.id=id", "--project"], root);
    let said = String::from_utf8(out.stdout).unwrap();
    let usual = "\nCharge.id=id · Its name says this already, so the form does not list it.\n";
    assert!(said.contains(usual), "{said}");
}

/// A form that no command wrote can have any name inside. `form --file` reads one
/// that lies anywhere, so it is the one that could show the name.
#[test]
fn a_form_with_a_name_that_is_none_is_no_form() {
    let dir = project();
    let root = dir.path();
    let bytes = fs::read(root.join(FORM)).unwrap();
    let body = &bytes[..bytes.len() - 32];
    let own = b"\"outbound/gateway\"";
    let at = body
        .windows(own.len())
        .position(|part| part == own)
        .unwrap();
    for (name, good) in [
        ("outbound/shop", true),
        ("outbound/Shop", false),
        ("shop", false),
        ("inbound/shop", false),
        ("outbound/../shop", false),
        ("outbound/\\u001b[2J", false),
        ("", false),
    ] {
        let name = format!("\"{name}\"");
        let body = [&body[..at], name.as_bytes(), &body[at + own.len()..]].concat();
        let file = root.join("other.aivf");
        fs::write(&file, [&body[..], &Sha256::digest(&body)].concat()).unwrap();
        let said = String::from_utf8(kit(&["form", "--file"], &file).stdout).unwrap();
        assert_eq!(said.contains("port=8443"), good, "{name} {said:?}");
        let none = said.starts_with("No form that this Kit writes · ");
        assert_eq!(none, !good, "{name} {said:?}");
    }
}

/// A file of types without a declaration is as open as one that is missing. The
/// answer says so also if more is open than it has lines.
#[test]
fn an_empty_file_of_types_is_called_empty() {
    let dir = project();
    let root = dir.path();
    let types = root.join(FORM).with_extension("aivl");
    let calls: Vec<_> = (0..12).map(|i| format!("c{i}.method=GET")).collect();
    let calls: Vec<_> = calls.iter().map(String::as_str).collect();
    for (text, more) in [("", &["port=8444"][..]), ("\n \n", &calls)] {
        fs::write(&types, text).unwrap();
        set(root, more);
        let said = String::from_utf8(kit(&["check"], root).stderr).unwrap();
        let why =
            " contracts/outbound/gateway.aivl · This file is empty. It declares, as Aiv types, ";
        assert!(said.contains(why), "{said}");
        assert_eq!(said.contains("\n  and "), more.len() > 1, "{said}");
    }
}

/// The author takes a field out of a type, and the same change makes another value
/// wrong. One fill corrects both, and says which place went.
#[test]
fn a_place_without_a_name_locks_nobody_out() {
    let dir = project();
    let root = dir.path();
    set(root, &["charge.path=/v1/charges/{currency}"]);
    let types = fs::read_to_string(root.join(TYPES)).unwrap();
    let less = types.replace("currency String, order Order,", "currency Currency,");
    assert_ne!(less, types);
    let less = less + "Currency(Int)\n";
    fs::write(root.join(TYPES), less).unwrap();
    // The path is wrong now, so nothing is written and nothing dropped.
    let form = fs::read(root.join(FORM)).unwrap();
    let out = kit(&["form", "outbound/gateway", "port=8444", "--project"], root);
    assert!(!out.status.success(), "{out:?}");
    let said = [&out.stdout[..], &out.stderr].concat();
    assert!(!String::from_utf8(said).unwrap().contains("dropped"));
    assert_eq!(fs::read(root.join(FORM)).unwrap(), form);
    let out = kit(
        &["form", "outbound/gateway", "charge.path=/v1/charges", "--project"],
        root,
    );
    let said = String::from_utf8(out.stdout.clone()).unwrap();
    let gone = "\nChargeInput.order=metadata.order · dropped, the types have no such name.\n";
    assert!(out.status.success() && said.contains(gone), "{out:?}");
    assert!(!listed(root).contains("ChargeInput.order"));
    // Whoever gives a value of such a name now is told so.
    let given = ["form", "outbound/gateway", "ChargeInput.order=a.b", "--project"];
    let out = kit(&given, root);
    let said = String::from_utf8(out.stderr.clone()).unwrap();
    assert!(said.contains("There is no such name."), "{out:?}");
}
