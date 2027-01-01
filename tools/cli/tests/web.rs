//! No database, directory or keys required to prove the public surface.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

mod projects;
use projects::KIT;

const MANIFEST: &str = include_str!("projects/tasks.toml");
const DOMAIN: &str = include_str!("../../../examples/tasks/src/domain.aivl");
const TASK: &str = include_str!("../../../examples/tasks/src/task.aivl");

fn project(config: &str, domain: &str, task: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::create_dir(path.join("src")).unwrap();
    fs::write(path.join("src/domain.aivl"), domain).unwrap();
    fs::write(path.join("src/task.aivl"), task).unwrap();
    projects::manifest(path, config);
    dir
}

fn read(root: &Path, args: &[&str], success: bool) -> Value {
    let result = Command::new(KIT)
        .current_dir(root)
        .env_clear()
        .env("AIV_PRIVATE_TERMS", "none")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(result.status.success(), success, "{result:?}");
    let (json, empty) = if success {
        (result.stdout, result.stderr)
    } else {
        (result.stderr, result.stdout)
    };
    assert!(empty.is_empty());
    serde_json::from_slice(&json).unwrap()
}

fn error(config: &str, domain: &str, task: &str, code: &str) -> String {
    let dir = project(config, domain, task);
    let issue = read(dir.path(), &["check", "--json"], false);
    assert_eq!(issue["code"], code, "{issue}");
    issue["message"].as_str().unwrap().to_owned()
}

const HEADER: &str = "main key next Task prior =";
const EXPLICIT: &str = "main key String next Task prior Result(Task,Nil) =";

fn vote_config() -> String {
    MANIFEST
        .split_once("[web]")
        .unwrap()
        .0
        .replace(", \"estimate\"", "")
}

#[test]
fn vote_header_preserves_the_public_contract_and_scoped_edit_boundary() {
    let short = project(MANIFEST, DOMAIN, TASK);
    // The host already gives the other two types, so a source never repeats them.
    let long = TASK.replacen(HEADER, EXPLICIT, 1);
    let long = project(MANIFEST, DOMAIN, &long);
    read(long.path(), &["check", "--json"], true);
    // The build takes them away. Without Erlang it stops after the file.
    let mut build = Command::new(KIT);
    let build = build.current_dir(long.path()).arg("build").env("PATH", "");
    build.output().unwrap();
    let left = fs::read_to_string(long.path().join("src/task.aivl")).unwrap();
    assert_eq!(left, TASK);
    let current = read(short.path(), &["ticket", "task.main"], true);
    assert!(
        current["markdown"]
            .as_str()
            .unwrap()
            .starts_with("main key String next Task prior Result(Task,Nil)->Decision\n")
    );

    let mut child = Command::new(KIT)
        .current_dir(short.path())
        .env_clear()
        .args(["fill", "task.main", "--emit"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"Commit\n").unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success(), "{result:?}");
    let (_, neighbor) = TASK.split_once("\n\n").unwrap();
    assert_eq!(
        result.stdout,
        format!("{HEADER} Commit\n\n{neighbor}").as_bytes()
    );
    assert_eq!(
        fs::read_to_string(short.path().join("src/task.aivl")).unwrap(),
        TASK
    );
}

#[test]
fn vote_types_never_come_from_argument_names_fields_or_extra_authority() {
    let config = &vote_config();
    let simple = format!("{HEADER} Commit");
    let check = |code: &str, task: &str| {
        error(config, DOMAIN, task, code);
    };
    check("D004", "main key next prior = Commit");
    // The rule of the record Task is in this module, and here it judges something else.
    let dir = project(config, DOMAIN, &simple);
    fs::write(dir.path().join("src/task.aivl"), simple.replace("Task", "Status")).unwrap();
    assert_eq!(read(dir.path(), &["check", "--json"], false)["code"], "D004");
    // A form for another record has its rule in another module.
    let why = error(config, DOMAIN, &simple.replace("Task", "Status"), "A005");
    assert!(why.contains("contracts/access/status.aivf") && why.contains("src/status.aivl"), "{why}");
    check(
        "D004",
        &format!("{} Commit", EXPLICIT.replace("key String", "key Int")),
    );
    check(
        "D004",
        &format!(
            "{} Commit",
            EXPLICIT.replace("Result(Task", "Result(Summary")
        ),
    );
    check("A009", &format!("{HEADER} True"));
    check("T001", &format!("{HEADER} Reject(key + 1)"));
    check("T001", &format!("{HEADER} Reject(prior)"));
    error(
        &config.replace("\"domain\"", "\"domain\", \"other/domain\""),
        DOMAIN,
        &simple,
        "P003",
    );
    error(&config.replace(", \"domain\"", ""), DOMAIN, &simple, "A002");
    error(
        config,
        &format!("{DOMAIN}\nAlias = Task"),
        &simple.replace("Task", "Alias"),
        "P003",
    );

    let helper = format!("{simple}\nother key next Task prior = key + prior");
    let dir = project(config, DOMAIN, &helper);
    let desc = read(dir.path(), &["describe", "task.other", "--json"], true);
    assert_eq!(
        desc["inferred"]["params"],
        json!(["key Int", "next Task", "prior Int"])
    );
}

