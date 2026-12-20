// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

use super::*;

const MOVE: &str = "move units by action invalid 10 short 11\n";
const TRANSFER: &str = "move units by action invalid 10 short 11\n1: free -> queued\n";

const SERVICE: &str = "edition=3\n[access]\n[web]\nbase='/tasks'\nservice='task'\n";

fn manifest_error(config: &str, code: &str) -> Diagnostic {
    let error = manifest(config)
        .err()
        .expect("expected an invalid manifest");
    assert_eq!(error.code, code, "{error:?}");
    error
}

#[test]
fn service_declares_exactly_two_modules_and_only_named_routes() {
    for (queries, names) in [
        ("", vec![]),
        ("queries=[]", vec![]),
        (
            "queries=['estimate','module_info']",
            vec!["estimate", "module_info"],
        ),
    ] {
        let m = manifest(&format!("{SERVICE}{queries}")).unwrap();
        assert_eq!(m.entry, "task");
        assert_eq!(m.modules.len(), 2);
        assert!(m.access.unwrap().read.is_empty());
        assert!(m.encryption.is_none() && m.postgres.is_none());
        let domain = &m.modules["domain"];
        assert!(domain.imports.is_empty() && domain.exports.is_empty() && domain.grants.is_empty());
        let policy = &m.modules["task"];
        assert!(policy.grants.is_empty());
        assert_eq!(
            policy.imports,
            BTreeSet::from(["domain".into(), "aiv/tx".into()])
        );
        assert_eq!(
            policy.exports,
            std::iter::once("main")
                .chain(names.iter().copied())
                .map(str::to_string)
                .collect()
        );
        let web = m.web.unwrap();
        assert_eq!(web.base, "/tasks");
        assert_eq!(
            web.post,
            names
                .into_iter()
                .map(|name| (name.into(), format!("task.{name}")))
                .collect()
        );
    }
}

#[test]
fn service_wiring_cannot_override_or_merge_explicit_configuration() {
    for config in [
        format!("entry='task'\n{SERVICE}"),
        format!("modules={{}}\n{SERVICE}"),
        format!("{SERVICE}[modules.other]\ngrants=['Print']"),
        format!("{SERVICE}[web.post]"),
        format!("{SERVICE}post={{estimate='task.estimate'}}"),
        SERVICE.replace("service='task'", "queries=[]"),
        format!(
            "entry='task'\nmodules={{}}\n{}",
            SERVICE.replace("service='task'", "queries=['estimate']")
        ),
    ] {
        manifest_error(&config, "H003");
    }
    manifest_error(&SERVICE.replace("[access]", ""), "H001");
    manifest_error(&SERVICE.replace("edition=3", "edition=2"), "H001");
    manifest_error("edition=3\n[access]\n[web]\nbase='/tasks'", "A000");
    manifest_error("edition=3\n[modules.task]", "A000");
    manifest_error("edition=3\nentry='task'", "A000");
}

#[test]
fn service_identifiers_are_bounded_and_queries_must_be_unique() {
    for name in [
        "domain",
        "aiv",
        "gleam",
        "aiv_json",
        "aiv_rt",
        "aiv_entry",
        "case",
        "x/y",
        "Task",
        "",
        &"a".repeat(65),
    ] {
        manifest_error(&SERVICE.replace("'task'", &format!("'{name}'")), "H003");
    }
    for name in [
        "main",
        "publish",
        "case",
        "x/y",
        ".quote",
        "",
        "a-b",
        &"a".repeat(65),
    ] {
        manifest_error(&format!("{SERVICE}queries=['{name}']"), "H003");
    }
    manifest_error(&format!("{SERVICE}queries=['quote','quote']"), "H003");
    let names = (0..32)
        .map(|id| format!("'q{id}'"))
        .collect::<Vec<_>>()
        .join(",");
    assert!(manifest(&format!("{SERVICE}queries=[{names}]")).is_ok());
    manifest_error(&format!("{SERVICE}queries=[{names},'extra']"), "H003");
}

