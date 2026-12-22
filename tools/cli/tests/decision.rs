//! Public regression cases. A reviewer's input and the author ran under one
//! test account. Pins here check drift, never independent approval.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;
const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const POLICY: &str = "../../examples/decisions/visibility.toml";
const RULES: &str = "../../examples/decisions/invariants.toml";

fn run(args: &[&str], code: &str) -> Value {
    let output = Command::new(KIT).args(args).output().unwrap();
    assert_eq!(
        output.status.success(),
        code.is_empty(),
        "{args:?} {output:?}"
    );
    let (result, empty) = if code.is_empty() {
        (output.stdout, output.stderr)
    } else {
        (output.stderr, output.stdout)
    };
    assert!(empty.is_empty(), "{empty:?}");
    let result: Value = serde_json::from_slice(&result).unwrap();
    if !code.is_empty() {
        assert_eq!(result["code"], code, "{result}");
    }
    result
}
fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}
fn generate(args: &[&str], output: &Path) -> Value {
    let preview = run(args, "");
    assert_eq!(preview["phase"], "preview");
    assert_eq!(preview["compiled"], true);
    assert!(!output.exists());
    let mut make = args.to_vec();
    make.extend([
        "--revision",
        preview["revision"].as_str().unwrap(),
        "--output",
        path(output),
    ]);
    let result = run(&make, "");
    assert_eq!(result["phase"], "generated");
    assert_eq!(preview["artifact_base"], result["artifact_base"]);
    assert_eq!(preview["revision"], result["revision"]);
    result
}

#[test]
fn observe_generated_name_that_the_beam_backend_escapes() {
    let dir = tempdir().unwrap();
    let policy = dir.path().join("decision.toml");
    fs::write(
        &policy,
        "operation='module_info'\ninputs=['member:Bool']\nallow=[{member=true}]\ndefault=false\n",
    )
    .unwrap();
    let report = run(&["decide", path(&policy)], "");
    assert_eq!(report["compiled"], true);
    assert_eq!(report["cases"], 2);
    assert_eq!(report["allowed"], 1);
}

#[test]
fn nested_domain_matches_and_boolean_branches_are_checked_on_every_input() {
    let dir = tempdir().unwrap();
    let policy = dir.path().join("decision.toml");
    let out = dir.path().join("service");
    fs::write(
        &policy,
        r#"operation = "visible"
inputs = ["left:Bool", "role:Role", "right:Bool", "state:State"]
allow = [
  {role="Editor", state="Open", left=true, right=false},
  {role="Editor", state="Open", left=false, right=true},
  {role="Guest", state="Shut"}
]
default = false
[types]
Role = ["Guest", "Editor"]
State = ["Open", "Shut"]
"#,
    )
    .unwrap();
    let made = generate(&["decide", path(&policy)], &out);
    assert_eq!(made["cases"], 16);
    assert_eq!(made["allowed"], 6);
    let source = fs::read_to_string(out.join("src/main.aivl")).unwrap();
    assert!(source.contains(" -> case "), "{source}");
    assert!(source.contains("\n    domain."), "{source}");
    assert!(!source.contains(['{', '}']), "{source}");
}

#[test]
fn pin_covers_obligations_bytes_and_the_checked_artifact() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("service");
    let args = ["decide", POLICY, "--invariants", RULES];
    let made = generate(&args, &out);
    assert_eq!(made["cases"], 12);
    assert_eq!(made["allowed"], 5);
    assert_eq!(made["obligations"], 3);
    assert_eq!(made["protected_cases"], 9);
    assert_eq!(
        made["first_unprotected"],
        json!({"role":"Guest","owner":true,"paused":false})
    );
    let pin = made["revision"].as_str().unwrap();
    let check = |flag: &str, code: &str| {
        run(
            &[args.as_slice(), &["--revision", pin, flag, path(&out)]].concat(),
            code,
        )
    };
    let ticket = run(&["ticket", "main.visible", path(&out)], "");
    assert_eq!(ticket["base"], made["artifact_base"]);
    assert_eq!(check("--verify", "")["phase"], "verified");
    // Omission changes the pin even though it would emit exactly the same program.
    run(
        &["decide", POLICY, "--revision", pin, "--verify", path(&out)],
        "G910",
    );
    check("--output", "G909");
    let main = out.join("src/main.aivl");
    let saved = fs::read_to_string(&main).unwrap();
    assert!(saved.contains(" = case role\n  domain."), "{saved}");
    fs::write(&main, format!("{saved}\n")).unwrap();
    check("--verify", "G911");
    fs::write(&main, saved).unwrap();
    let manifest = out.join("aiv.toml");
    assert!(
        fs::read_to_string(&manifest)
            .unwrap()
            .starts_with("edition = 4\n")
    );
    fs::write(
        &manifest,
        fs::read_to_string(&manifest)
            .unwrap()
            .replace("[modules.main]", "[modules.main]\ngrants=['Print']"),
    )
    .unwrap();
    check("--verify", "G911");
}

