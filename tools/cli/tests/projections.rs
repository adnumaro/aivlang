//! Offline controls. Compare the complete programs under the same service
//! policy, with one manually declared record per query as the reference.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const DOMAIN: &str = include_str!("../../../examples/shipments/src/domain.aivl");
const SERVICE: &str = include_str!("../../../examples/shipments/src/shipment.aivl");
const MANIFEST: &str = include_str!("../../../examples/shipments/aiv.toml");
const VIEWS: &str = "pub type Requirements { Requirements(size: Size, weight: Int, fragile: Bool, priority: Priority, origin: Depot, destination: Depot) }
pub type History { History(delivery: Result(Scan, Nil), events: List(Result(Scan, Nil)), reference: String) }
";

fn install(config: &str, domain: &str, module: &str, code: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"), config).unwrap();
    fs::write(root.join("src/domain.aivl"), domain).unwrap();
    fs::write(root.join(format!("src/{module}.aivl")), code).unwrap();
    dir
}

fn cli(root: &Path, args: &[&str], success: bool) -> String {
    let out = Command::new(KIT)
        .current_dir(root)
        .env_clear()
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.success(), success, "{args:?} {out:?}");
    let (main, other) = if success {
        (out.stdout, out.stderr)
    } else {
        (out.stderr, out.stdout)
    };
    assert!(other.is_empty());
    String::from_utf8(main).unwrap()
}

fn read(root: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&cli(root, args, true)).unwrap()
}

fn inspect(root: &Path) -> Value {
    read(root, &["inspect", "--json"])
}

fn count(text: &str) -> (usize, usize) {
    (
        tiktoken_rs::o200k_base_singleton()
            .encode_ordinary(text)
            .len(),
        tiktoken_rs::cl100k_base_singleton()
            .encode_ordinary(text)
            .len(),
    )
}

fn compare(module: &str, generated: &Path, names: &[&str], explicit: &str, views: &str) {
    let file = |name| fs::read_to_string(generated.join(name)).unwrap();
    let manifest = file("aiv.toml");
    let domain = file("src/domain.aivl");
    let code = fs::read_to_string(generated.join(format!("src/{module}.aivl"))).unwrap();
    let (base, selection) = manifest.split_once("queries.").unwrap();
    let config = format!("{base}{explicit}");
    let manual = format!("{domain}{views}");
    let reference = install(&config, &manual, module, &code);
    let same = |args: &[&str]| {
        let text = cli(reference.path(), args, true);
        assert_eq!(text, cli(generated, args, true), "{module} {args:?}");
        text
    };
    same(&["check", "--json"]);
    same(&["inspect", "--json"]);
    let api = same(&["inspect", "--web"]);
    for name in names {
        let op = format!("{module}.{name}");
        same(&["describe", &op, "--json"]);
        same(&["teach", &op, "--json"]);
        let ticket = |path| read(path, &["ticket", &op]);
        let old = ticket(reference.path());
        let new = ticket(generated);
        assert_ne!(old["base"], new["base"]);
        assert_eq!(old["markdown"], new["markdown"]);
    }
    let total = |manifest: &str, domain: &str| count(&format!("{manifest}{domain}{code}"));
    let before = total(&config, &manual);
    let after = total(&manifest, &domain);
    let written = count(&format!("{explicit}{views}"));
    let selected = count(&format!("queries.{selection}"));
    println!(
        "{module} project {before:?} -> {after:?}, declarations {written:?} -> {selected:?}, OpenAPI {:?}",
        count(&api)
    );
    let expected = match module {
        "task" => ((335, 335), (325, 325), (21, 21), (11, 11)),
        "shipment" => ((538, 538), (507, 506), (66, 66), (35, 34)),
        _ => unreachable!(),
    };
    assert_eq!((before, after, written, selected), expected);

    // Try to add an existing owner-only field. Charge for the entire error
    // and the line that restores the reviewed selection, separately.
    let bad_config = manifest.replacen(" = [\"", " = [\"notes\", \"", 1);
    let bad_manual = format!("{domain}{}", views.replacen('(', "(notes: String, ", 1));
    let denied = |config: &str, domain: &str| {
        let bad = install(config, domain, module, &code);
        let text = cli(bad.path(), &["check", "--json"], false);
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap()["code"],
            "H002",
            "{text}"
        );
        text
    };
    let err = denied(&config, &bad_manual);
    assert_eq!(err, denied(&bad_config, &domain));
    assert_eq!(count(&err), (44, 44));
    let repair = |line: &str| count(&format!("{}\n", line.lines().next().unwrap()));
    let old = (total(&config, &bad_manual), repair(views));
    let new = (
        total(&bad_config, &domain),
        repair(&format!("queries.{selection}")),
    );
    println!(
        "{module} diagnostic {:?}, rejected project and replacement {old:?} -> {new:?}",
        count(&err)
    );
    assert_eq!(
        (old.1, new.1),
        match module {
            "task" => ((16, 16), (11, 11)),
            "shipment" => ((30, 30), (23, 22)),
            _ => unreachable!(),
        }
    );
}

