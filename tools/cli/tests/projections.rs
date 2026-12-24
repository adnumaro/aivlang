//! Offline controls. Compare the complete programs under the same service
//! policy, with one manually declared record per query as the reference.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

mod projects;
use projects::KIT;

const DOMAIN: &str = include_str!("../../../examples/shipments/src/domain.aivl");
const SERVICE: &str = include_str!("../../../examples/shipments/src/shipment.aivl");
const MANIFEST: &str = include_str!("projects/shipments.toml");
const VIEWS: &str = "Requirements(size Size, weight Int, fragile Bool, priority Priority, origin Depot, destination Depot)
History(delivery Result(Scan, Nil), events List(Result(Scan, Nil)), reference String)
";

fn install(config: &str, domain: &str, module: &str, code: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/domain.aivl"), domain).unwrap();
    fs::write(root.join(format!("src/{module}.aivl")), code).unwrap();
    projects::manifest(root, config);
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

/// The Kit makes the type of each view from the form of its query. A program that
/// declares the same types is the same program.
#[test]
fn a_view_that_the_kit_makes_is_the_one_that_somebody_would_declare() {
    let generated = Path::new("../../examples/shipments");
    let declared = install(MANIFEST, &format!("{DOMAIN}{VIEWS}"), "shipment", SERVICE);
    let same = |args: &[&str]| {
        let text = cli(declared.path(), args, true);
        assert_eq!(text, cli(generated, args, true), "{args:?}");
    };
    same(&["check", "--json"]);
    // The policy covers the order of the fields, and here somebody chose another one.
    let report = |root: &Path| {
        let mut report = inspect(root);
        assert!(report["access"]["policy"].take().is_string());
        report
    };
    assert_eq!(report(declared.path()), report(generated));
    same(&["inspect", "--web"]);
    for name in ["main", "fits", "track"] {
        let op = format!("shipment.{name}");
        same(&["describe", &op, "--json"]);
        same(&["teach", &op, "--json"]);
        let ticket = |path| read(path, &["ticket", &op]);
        let (old, new) = (ticket(declared.path()), ticket(generated));
        assert_ne!(old["base"], new["base"]);
        assert_eq!(old["markdown"], new["markdown"]);
    }
    // A field that only the owner reads is refused in both.
    let more = "reads=notes, delivery, events, reference";
    let domain = VIEWS.replace("History(", "History(notes String, ");
    for domain in [DOMAIN.to_owned(), format!("{DOMAIN}{domain}")] {
        let dir = install(MANIFEST, &domain, "shipment", SERVICE);
        projects::fill(dir.path(), "queries/track", &[more]);
        let said = cli(dir.path(), &["check", "--json"], false);
        assert!(said.contains("\"code\":\"H002\""), "{said}");
    }
}

fn shipments(config: &str, domain: &str, service: &str) -> tempfile::TempDir {
    install(config, domain, "shipment", service)
}

fn reject(config: &str, domain: &str, service: &str, code: &str) -> Value {
    let dir = shipments(config, domain, service);
    let issue: Value = serde_json::from_str(&cli(dir.path(), &["check", "--json"], false)).unwrap();
    assert_eq!(issue["code"], code, "{issue}\n{service}");
    issue
}

#[test]
fn generation_is_closed_and_cannot_be_overridden_by_the_application() {
    // Another type of the program cannot replace a view.
    for (target, code) in [
        ("Shipment", "H005"),
        ("History", "H005"),
        ("Carrier", "T001"),
        ("Standard", "H005"),
    ] {
        reject(
            MANIFEST,
            DOMAIN,
            &SERVICE.replace("Requirements", target),
            code,
        );
    }
    let missing = reject(
        MANIFEST,
        DOMAIN,
        &SERVICE.replace("parcel History", "parcel"),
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
        &SERVICE.replace("next Shipment", "next"),
        "H005",
    );
    reject(
        MANIFEST,
        DOMAIN,
        &SERVICE.replace("track parcel ", "locate parcel "),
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
        &SERVICE.replace("space =", "_ = print(\"unauthorized\")\n  space ="),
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
    let extended = DOMAIN.replace("notes String", "notes String, extra Int");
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
        .replace("Scan(location", "Receipt = Scan(location")
        .replace("Result(Scan,", "Result(Receipt,");
    let changed = change(MANIFEST, &renamed, SERVICE);
    assert_ne!(changed["transaction"], baseline["transaction"]);
    change(
        MANIFEST,
        &DOMAIN.replace("zone Int", "zone Int, district String"),
        SERVICE,
    );
    // Same fields and constructor layout under a different nominal name,
    // nested inside List(Result(_, Nil)). The implementation still checks.
    let copy = format!("{DOMAIN}Receipt(location Depot, time Int)\n");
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
            .contains("List(Result(Receipt,Nil))")
    );
    // A view that the program declares keeps its old type and fails.
    reject(MANIFEST, &format!("{switched}{VIEWS}"), SERVICE, "H002");
    change(MANIFEST, DOMAIN, &SERVICE.replace("History", "Timeline"));
    let sql = change(
        &MANIFEST.replace("weight = \"member\"", "weight = \"member Exp\""),
        DOMAIN,
        SERVICE,
    );
    assert_eq!(sql["access"]["sql_plaintext"], json!(["weight"]));
}

#[test]
fn the_set_of_fields_is_part_of_the_reviewed_contract_and_their_order_is_not() {
    let root = Path::new("../../examples/shipments");
    let before = inspect(root);
    let api = cli(root, &["inspect", "--web"], true);
    let ticket = read(root, &["ticket", "shipment.track"]);
    let changed = |reads: &str| {
        let dir = projects::example("shipments");
        projects::fill(dir.path(), "queries/track", &[reads]);
        dir
    };
    assert_eq!(inspect(changed("reads=reference, events, delivery").path()), before);
    let dir = changed("reads+=weight");
    let report = inspect(dir.path());
    assert_eq!(
        report["web"]["queries"]["track"]["read"],
        json!(["delivery", "events", "reference", "weight"])
    );
    assert_eq!(cli(dir.path(), &["inspect", "--web"], true), api);
    assert_eq!(report["transaction"], before["transaction"]);
    assert_ne!(report["access"]["policy"], before["access"]["policy"]);
    let base = &read(dir.path(), &["ticket", "shipment.track"])["base"];
    assert_ne!(*base, ticket["base"]);
}

#[test]
fn identical_selections_generate_distinct_nominal_records() {
    let config = format!(
        "{}queries.one = [\"weight\"]\nqueries.two = [\"weight\"]\n",
        MANIFEST.split_once("queries.").unwrap().0
    );
    let code = "main next Shipment = next.weight > 0
one parcel First carrier Carrier = Match(parcel.weight <= carrier.weight)
two parcel Second carrier Carrier = Match(parcel.weight <= carrier.weight)
";
    let dir = shipments(&config, DOMAIN, code);
    let report = inspect(dir.path());
    assert_eq!(report["access"]["vote"], "predicate");
    assert_eq!(
        report["web"]["queries"]["one"]["read"],
        report["web"]["queries"]["two"]["read"]
    );
    let wrong = code.replace(
        "two parcel Second carrier Carrier = Match(parcel.weight <= carrier.weight)",
        "two parcel Second carrier Carrier = one(parcel, carrier)",
    );
    reject(&config, DOMAIN, &wrong, "T001");
    let inputs = format!(
        "{config}\n[inputs]\n\"shipment.one\" = [\"parcel:domain.First\", \"carrier:domain.Carrier\"]\n"
    );
    let bound = code.replace("one parcel First carrier Carrier", "one parcel carrier");
    assert_eq!(inspect(shipments(&inputs, DOMAIN, &bound).path()), report);
}

#[test]
fn generated_types_never_supply_or_shadow_types_in_the_original_domain() {
    let config = format!(
        "{}queries.one = [\"weight\"]\n",
        MANIFEST.split_once("queries.").unwrap().0
    );
    let code = "main next Shipment = next.weight > 0
one parcel View carrier Carrier = Match(parcel.weight <= carrier.weight)
";
    for shadow in ["String", "Float", "True", "Ok"] {
        let err = reject(&config, DOMAIN, &code.replace("View", shadow), "H005");
        assert_eq!(err["file"], "src/shipment.aivl");
        assert_eq!(err["line"], 2);
    }
    let missing = DOMAIN.replace("notes String", "notes List(Result(View, Nil))");
    reject(&config, &missing, code, "H005");
}