#[test]
fn even_irrelevant_enums_require_review_when_the_domain_grows() {
    let dir = tempdir().unwrap();
    let constant = dir.path().join("constant.toml");
    fs::write(&constant,"operation='visible'\ninputs=['role:Role']\ndefault=true\n[types]\nRole=['Guest','Editor']\n").unwrap();
    for (name, file) in [("constant", path(&constant)), ("mixed", POLICY)] {
        let out = dir.path().join(name);
        generate(&["decide", file], &out);
        let domain = out.join("src/domain.aivl");
        fs::write(
            &domain,
            fs::read_to_string(&domain)
                .unwrap()
                .replace("Editor }", "Editor Reviewer }"),
        )
        .unwrap();
        let err = run(&["check", path(&out), "--json"], "T001");
        assert!(err["message"].as_str().unwrap().contains("Reviewer"));
    }
}

#[test]
fn contradictions_gaps_and_failed_invariants_have_concrete_inputs() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("policy.toml");
    let cases = [
        ("allow=[{owner=true}]\ndeny=[{owner=true}]", "G906", true),
        ("allow=[{owner=true}]", "G907", false),
    ];
    for (text, code, owner) in cases {
        fs::write(
            &file,
            format!("operation='visible'\ninputs=['owner:Bool']\n{text}\n"),
        )
        .unwrap();
        let err = run(&["decide", path(&file)], code);
        assert_eq!(err["details"]["inputs"], json!({"owner":owner}));
    }
    fs::write(
        &file,
        fs::read_to_string(POLICY)
            .unwrap()
            .replace("paused=false", "paused=true"),
    )
    .unwrap();
    let err = run(&["decide", path(&file), "--invariants", RULES], "G908");
    assert!(err["details"]["inputs"].is_object());
    assert_ne!(err["details"]["expected"], err["details"]["actual"]);
    fs::write(&file, "x".repeat(65537)).unwrap();
    run(&["decide", path(&file)], "G909");
    fs::write(&file, "operation='visible'\ninputs=[]\ndefault=false\n").unwrap();
    assert_eq!(run(&["decide", path(&file)], "")["cases"], 1);
}

fn review(root: &Path, op: &str, mut changes: Value, file: &Path) {
    changes["baseline_base"] = run(&["ticket", op, path(root)], "")["base"].clone();
    changes["operation"] = op.into();
    fs::write(file, changes.to_string()).unwrap();
}

#[test]
fn synthesize_the_frozen_gallery_change_without_an_author_body() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("candidate");
    let root = Path::new("../../bench/decisions/old");
    let file = dir.path().join("delta.json");
    let reference = dir.path().join("reference");
    let op = "main.visible";
    let delta: Value =
        serde_json::from_str(include_str!("../../../bench/decisions/review.json")).unwrap();
    review(root, op, delta.clone(), &file);
    let result = generate(
        &["decide", op, "--from", path(root), "--expect", path(&file)],
        &out,
    );
    assert_eq!(result["cases"], 256);
    assert_eq!(result["allowed"], 63);
    assert_eq!(result["changed"], 25);
    let proof = run(
        &[
            "witness",
            op,
            path(&out),
            "--against",
            path(root),
            "--expect",
            path(&file),
        ],
        "",
    );
    assert_eq!(proof["newly_allowed"], 24);
    assert_eq!(proof["newly_denied"], 1);
    fs::create_dir_all(reference.join("src")).unwrap();
    fs::copy(root.join("aiv.toml"), reference.join("aiv.toml")).unwrap();
    fs::copy(
        "../../bench/decisions/reference-first.aivl",
        reference.join("src/main.aivl"),
    )
    .unwrap();
    let independent = run(
        &["witness", op, path(&out), "--against", path(&reference)],
        "",
    );
    assert_eq!(independent["changed"], 0);
    let count = |p: &Path| {
        tiktoken_rs::o200k_base_singleton()
            .encode_ordinary(&fs::read_to_string(p).unwrap())
            .len()
    };
    println!(
        "gallery: 256 compiled rows, 0 mismatches, o200k source tokens: review {}, generated module {}, reference module {}",
        count(&file),
        count(&out.join("src/main.aivl")),
        count(&reference.join("src/main.aivl"))
    );
}