#[test]
fn compare_complete_services_and_unauthorized_edits() {
    let tmp = tempfile::tempdir().unwrap();
    cli(tmp.path(), &["new", "tasks", "--web"], true);
    // Hold the original flat access contract fixed in this query-only trial.
    let path = tmp.path().join("tasks/aiv.toml");
    let config = fs::read_to_string(&path).unwrap().replace(
        "member = [\"title\", \"status\", \"effort\"]\nowner = [\"notes\"]",
        "read = { title = \"member\", status = \"member\", effort = \"member\", notes = \"owner\" }",
    );
    fs::write(path, config).unwrap();
    compare(
        "task",
        &tmp.path().join("tasks"),
        &["main", "estimate"],
        "queries = [\"estimate\"]\n",
        "pub type Summary { Summary(effort: Int, status: Status) }\n",
    );
    compare(
        "shipment",
        Path::new("../../examples/shipments"),
        &["main", "fits", "track"],
        "queries = [\"fits\", \"track\"]\n",
        VIEWS,
    );
}

fn shipments(config: &str, domain: &str, service: &str) -> tempfile::TempDir {
    install(config, domain, "shipment", service)
}

fn reject(config: &str, domain: &str, service: &str, code: &str) -> Value {
    let dir = shipments(config, domain, service);
    let issue: Value = serde_json::from_str(&cli(dir.path(), &["check", "--json"], false)).unwrap();
    assert_eq!(issue["code"], code, "{issue}");
    issue
}

#[test]
fn generation_is_closed_and_cannot_be_overridden_by_the_application() {
    // The full record and an unrelated twin cannot replace a generated view.
    let twin = format!("{DOMAIN}{VIEWS}");
    for target in ["Shipment", "History", "Carrier", "Standard"] {
        reject(
            MANIFEST,
            DOMAIN,
            &SERVICE.replace("domain.Requirements", &format!("domain.{target}")),
            "H005",
        );
    }
    reject(MANIFEST, &twin, SERVICE, "H005");
    let missing = reject(
        MANIFEST,
        DOMAIN,
        &SERVICE.replace("parcel:domain.History", "parcel"),
        "H005",
    );
    assert_eq!(missing["line"], 11);
    assert!(
        missing["message"]
            .as_str()
            .unwrap()
            .contains("first query parameter")
    );
    reject(
        MANIFEST,
        DOMAIN,
        &SERVICE.replace("next:domain.Shipment", "next"),
        "H005",
    );
    reject(
        MANIFEST,
        DOMAIN,
        &SERVICE.replace("track parcel:", "locate parcel:"),
        "H005",
    );
    reject(
        MANIFEST,
        DOMAIN,
        &SERVICE.replace("parcel.reference", "parcel.notes"),
        "T001",
    );
    // weight is public and selected by fits. It still cannot enter track.
    reject(
        MANIFEST,
        DOMAIN,
        &SERVICE.replace("parcel.events != []", "parcel.weight > 0"),
        "T001",
    );
    let unknown = reject(
        &MANIFEST.replace("\"reference\"]", "\"reference\", \"unknown\"]"),
        DOMAIN,
        SERVICE,
        "H002",
    );
    assert!(unknown["message"].as_str().unwrap().contains("track"));
    for role in ["editor", "owner"] {
        reject(
            &MANIFEST.replace("events = \"member\"", &format!("events = \"{role}\"")),
            DOMAIN,
            SERVICE,
            "H002",
        );
    }
    reject(
        &MANIFEST.replace("events = \"member\", ", ""),
        DOMAIN,
        SERVICE,
        "H002",
    );
    reject(
        MANIFEST,
        DOMAIN,
        &SERVICE.replace("let space =", "let _ = ~p\"unauthorized\"\n  let space ="),
        "A002",
    );
}