#[test]
fn mixed_annotations_still_require_independent_inference() {
    let config = &vote_config();
    for (header, other) in [
        (
            "main key String next Task prior =",
            "prior == Error(Nil) || prior == Ok(next)",
        ),
        ("main key next Task prior Result(Task,Nil) =", "key == \"\""),
    ] {
        let unresolved = project(config, DOMAIN, &format!("{header} Commit"));
        let found = read(unresolved.path(), &["check", "--json"], false);
        assert_eq!(found["code"], "D004", "{found}");
        assert_eq!(found["line"], 1);
        assert!(
            found["message"]
                .as_str()
                .unwrap()
                .contains("annotate only the second")
        );
        // An ordinary expression can fix the outer type that the header leaves open.
        let resolved = format!("{header}\n  {other} -> Reject(\"same\")\n  _ -> Commit");
        let resolved = project(config, DOMAIN, &resolved);
        read(resolved.path(), &["check", "--json"], true);
    }
    let partial = project(
        MANIFEST,
        DOMAIN,
        &TASK.replace("main key ", "main key String "),
    );
    let error = read(partial.path(), &["check", "--json"], false);
    assert_eq!(error["code"], "T001", "{error}");
    assert_eq!(error["line"], 4);
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("annotate only the second")
    );
}

#[test]
fn routes_are_opt_in_and_the_directory_is_bound_to_the_exposed_contract() {
    let manifest = |config: &str| {
        let project = project(config, DOMAIN, TASK);
        read(project.path(), &["inspect", "--json"], true)
    };
    let original = manifest(MANIFEST);
    assert_eq!(
        original["web"]["queries"],
        json!({"estimate":{"operation":"task.estimate","read":["effort","status"]}})
    );
    for config in [
        MANIFEST.split("[web]").next().unwrap().to_string(),
        MANIFEST.split("[web.post]").next().unwrap().to_string(),
        MANIFEST.replace("/tasks", "/issues"),
        MANIFEST.replace("estimate =", "capacity ="),
    ] {
        let other = manifest(&config);
        assert_ne!(other["access"]["policy"], original["access"]["policy"]);
        assert_eq!(
            other["transaction"]["namespace_shape"],
            original["transaction"]["namespace_shape"]
        );
    }
    let project = project(MANIFEST.split("[web]").next().unwrap(), DOMAIN, TASK);
    assert_eq!(
        read(project.path(), &["inspect", "--web", "--json"], false)["code"],
        "H001"
    );
}