#[test]
fn mixed_inputs_preserve_neighbors_and_obligations_detect_inherited_errors() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("baseline");
    let out = dir.path().join("candidate");
    let review_file = dir.path().join("delta.json");
    let op = "main.visible";
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"),"edition=3\nentry='main'\n[modules.main]\nexports=['main','visible']\nimports=['domain']\n[modules.domain]\nexports=[]\n").unwrap();
    fs::write(
        root.join("src/domain.aivl"),
        "pub type Role { Guest Member Editor }\n",
    )
    .unwrap();
    let neighbor = "private_helper s:String = s <> \"keep me\"\n";
    let old =
        format!("main = Nil\nvisible role:domain.Role owner:Bool paused:Bool = owner\n{neighbor}");
    fs::write(root.join("src/main.aivl"), &old).unwrap();
    fs::write(root.join("unrelated.txt"), "do not copy").unwrap();
    review(
        &root,
        op,
        json!({"parameters":["role","owner","paused"],"allow":[["Editor",false,false]],"deny":[]}),
        &review_file,
    );
    let args = [
        "decide",
        op,
        "--from",
        path(&root),
        "--expect",
        path(&review_file),
    ];
    let error = run(
        &[args.as_slice(), &["--invariants", RULES]].concat(),
        "G908",
    );
    assert_eq!(
        error["details"]["inputs"],
        json!({"role":"Guest","owner":true,"paused":true})
    );
    let made = generate(&args, &out);
    assert_eq!(made["changed"], 1);
    assert_eq!(made["protected_cases"], 0);
    assert!(made["first_unprotected"].is_object());
    let nested = |dest: &Path| {
        run(
            &[
                args.as_slice(),
                &[
                    "--revision",
                    made["revision"].as_str().unwrap(),
                    "--output",
                    path(dest),
                ],
            ]
            .concat(),
            "G909",
        );
        assert!(!dest.exists());
    };
    nested(&root.join("src/nested"));
    nested(&root.join("infra"));
    #[cfg(unix)]
    {
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(root.join("src"), &link).unwrap();
        nested(&link.join("other"));
    }
    assert!(!out.join("unrelated.txt").exists());
    assert_eq!(
        fs::read(out.join("aiv.toml")).unwrap(),
        fs::read(root.join("aiv.toml")).unwrap()
    );
    assert!(
        fs::read_to_string(out.join("src/main.aivl"))
            .unwrap()
            .contains("case role {")
    );
    assert!(
        fs::read_to_string(out.join("src/main.aivl"))
            .unwrap()
            .ends_with(neighbor)
    );
    let proof = run(
        &[
            "witness",
            op,
            path(&out),
            "--against",
            path(&root),
            "--expect",
            path(&review_file),
        ],
        "",
    );
    assert_eq!(proof["changed"], 1);
    assert_eq!(fs::read_to_string(root.join("src/main.aivl")).unwrap(), old);
    fs::write(root.join("src/main.aivl"), format!("{old}\n")).unwrap();
    run(&args, "W005");
}