#[test]
fn invalid_service_fields_and_values_do_not_echo_credentials() {
    let m = "credential-marker";
    let writing = SERVICE.replace("[access]", &format!("[access]\nwrite='{m}'"));
    let issue = manifest_error(&writing, "H004");
    assert!(!issue.message.contains(m));
    for (extra, code) in [
        (format!("secret='{m}'"), "A000"),
        (format!("queries='{m}'"), "A000"),
        (format!("queries=['{m}']"), "H003"),
        (format!("[encryption]\nkey='{m}'"), "A000"),
        (format!("[postgres]\npassword='{m}'"), "A000"),
    ] {
        let issue = manifest_error(&format!("{SERVICE}{extra}"), code);
        assert!(!issue.message.contains(m));
    }
}

fn schema() -> Schema {
    Schema {
        transfer: None,
        balances: vec!["free".into(), "queued".into()],
        metadata: vec!["epoch".into(), "prior".into()],
        inputs: vec!["units".into(), "action".into()],
    }
}

fn compile(s: &str) -> Result<String, Diagnostic> {
    schema().compile("pool", "step", s)
}

fn reject(s: &str, code: &str) -> Diagnostic {
    let err = compile(s).unwrap_err();
    assert_eq!(err.code, code, "{s} -> {err:?}");
    assert_eq!(err.module, "pool");
    err
}

#[test]
fn schema_requires_nonoverlapping_identifiers_and_complete_inputs() {
    let mut portable = schema();
    assert!(portable.validate("pool", "record_info").is_ok());
    portable.inputs.pop();
    assert_eq!(
        portable.validate("pool", "record_info").unwrap_err().code,
        "R010"
    );
    for name in [
        "state",
        "command",
        "case",
        "move",
        "bad-name",
        "a} fn injected() {",
        "free",
        "epoch",
        "_",
        "xX",
    ] {
        let mut s = schema();
        s.inputs.push(name.into());
        assert_eq!(
            s.validate("pool", "step").unwrap_err().code,
            "R010",
            "{name}"
        );
    }
    let mut s = schema();
    assert_eq!(s.validate("pool", "bad()").unwrap_err().code, "R010");
    s.inputs.clear();
    assert!(s.validate("pool", "step").is_err());
    let mut s = schema();
    s.balances.pop();
    assert!(s.validate("pool", "step").is_err());
    let mut s = schema();
    s.metadata.clear();
    assert!(s.compile("pool", "step", TRANSFER).is_ok());
}

#[test]
fn precedence_and_simultaneous_updates_in_beam_source() {
    let source = compile(
        "\
stop 6 if units < -1 || action > 5 && units % 3 != 0
stop 7 if (units + 2) * 3 >= 100
move units + 2 * units by action-1 invalid 8 short 9
0: free -> queued
set epoch = prior
set prior = epoch -1
",
    )
    .unwrap();
    assert!(
        source.contains("((units < (0 - 1)) || ((action > 5) && ((units % 3) != 0)))"),
        "{source}"
    );
    assert!(source.contains("(((units + 2) * 3) >= 100)"));
    assert!(source.contains("case (action - 1)"));
    assert!(source.contains(
        "#(free - (units + (2 * units)), queued + (units + (2 * units)), prior, (epoch - 1), 0)"
    ));
}

#[test]
fn reports_original_utf8_byte_offsets_and_stops_at_trailing_text() {
    let source = "// λ → comment\r\n stop 8 if units > 0 && typo < 0\r\n";
    assert_eq!(
        reject(source, "R003").offset as usize,
        source.find("typo").unwrap()
    );
    let source = format!("{TRANSFER}set prior = units }} fn rogue() {{ 0 }}");
    assert_eq!(
        reject(&source, "R002").offset as usize,
        source.find('}').unwrap()
    );
    assert_eq!(
        compile(&format!("// ⚙\r\n{TRANSFER}// ignored declaration }}")).unwrap(),
        compile(TRANSFER).unwrap()
    );
}