#[test]
fn web_document_is_derived_from_the_nominal_types_and_evidence_uses_only_a_digest() {
    let root = Path::new("../../examples/tasks");
    let doc = read(root, &["inspect", "--web"], true);
    assert_eq!(doc["openapi"], "3.1.1");
    assert_eq!(doc["security"], json!([{"bearer":[]}]));
    assert_eq!(doc["paths"].as_object().unwrap().len(), 2);
    let schema = |v: &Value| v["content"]["application/json"]["schema"].clone();
    let resource = &doc["paths"]["/tasks/{key}"];
    let put = schema(&resource["put"]["requestBody"]);
    assert_eq!(put["required"], json!(["id", "value", "version"]));
    assert_eq!(
        put["properties"]["value"]["properties"]["status"]["enum"],
        json!(["Open", "Done"])
    );
    let get = schema(&resource["get"]["responses"]["200"]);
    let views = &get["properties"]["value"]["anyOf"];
    assert_eq!(views[0]["required"], json!(["effort", "status", "title"]));
    assert_eq!(views[2]["properties"]["notes"]["type"], "string");
    let estimate = &doc["paths"]["/tasks/{key}/estimate"]["post"];
    assert_eq!(estimate["x-aiv-operation"], "task.estimate");
    let input = schema(&estimate["requestBody"]);
    assert_eq!(input["required"], json!(["hours_per_day"]));
    assert_eq!(input["additionalProperties"], false);
    assert_eq!(input["properties"]["hours_per_day"]["type"], "integer");
    let output = schema(&estimate["responses"]["200"]);
    let rejected = schema(&estimate["responses"]["422"]);
    assert_eq!(
        rejected["properties"]["error"]["title"],
        "domain.InvalidCapacity"
    );
    assert_eq!(
        output["properties"]["value"]["properties"]["completed"]["type"],
        "boolean"
    );
    let proof = read(root, &["evidence"], true);
    let contract = &proof["controls"]["compiler"]["web"];
    assert_eq!(contract["queries"], 1);
    assert_eq!(
        contract["contract_sha256"],
        Sha256::digest(doc.to_string())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    assert!(!proof.to_string().contains("hours_per_day"));
}

#[test]
fn reject_implicit_exposure_reserved_routes_and_missing_or_wrong_handlers() {
    // The address is the name of the form, so another path is no form at all.
    let dir = projects::example("tasks");
    for name in ["", "tasks/", "tasks/%61", "x?y", "../x", "a.b", "/nested"] {
        let form = format!("web/{name}");
        let mut kit = Command::new(KIT);
        kit.current_dir(dir.path()).args(["form", &form, "list=false"]);
        assert!(!kit.output().unwrap().status.success(), "{form}");
    }
    for config in [
        MANIFEST.replace("task.estimate", "task.main"),
        MANIFEST.replace("\"main\", \"estimate\"", "\"main\""),
    ] {
        error(&config, DOMAIN, TASK, "H001");
    }
    let missing = MANIFEST.replace("task.estimate", "task.missing");
    error(&missing, DOMAIN, TASK, "H005");
    let alone = MANIFEST.split("[access]").next().unwrap().to_owned() + "[web]\nbase='/tasks'";
    error(&alone, DOMAIN, TASK, "U015");
    // The Kit has a route publish itself.
    let mut kit = Command::new(KIT);
    kit.current_dir(dir.path()).args(["form", "queries/publish"]);
    let said = String::from_utf8(kit.output().unwrap().stderr).unwrap();
    assert!(said.starts_with("U013"), "{said}");
    error(
        MANIFEST,
        DOMAIN,
        &(TASK.split("\n  hours").next().unwrap().to_owned()
            + " request.hours_per_day > task.effort\n"),
        "D004",
    );
}

#[test]
fn query_projection_rejects_nonmember_fields_and_different_nominal_types() {
    for role in ["editor", "owner"] {
        error(
            &MANIFEST.replace("effort = \"member\"", &format!("effort = \"{role}\"")),
            DOMAIN,
            TASK,
            "H002",
        );
    }
    for field in ["notes String", "other String"] {
        error(
            MANIFEST,
            &DOMAIN.replace("Summary(effort ", &format!("Summary({field}, effort ")),
            TASK,
            "H002",
        );
    }
    let domain = DOMAIN.replace(
        "Summary(effort Int, status Status)",
        "Summary(effort Int, status Copy)",
    ) + "\nCopy = Start | End\n";
    error(
        MANIFEST,
        &domain,
        &TASK.replace("task.status == Done", "task.status == End"),
        "H002",
    );
}

#[test]
fn guarded_queries_cannot_add_side_effects_even_via_a_helper() {
    let config = MANIFEST
        .replace("\"aiv/tx\"", "\"aiv/tx\", \"aiv/console\"")
        .replace("[modules.domain]", "grants=['Print']\n[modules.domain]");
    let task = TASK
        .replace(
            "estimate task Summary request Estimate =",
            "estimate!Print task Summary request Estimate =",
        )
        .replace(
            "hours = request.hours_per_day",
            "hours = log(request.hours_per_day)",
        )
        + "\nlog!Print hours =\n  _ = print(\"unexpected\")\n  hours\n";
    error(&config, DOMAIN, &task, "P420");
}

#[test]
#[cfg(feature = "server")]
fn https_requires_a_web_service_postgres_and_an_absolute_file() {
    let plain = project(MANIFEST.split("[access]").next().unwrap(), DOMAIN, TASK);
    let guarded = project(MANIFEST.split("[web]").next().unwrap(), DOMAIN, TASK);
    let web = project(MANIFEST, DOMAIN, TASK);
    let file = web.path().join("https.json");
    for (root, path, postgres, message) in [
        (plain.path(), file.as_path(), true, "I004"),
        (guarded.path(), file.as_path(), true, "I004"),
        (web.path(), Path::new("relative.json"), true, "I004"),
        (web.path(), file.as_path(), false, "--postgres"),
    ] {
        let mut cmd = Command::new(KIT);
        cmd.env_clear()
            .arg("serve")
            .arg(root)
            .arg("--https")
            .arg(path);
        if postgres {
            cmd.args(["--postgres", "sample"]);
        }
        let out = cmd.output().unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains(message));
        assert!(!root.join("build").exists());
    }
    // A caller can bypass the Kit and invoke an existing artifact directly.
    for root in [plain.path(), guarded.path()] {
        let built = aivlang::beam_command(KIT, &[])
            .arg("build")
            .arg(root)
            .output()
            .unwrap();
        assert!(built.status.success());
        for mode in ["--ledger", "--postgres"] {
            let out = aivlang::beam_command("escript", &[])
                .current_dir(root)
                .arg(root.join("build/task.escript"))
                .args([mode, "sample", "--port", "0", "--https"])
                .arg(&file)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(64));
            assert!(out.stdout.is_empty());
        }
    }
}