#[test]
fn no_op_preserves_bytes_and_simplification_keeps_inferred_types() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("baseline");
    let file = dir.path().join("delta.json");
    let op = "main.visible";
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        "edition=4\nentry='main'\n[modules.main]\nexports=['main','visible']\n",
    )
    .unwrap();
    let original = "main = Nil\nvisible owner paid = owner && paid\n";
    fs::write(root.join("src/main.aivl"), original).unwrap();
    let args = ["decide", op, "--from", path(&root), "--expect", path(&file)];
    for (name, allow) in [("same", json!([])), ("simplified", json!([[true, false]]))] {
        let out = dir.path().join(name);
        review(
            &root,
            op,
            json!({"parameters":["owner","paid"],"allow":allow,"deny":[]}),
            &file,
        );
        let made = generate(&args, &out);
        assert_eq!(made["changed"], allow.as_array().unwrap().len());
        assert_eq!(
            made["artifact_base"] == made["baseline_base"],
            name == "same"
        );
        let s = fs::read_to_string(out.join("src/main.aivl")).unwrap();
        assert_eq!(s == original, name == "same");
        if name == "simplified" {
            assert!(
                s.contains("case paid\n  False | True -> owner == True"),
                "{s}"
            );
        }
    }
}

#[test]
fn match_returning_bare_parameters_keeps_their_inferred_boolean_type() {
    // The generated case gives role its type, so Edition 5 leaves the header short.
    for (edition, domain, role, generated) in [
        (
            4,
            "pub type Role { Guest Editor }",
            "role:domain.Role",
            "role:domain.Role",
        ),
        (5, "Role = Guest | Editor", "role Role", "role"),
    ] {
        check_boolean_match(edition, domain, role, generated);
    }
}

fn check_boolean_match(edition: u8, domain: &str, role: &str, generated: &str) {
    let dir = tempdir().unwrap();
    let root = dir.path().join("baseline");
    let out = dir.path().join("candidate");
    let file = dir.path().join("delta.json");
    let op = "main.visible";
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        format!("edition={edition}\nentry='main'\n[modules.main]\nexports=['main','visible']\nimports=['domain']\n[modules.domain]\nexports=[]\n"),
    )
    .unwrap();
    fs::write(root.join("src/domain.aivl"), format!("{domain}\n")).unwrap();
    fs::write(
        root.join("src/main.aivl"),
        format!("main = Nil\nvisible {role} left right = left && right\n"),
    )
    .unwrap();
    review(
        &root,
        op,
        json!({
            "parameters": ["role", "left", "right"],
            "allow": [["Editor", false, true], ["Guest", true, false]],
            "deny": []
        }),
        &file,
    );
    let made = generate(
        &["decide", op, "--from", path(&root), "--expect", path(&file)],
        &out,
    );
    assert_eq!(made["cases"], 8);
    assert_eq!(made["allowed"], 4);
    assert_eq!(
        fs::read(out.join("aiv.toml")).unwrap(),
        fs::read(root.join("aiv.toml")).unwrap()
    );
    let source = fs::read_to_string(out.join("src/main.aivl")).unwrap();
    assert!(source.contains(&format!("visible {generated} left right =")));
    let module = if edition == 5 { "" } else { "domain." };
    assert!(
        source.contains(&format!("case role\n  {module}Guest")),
        "{source}"
    );
    assert_eq!(source.matches(" == True").count(), 1);
}

#[test]
fn reuse_constructor_alias_and_legacy_grouping_without_new_imports() {
    let dir = tempdir().unwrap();
    let root = dir.path().join("baseline");
    let file = dir.path().join("delta.json");
    let op = "main.visible";
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"),"edition=1\nentry='main'\n[modules.main]\nexports=['main','visible']\nimports=['domain']\n[modules.domain]\nexports=[]\n").unwrap();
    fs::write(
        root.join("src/domain.aivl"),
        "pub type Role { Guest Member }\n",
    )
    .unwrap();
    fs::write(root.join("src/main.aivl"), "import domain as d\npub pure main() -> Nil { Nil }\npub pure visible(role: d.Role, owner: Bool, paid: Bool, live: Bool) -> Bool { False }\n").unwrap();
    review(
        &root,
        op,
        json!({"parameters":["role","owner","paid","live"],"allow":[["Member",true,true,true]],"deny":[]}),
        &file,
    );
    let args = ["decide", op, "--from", path(&root), "--expect", path(&file)];
    let out = dir.path().join("generated");
    let made = generate(&args, &out);
    assert_eq!(made["allowed"], 1);
    let body = fs::read_to_string(out.join("src/main.aivl")).unwrap();
    assert!(body.contains("d.Member"));
    assert_eq!(
        fs::read(root.join("aiv.toml")).unwrap(),
        fs::read(out.join("aiv.toml")).unwrap()
    );
}