#[test]
fn malformed_plans_never_fall_back_to_application_syntax() {
    for (text, code) in [
        ("", "R009"),
        (MOVE, "R009"),
        ("pub pure step() { 1 }", "R002"),
        ("move units by action invalid 0 short 9", "R005"),
        ("stop 0 if units < 0", "R005"),
        ("stop 3 if unknown == 0", "R003"),
        ("stop 7 if units", "R004"),
        ("stop 7 if units < 4 < 5", "R004"),
        ("stop 7 if units && action", "R004"),
        ("stop 7 if units / 2 == 0", "R004"),
        ("stop 7 if units % 0 == 0", "R005"),
        ("stop 7 if units % action == 0", "R005"),
        ("stop 7 if units % -1 == 0", "R005"),
        ("move units > 1 by action invalid 8 short 9", "R004"),
        (
            "move units by action invalid 8 short 9\n1: free -> typo",
            "R006",
        ),
    ] {
        reject(text, code);
    }
    for (extension, code) in [
        ("1: queued -> free", "R007"),
        ("01: queued -> free", "R007"),
        ("2: queued -> queued", "R006"),
        ("2: units -> free", "R006"),
        ("set free = units", "R008"),
        ("set units = action", "R008"),
        ("set prior = units\nset prior = 8", "R008"),
        ("set epoch = units == 5", "R004"),
        ("set epoch = 0\n2: free -> queued", "R002"),
        ("stop 1 if units < 0", "R002"),
        (MOVE, "R002"),
        ("set epoch = units(1)", "R002"),
    ] {
        reject(&format!("{TRANSFER}{extension}"), code);
    }
}

#[test]
fn rejects_both_deep_input_and_deep_generated_trees() {
    let nested = format!("{}units{}", "(".repeat(128), ")".repeat(128));
    for term in [nested, format!("units{}", " + units".repeat(128))] {
        reject(&format!("{TRANSFER}set epoch = {term}"), "R004");
    }
}

#[test]
fn selected_queries_approve_exactly_the_named_exports_and_fields() {
    let service = SERVICE.replace("edition=3", "edition=4");
    let selection = "queries.estimate=['effort','status']";
    let config = format!("{service}{selection}");
    let m = manifest(&config).unwrap();
    let web = m.web.unwrap();
    assert_eq!(web.projections["estimate"], ["effort", "status"]);
    assert_eq!(web.post["estimate"], "task.estimate");
    assert_eq!(
        m.modules["task"].exports,
        BTreeSet::from(["main".into(), "estimate".into()])
    );
    assert!(m.modules["task"].grants.is_empty());
    manifest_error(&format!("{SERVICE}{selection}"), "H005");
    for (extra, code) in [
        ("queries={}", "H005"),
        ("queries.estimate=[]", "H005"),
        ("queries.estimate=['effort','effort']", "H005"),
        ("queries.estimate=['*']", "H005"),
        ("queries.estimate=['a/b']", "H005"),
        ("queries.estimate=['a.b']", "H005"),
        ("queries.estimate=['credential-marker']", "H005"),
        ("queries.estimate='credential-marker'", "A000"),
        ("queries.estimate=['effort',1]", "A000"),
        ("queries.main=['title']", "H003"),
        ("queries.publish=['title']", "H003"),
        ("queries.bad=['title']\n[web.post]", "H003"),
    ] {
        let issue = manifest_error(&format!("{service}{extra}"), code);
        assert!(!issue.message.contains("credential-marker"));
    }
    let many = (0..256)
        .map(|id| format!("'f{id}'"))
        .collect::<Vec<_>>()
        .join(",");
    manifest_error(&format!("{service}queries.large=[{many}]"), "H005");
}