#[test]
fn even_wire_compatible_changes_require_a_new_authorization() {
    let root = Path::new("../../examples/shipments");
    let baseline = inspect(root);
    let policy = &baseline["access"]["policy"];
    let reads = &baseline["web"]["queries"];
    assert_eq!(
        reads["track"]["read"],
        json!(["delivery", "events", "reference"])
    );
    assert_eq!(
        reads["fits"]["read"],
        json!([
            "destination",
            "fragile",
            "origin",
            "priority",
            "size",
            "weight"
        ])
    );
    assert_eq!(baseline["access"]["read"]["notes"], "owner");
    let change = |config: &str, domain: &str, service: &str| {
        let dir = shipments(config, domain, service);
        let report = inspect(dir.path());
        assert_ne!(report["access"]["policy"], *policy);
        assert_eq!(report["web"]["queries"], *reads);
        report
    };
    let extended = DOMAIN.replace("notes: String", "notes: String, extra: Int");
    for config in [
        MANIFEST.to_string(),
        MANIFEST.replace("notes = \"owner\"", "notes = \"owner\", extra = \"member\""),
    ] {
        change(&config, &extended, SERVICE);
        reject(
            &config,
            &extended,
            &SERVICE.replace("parcel.events != []", "parcel.extra > 0"),
            "T001",
        );
    }
    // Keep even the constructor tag and all fields constant. Changing the
    // type name alone must invalidate both authorization and storage.
    let renamed = DOMAIN
        .replace("pub type Scan {", "pub type Receipt {")
        .replace("Result(Scan,", "Result(Receipt,");
    let changed = change(MANIFEST, &renamed, SERVICE);
    assert_ne!(changed["transaction"], baseline["transaction"]);
    change(
        MANIFEST,
        &DOMAIN.replace("zone: Int", "zone: Int, district: String"),
        SERVICE,
    );
    // Same fields and constructor layout under a different nominal name,
    // nested inside List(Result(_, Nil)). The implementation still checks.
    let copy = format!("{DOMAIN}pub type Receipt {{ Receipt(location: Depot, time: Int) }}\n");
    assert_eq!(
        inspect(shipments(MANIFEST, &copy, SERVICE).path()),
        baseline
    );
    let switched = copy.replace("List(Result(Scan,", "List(Result(Receipt,");
    let other = change(MANIFEST, &switched, SERVICE);
    assert_ne!(other["transaction"], baseline["transaction"]);
    let dir = shipments(MANIFEST, &switched, SERVICE);
    let old = read(root, &["ticket", "shipment.track"]);
    let stale = Command::new(KIT)
        .current_dir(dir.path())
        .env_clear()
        .env("AIV_PRIVATE_TERMS", "none")
        .args(["evidence", "--require-base", old["base"].as_str().unwrap()])
        .output()
        .unwrap();
    assert!(!stale.status.success());
    let proof: Value = serde_json::from_slice(&stale.stdout).unwrap();
    assert_eq!(proof["controls"]["baseline"]["code"], "V003");
    assert_eq!(proof["controls"]["compiler"]["status"], "pass");
    let card = read(dir.path(), &["ticket", "shipment.track"]);
    assert!(
        card["markdown"]
            .as_str()
            .unwrap()
            .contains("List(Result(domain.Receipt,Nil))")
    );
    // The explicit version retains its old annotation and fails locally.
    let config = format!(
        "{}queries = [\"fits\", \"track\"]",
        MANIFEST.split_once("queries.").unwrap().0
    );
    reject(&config, &format!("{switched}{VIEWS}"), SERVICE, "H002");
    change(
        MANIFEST,
        DOMAIN,
        &SERVICE.replace("domain.History", "domain.Timeline"),
    );
    let sql = change(
        &MANIFEST.replace("weight = \"member\"", "weight = \"member Exp\""),
        DOMAIN,
        SERVICE,
    );
    assert_eq!(sql["access"]["sql_plaintext"], json!(["weight"]));
}

