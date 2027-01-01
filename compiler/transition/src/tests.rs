// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

use super::*;

const MOVE: &str = "move units by action invalid 10 short 11\n";
const TRANSFER: &str = "move units by action invalid 10 short 11\n1: free -> queued\n";

/// A service as the Kit writes it from its forms.
const SERVICE: &str = "entry='task'\n[modules.task]\nexports=['main']\n[modules.domain]\nexports=[]\n[access]\n[web]\nform='web/tasks'\nbase='/tasks'\n";

fn manifest_error(config: &str, code: &str) -> Diagnostic {
    let error = manifest(config)
        .err()
        .expect("expected an invalid manifest");
    assert_eq!(error.code, code, "{error:?}");
    error
}

#[test]
fn a_service_needs_its_roles_its_modules_and_few_queries() {
    let m = manifest(SERVICE).unwrap();
    assert_eq!((&*m.entry, m.modules.len()), ("task", 2));
    assert!(m.access.unwrap().read.is_empty());
    assert_eq!(m.web.unwrap().base, "/tasks");
    manifest_error(&SERVICE.replace("[access]\n", ""), "H001");
    manifest_error("[access]\n[web]\nform='web/tasks'\nbase='/tasks'", "A000");
    manifest_error("[modules.task]", "A000");
    let old = manifest_error(&format!("edition=5\n{SERVICE}"), "A000");
    assert_eq!(
        &*old.message,
        "Aiv has one syntax. Remove the edition line from aiv.toml."
    );
    let queries = |count: usize| {
        let all: Vec<_> = (0..count).map(|id| format!("q{id}='task.q{id}'")).collect();
        format!("{SERVICE}post={{{}}}", all.join(","))
    };
    assert_eq!(manifest(&queries(32)).unwrap().web.unwrap().post.len(), 32);
    manifest_error(&queries(33), "H003");
}

#[test]
fn a_contract_in_aiv_toml_names_its_form() {
    for (table, form) in [
        ("[modules.shop]\nexports=['main']", "modules/shop exports=main"),
        ("[intent.'shop.pay']", "modules/MODULE"),
        ("[inputs]", "modules/MODULE"),
        ("[external]", "modules/MODULE"),
        ("[outbound.shop]", "outbound/NAME"),
        ("[dispatch]", "queue/RECORD"),
        ("[access]", "access/RECORD"),
        ("[web.post]", "web/NAME"),
        ("[visible]", "visible/TABLE"),
    ] {
        let why = configuration(&format!("entry='task'\n{table}\n")).unwrap_err();
        let command = format!("Fill its form with aivk form {form} ");
        assert!(why.code == "A000" && why.message.contains(&command), "{why:?}");
    }
    assert!(configuration("entry='task'\n[postgres]\nrole='a'").is_ok());
    // Whoever has a root key in a variable reads how it gets into a file.
    let keyed = |own: &str| configuration(&format!("entry='task'\n[encryption]\n{own}\n[postgres]\nrole='a'")).unwrap_err();
    let why = keyed("cipher='aes-256-gcm'\nkey_id='v1'\nkey_env='AIV_SHOP_KEY'");
    assert_eq!(why.code, "A000");
    assert_eq!(why.message.to_string(), "aiv.toml · Take [encryption] out. The root key of a namespace stands in a file outside the project, and AIV_KEY_FILE has its absolute path. For a new namespace: aivk key new FILE --postgres NAMESPACE. To keep the one that AIV_SHOP_KEY has: (umask 077; set -C; printf 'NAMESPACE %s\\n' \"$AIV_SHOP_KEY\" | tr 'A-F' 'a-f' > FILE)");
    for other in ["key='pasted'", "key_env='pasted'", "key_env=''"] {
        let why = keyed(other).message.to_string();
        assert!(why.ends_with("--postgres NAMESPACE.") && !why.contains("pasted"), "{why}");
    }
}

#[test]
fn a_message_about_a_secret_shows_no_value() {
    let m = "credential-marker";
    for extra in [
        format!("[encryption]\nkey='{m}'"),
        format!("[postgres]\npassword='{m}'"),
    ] {
        let issue = manifest_error(&format!("{SERVICE}{extra}"), "A000");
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

/// The Kit puts these modules beside those of a program, so a transition has none of
/// their names either.
#[test]
fn no_module_of_a_project_has_a_name_of_the_kit() {
    let config = |name: &str| {
        format!(
            "entry='task'\n[modules.task]\nexports=['main']\n[modules.\"{name}\"]\nexports=['step']\n[transitions.\"{name}.step\"]\nbalances=['free','queued']\nmetadata=[]\ninputs=['units']\n"
        )
    };
    for name in [
        "aiv", "aiv/tx", "aiv/anything", "gleam", "aiv_entry", "aiv_rt", "aiv_json", "aiv_search",
        "aiv_value", "aiv_bridge",
    ] {
        assert!(reserved_module(name), "{name}");
        manifest_error(&config(name), "R010");
    }
    for name in ["pool", "aiv_bridges", "shop/aiv_rt", "gleam/pool"] {
        assert!(!reserved_module(name), "{name}");
        assert!(manifest(&config(name)).is_ok(), "{name}");
    }
}

/// The header of a page takes what the form lists, so a site has one spelling and nothing that
/// says more than its name and its port.
#[test]
fn a_site_with_images_is_one_origin() {
    let judge = |text: &str| form::PAGES.judge("img", text).ok();
    for text in ["none", "https://pictures.example", "https://a-1.pictures.example:8443", "https://localhost:1"] {
        assert_eq!(judge(text).as_deref(), Some(text));
    }
    let two = judge("https://b.example,https://a.example");
    assert_eq!(two.as_deref(), Some("https://a.example, https://b.example"));
    for text in [
        "https://", "https:", "pictures.example", "http://a.example", "//a.example", "HTTPS://a.example", "https://A.example",
        "https://a.example/", "https://a.example/b", "https://a.example?b", "https://*", "https://*.example", "https://a.example:*",
        "https://a.example:443", "https://a.example:0", "https://a.example:08443", "https://a.example:65536", "https://a.example:",
        "https://192.0.2.7", "https://[::1]", "https://a@b.example", "https://b\u{fc}cher.example", "https://a.example; script-src *",
        "https://a.example https://b.example", "https://a.example, https://a.example", "'self'", "data:", "any",
    ] {
        assert_eq!(judge(text), None, "{text}");
    }
}
