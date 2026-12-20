//! Offline checks for document boundaries, authority and storage identities.
use serde_json::{Value, json};
use std::{fs, process::Command};

const DOMAIN: &str = include_str!("../../../examples/narrative/src/domain.aivl");
const PROJECT: &str = include_str!("../../../examples/narrative/src/project.aivl");
const MANIFEST: &str = include_str!("../../../examples/narrative/aiv.toml");
const ROOTS: &str = r#"documents = ["flows", "scenes", "sheets", "notes"]"#;

fn config() -> String {
    let mut config = MANIFEST.replace(r#"queries = ["dialogue"]"#, ROOTS);
    for (name, field) in [
        ("nodes", "flow"),
        ("connections", "flow"),
        ("layers", "scene"),
        ("pins", "scene"),
    ] {
        let table = format!("[web.collections.{name}]");
        config = config.replace(&table, &format!("{table}\nwithin = '{field}'"));
    }
    config
}

fn inspect(manifest: &str, ok: bool) -> Value {
    inspect_domain(manifest, DOMAIN, ok)
}

fn inspect_domain(manifest: &str, domain: &str, ok: bool) -> Value {
    let home = tempfile::tempdir().unwrap();
    let src = home.path().join("src");
    fs::create_dir(&src).unwrap();
    fs::write(home.path().join("aiv.toml"), manifest).unwrap();
    fs::write(src.join("domain.aivl"), domain).unwrap();
    fs::write(src.join("project.aivl"), PROJECT).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .env_clear()
        .current_dir(home.path())
        .args(["inspect", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.success(), ok, "{out:?}\n{manifest}");
    serde_json::from_slice(if ok { &out.stdout } else { &out.stderr }).unwrap()
}

fn reject(config: &str, code: &str, hint: &str) {
    let issue = inspect(config, false);
    assert_eq!(issue["code"], code, "{issue}\n{config}");
    assert!(issue["message"].as_str().unwrap().contains(hint), "{issue}");
    assert!(!issue.to_string().contains("private_marker"));
}

fn link(manifest: &str, root: &str, target: &str) -> String {
    let table = format!("[web.collections.{root}]");
    manifest.replace(&table, &format!("{table}\nrefs = {{ name = '{target}' }}"))
}

#[test]
fn automatic_placement_minimizes_moves_and_recovers_cold_routes() {
    let result = aivlang::beam_command("escript", &[])
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .arg("tests/fixtures/placement.escript")
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
}

#[test]
fn primary_names_are_canonical_bound_and_limited_to_documents() {
    let contract = config();
    let nodes = |s: &str| contract.replace("[web]", &format!("[web]\nshards = {s}"));
    let report = inspect(&nodes("['east', 'west']"), true);
    assert_eq!(
        report["web"]["distribution"],
        json!({
            "unit":"project","algorithm":"aiv/shards/v1","primaries":["east","west"]
        })
    );
    assert_eq!(report, inspect(&nodes("['west', 'east']"), true));
    let movable = inspect(&nodes("['west', 'east']\nrebalance = true"), true);
    assert_eq!(
        movable["web"]["distribution"]["rebalance"],
        "aiv/rebalance/v1"
    );
    assert_ne!(report["access"]["policy"], movable["access"]["policy"]);
    for bad in [
        "[]",
        "['a']",
        "['east', 'east']",
        "['a', 'West']",
        "['a', '2']",
        "['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i']",
        "['a', 'postgres://private_marker']",
        "['a', 'private_marker_longer_than_24']",
    ] {
        reject(&nodes(bad), "H001", "web.shards");
    }
    reject(
        &MANIFEST.replace("[web]", "[web]\nshards=['a','b']"),
        "H001",
        "web.shards",
    );
    for name in ["AIV_DATABASE_URL_EAST", "AIV_SHARD"] {
        let changed = nodes("['east','west']")
            .lines()
            .map(|line| {
                if line.starts_with("key_env =") {
                    format!("key_env = '{name}'")
                } else {
                    line.into()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        reject(&changed, "P401", "key_env");
        inspect(&changed.replace("shards = ['east','west']", ""), true);
    }
}

#[test]
fn document_vote_omits_joins_enforced_by_ownership() {
    // The initial document example reused the aggregate vote verbatim.
    // Keep the new contract fixed and exclude the aggregate's dialogue query.
    let (aggregate, _) = PROJECT.split_once("\nfind_name ").unwrap();
    let local = include_str!("../../../examples/documents/src/project.aivl");
    let contract = include_str!("../../../examples/documents/aiv.toml");
    let domain = include_str!("../../../examples/documents/src/domain.aivl");
    for (name, encoder) in [
        ("o200k_base", tiktoken_rs::o200k_base_singleton()),
        ("cl100k_base", tiktoken_rs::cl100k_base_singleton()),
    ] {
        let before = encoder.encode_ordinary(aggregate).len();
        let after = encoder.encode_ordinary(local).len();
        let fixed = encoder.encode_ordinary(domain).len() + encoder.encode_ordinary(contract).len();
        println!("{name} vote only: aggregate {before}, document {after}");
        println!(
            "{name} including types and contract: {} -> {}",
            fixed + before,
            fixed + after
        );
        assert!(after < before);
    }
}

#[test]
fn mandatory_links_between_distinct_document_roots_need_a_creation_order() {
    let cycle = |manifest: &str| link(&link(manifest, "flows", "sheets"), "sheets", "flows");
    let both = cycle(&config());
    reject(&both, "H001", "flows.name -> sheets.name -> flows");
    let chain = link(&link(&config(), "flows", "scenes"), "scenes", "sheets");
    reject(
        &link(&chain, "sheets", "flows"),
        "H001",
        "flows.name -> scenes.name -> sheets.name -> flows",
    );

    // An aggregate can create both items in a single transaction.
    inspect(&cycle(MANIFEST), true);
    // A flow can name its own ID, or defer a nullable link to the sheet.
    inspect(&link(&config(), "flows", "flows"), true);
    let nullable = DOMAIN.replace(
        "Flow(id: String, name: String)",
        "Flow(id: String, name: Result(String, Nil))",
    );
    inspect_domain(&both, &nullable, true);
    // A scene can start without pins, then accept pins linking to the flow.
    inspect(&chain, true);
}

#[test]
fn required_children_can_close_local_cycles_but_need_external_roots_at_creation() {
    // The scene and its required pin can point at one another in one batch.
    let scene = link(&config(), "scenes", "pins");
    inspect(&scene, true);
    let cycle = link(&scene, "flows", "scenes");
    reject(
        &cycle,
        "H001",
        "flows.name -> scenes.name -> pins.flow -> flows",
    );
    let nullable = DOMAIN.replace(
        "Scene(id: String, name: String)",
        "Scene(id: String, name: Result(String, Nil))",
    );
    inspect_domain(&cycle, &nullable, true);

    // Reaching nodes through connections also makes their required links count.
    let flow = link(&config(), "flows", "connections")
        .replace("speaker = \"sheets\"", "text = \"sheets\"");
    reject(
        &link(&flow, "sheets", "flows"),
        "H001",
        "flows.name -> connections.source -> nodes.text -> sheets.name -> flows",
    );
}

#[test]
fn service_and_explicit_modules_derive_one_layout_including_local_and_remote_references() {
    let config = config();
    let report = inspect(&config, true);
    assert_eq!(report["web"]["put"], "owner_create");
    assert_eq!(
        report["access"]["document_request_ids"],
        "per_actor_project_and_document"
    );
    assert_eq!(
        report["web"]["documents"],
        json!({
            "roots":["flows","notes","scenes","sheets"],
            "fields":{
                "flows":{"flows":"","nodes":"flow","connections":"flow"},
                "scenes":{"scenes":"","layers":"scene","pins":"scene"},
                "sheets":{"sheets":""},
                "notes":{"notes":""}
            }
        })
    );
    assert_eq!(report["web"]["collections"]["nodes"]["within"], "flow");
    assert_eq!(report["web"]["collections"]["notes"]["write"], "owner");
    assert_eq!(
        report["web"]["collections"]["pins"]["refs"],
        json!({"layer":"layers","scene":"scenes","flow":"flows","sheet":"sheets"})
    );
    let reordered = config.replace(ROOTS, "documents = ['sheets','flows','scenes','notes']");
    assert_eq!(inspect(&reordered, true), report);
    let inferred = config.replace("within = 'flow'", "").replace(
        "[web.collections.layers]\nwithin = 'scene'",
        "[web.collections.layers]",
    );
    assert_eq!(inspect(&inferred, true), report);
    let explicit = config.replace("service = \"project\"", "").replace(
        "edition = 4",
        "edition = 4\nentry = 'project'\n[modules.domain]\n[modules.project]\nimports = ['domain', 'aiv/tx']\nexports = ['main']",
    );
    assert_eq!(inspect(&explicit, true), report);
}

#[test]
fn changing_document_ownership_rebinds_storage_but_role_and_room_changes_only_rebind_grants() {
    let config = config();
    let report = inspect(&config, true);
    let aggregate = MANIFEST.replace(r#"queries = ["dialogue"]"#, "");
    let original = inspect(&aggregate, true);
    assert!(original["web"].get("documents").is_none());
    assert!(original["access"].get("document_request_ids").is_none());
    assert!(
        original["web"]["collections"]["nodes"]
            .get("within")
            .is_none()
    );
    // Drop the link to a scene child in both cases. Both choices of
    // parent now point to a valid root with identical types and refs.
    let moved = config.replace("layer = \"layers\", ", "");
    let alternate = moved.replace(
        "[web.collections.pins]\nwithin = 'scene'",
        "[web.collections.pins]\nwithin = 'sheet'",
    );
    for (before, after) in [
        (original, report.clone()),
        (inspect(&moved, true), inspect(&alternate, true)),
    ] {
        assert_ne!(before["transaction"], after["transaction"]);
        assert_ne!(before["access"]["policy"], after["access"]["policy"]);
    }
    for changed in [
        config.replace("write = \"editor\"", "write = \"owner\""),
        config.replace(" = \"member\"", " = \"editor\""),
        config.replace(r#"collaborate = ["flows", "scenes"]"#, ""),
    ] {
        let next = inspect(&changed, true);
        assert_eq!(report["transaction"], next["transaction"]);
        assert_ne!(report["access"]["policy"], next["access"]["policy"]);
    }
}

#[test]
fn document_selection_is_explicit_closed_and_incompatible_with_private_allocation_and_queries() {
    let config = config();
    reject(
        config.split("[web.collections.").next().unwrap(),
        "H001",
        "web.collections",
    );
    for (value, hint) in [
        ("[]", "at least one"),
        ("['flows', 'flows']", "duplicate"),
        ("['private_marker']", "declared"),
        ("['*']", "declared"),
    ] {
        reject(
            &config.replace(ROOTS, &format!("documents = {value}")),
            "H001",
            hint,
        );
    }
    for (from, to, hint) in [
        (ROOTS, "", "web.documents"),
        (
            "collection = true",
            "collection = false",
            "collection = true",
        ),
        ("[web]", "[web]\nowned = 2", "web.owned"),
        ("[web]", "[web]\nqueries = ['dialogue']", "web.queries"),
        (
            r#"collaborate = ["flows", "scenes"]"#,
            "collaborate = ['nodes']",
            "web.collaborate",
        ),
        ("title = \"member\"", "title = \"member Exp\"", "Exp"),
    ] {
        reject(&config.replace(from, to), "H001", hint);
    }
    for value in ["true", "'private_marker'", "['flows', 7]"] {
        reject(
            &config.replace(ROOTS, &format!("documents = {value}")),
            "A000",
            "array",
        );
    }
    reject(
        &config.replace("within = 'flow'", "within = 9"),
        "A000",
        "within",
    );
    reject(&format!("{config}\ndocuments = ['notes']"), "A000", "Move");
    reject(
        &config.replace("[web]", "[web]\nwithin = 'private_marker'"),
        "A000",
        "within",
    );
}

#[test]
fn every_child_requires_one_nonnullable_local_owner_and_matching_read_and_write_roles() {
    let config = config();
    for (from, to, hint) in [
        (
            "[web.collections.flows]",
            "[web.collections.flows]\nwithin = 'flow'",
            "root",
        ),
        ("within = 'scene'", "", "web.collections.pins.within"),
        (
            "within = 'flow'\nlimit = 64\nwrite = \"editor\"\nrefs = { flow = \"flows\", speaker = \"sheets\" }",
            "limit = 64\nwrite = \"editor\"\nrefs = { speaker = \"sheets\" }",
            "web.collections.nodes.within",
        ),
        ("within = 'flow'", "within = 'private_marker'", "within"),
        (
            "[web.collections.nodes]\nwithin = 'flow'",
            "[web.collections.nodes]\nwithin = 'speaker'",
            "non-null String",
        ),
        (
            "[web.collections.connections]\nwithin = 'flow'",
            "[web.collections.connections]\nwithin = 'source'",
            "directly",
        ),
        (
            "speaker = \"sheets\"",
            "speaker = \"layers\"",
            "another document",
        ),
        (
            "speaker = \"sheets\"",
            "speaker = \"notes\"",
            "must also be able to read",
        ),
        ("pins = \"member\"", "pins = \"editor\"", "identical"),
        (
            "[web.collections.flows]\nlimit = 64\nwrite = \"editor\"",
            "[web.collections.flows]\nlimit = 64",
            "identical",
        ),
    ] {
        reject(&config.replace(from, to), "H001", hint);
    }
    let undeclared = config.split("[web.collections.notes]").next().unwrap();
    reject(&undeclared.replace(", \"notes\"]", "]"), "H001", "notes");
    // A conflicting deletion would reveal an otherwise hidden note.
    reject(
        &format!("{config}\nrefs = {{ text = 'sheets' }}"),
        "H001",
        "Editors who can remove",
    );
}