#[test]
fn field_order_and_field_set_are_part_of_the_reviewed_contract() {
    let root = Path::new("../../examples/shipments");
    let before = inspect(root);
    let api = cli(root, &["inspect", "--web"], true);
    let ticket = read(root, &["ticket", "shipment.track"]);
    for (after, fields) in [
        (
            "\"reference\", \"events\", \"delivery\"",
            json!(["delivery", "events", "reference"]),
        ),
        (
            "\"delivery\", \"events\", \"reference\", \"weight\"",
            json!(["delivery", "events", "reference", "weight"]),
        ),
    ] {
        let config = MANIFEST.replace("\"delivery\", \"events\", \"reference\"", after);
        let dir = shipments(&config, DOMAIN, SERVICE);
        let report = inspect(dir.path());
        assert_eq!(report["web"]["queries"]["track"]["read"], fields);
        assert_eq!(cli(dir.path(), &["inspect", "--web"], true), api);
        assert_eq!(report["transaction"], before["transaction"]);
        assert_ne!(report["access"]["policy"], before["access"]["policy"]);
        assert_ne!(
            read(dir.path(), &["ticket", "shipment.track"])["base"],
            ticket["base"]
        );
    }
}

#[test]
fn identical_selections_generate_distinct_nominal_records() {
    let config = format!(
        "{}queries.one = [\"weight\"]\nqueries.two = [\"weight\"]\n",
        MANIFEST.split_once("queries.").unwrap().0
    );
    let code = "main next:domain.Shipment = next.weight > 0
one parcel:domain.First carrier:domain.Carrier = domain.Match(parcel.weight <= carrier.weight)
two parcel:domain.Second carrier:domain.Carrier = domain.Match(parcel.weight <= carrier.weight)
";
    let dir = shipments(&config, DOMAIN, code);
    let report = inspect(dir.path());
    assert_eq!(report["access"]["vote"], "predicate");
    assert_eq!(
        report["web"]["queries"]["one"]["read"],
        report["web"]["queries"]["two"]["read"]
    );
    let wrong = code.replace("two parcel:domain.Second carrier:domain.Carrier = domain.Match(parcel.weight <= carrier.weight)",
                             "two parcel:domain.Second carrier:domain.Carrier = one(parcel, carrier)");
    reject(&config, DOMAIN, &wrong, "T001");
    let inputs = format!(
        "{config}\n[inputs]\n\"shipment.one\" = [\"parcel:domain.First\", \"carrier:domain.Carrier\"]\n"
    );
    let bound = code.replace(
        "one parcel:domain.First carrier:domain.Carrier",
        "one parcel carrier",
    );
    assert_eq!(inspect(shipments(&inputs, DOMAIN, &bound).path()), report);
}

#[test]
fn generated_types_never_supply_or_shadow_types_in_the_original_domain() {
    let config = format!(
        "{}queries.one = [\"weight\"]\n",
        MANIFEST.split_once("queries.").unwrap().0
    );
    let code = "main next:domain.Shipment = next.weight > 0
one parcel:domain.View carrier:domain.Carrier = domain.Match(parcel.weight <= carrier.weight)
";
    for shadow in ["String", "Float", "True", "Ok"] {
        let err = reject(
            &config,
            DOMAIN,
            &code.replace("domain.View", &format!("domain.{shadow}")),
            "H005",
        );
        assert_eq!(err["file"], "src/shipment.aivl");
        assert_eq!(err["line"], 2);
    }
    let missing = DOMAIN.replace("notes: String", "notes: List(Result(View, Nil))");
    reject(&config, &missing, code, "H005");
}
