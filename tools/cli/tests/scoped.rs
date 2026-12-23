//! The compact operation card travels in a ticket. The author can request
//! the full API lesson separately, without changing the ticket or project.
use serde_json::Value;
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

/// What every card says between the signature and the calls.
const BODY: &str = "Edition 5 body only. A declaration without parameters is a value. With effects write ().
name,n |> f\"$0 $1:d\" builds a String, and stages such as print can follow. Inputs and tuple indices start at zero. Use :d only and always for Int.
";

fn project(manifest: &str, sources: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    for (name, source) in sources {
        fs::write(dir.path().join("src").join(name), source).unwrap();
    }
    dir
}

fn cli(root: &Path, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{args:?} {out:?}"
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn cards(dir: &TempDir, gleam: bool, expected: &str) -> String {
    let mut teach = vec!["teach", "app.main", "--json"];
    let mut ticket = vec!["ticket", "app.main"];
    if gleam {
        teach.push("--gleam");
        ticket.push("--gleam");
    }
    let scoped = cli(dir.path(), &teach);
    assert_eq!(scoped["markdown"], expected);
    assert_eq!(scoped["markdown"], cli(dir.path(), &ticket)["markdown"]);
    teach.push("--reference");
    let full = cli(dir.path(), &teach);
    assert!(!dir.path().join("build").exists());
    full["markdown"].as_str().unwrap().to_string()
}

#[test]
fn all_aiv_editions_show_the_written_alias_and_one_effect() {
    let source = r#"import aiv/console.{println as say} as _
import aiv/dict
pub command main() -> Nil ! {Print} { say(secret()) }
pure secret() -> String { "hidden answer" }"#;
    for edition in 1..=3 {
        let config = format!(
            "edition={edition}\nentry='app'\n[modules.app]\nexports=['main']\nimports=['aiv/console','aiv/dict']\ngrants=['Print']"
        );
        let dir = project(&config, &[("app.aivl", source)]);
        let full = cards(
            &dir,
            false,
            "pub command main()->Nil!Print\nBody only.\nsay(String)->Nil\n",
        );
        assert!(full.contains(&format!("Aiv edition {edition}")));
        assert!(
            full.contains("aiv/console.println fn(String) -> Nil as say"),
            "{full}"
        );
        assert!(full.contains("aiv/dict.size"), "{full}");
        assert!(!full.contains("secret") && !full.contains("hidden answer"));
    }
}

#[test]
fn gleam_cards_use_the_checked_sidecar_and_qualified_alias() {
    let manifest = r#"entry='app'
[modules.app]
imports=['math']
exports=['main']
grants=['Print']
[modules.app.effects]
main=['Print']
[modules.math]
exports=['inc','dec']
[modules.math.effects]
inc=[]
dec=[]"#;
    let dir = project(
        manifest,
        &[
            (
                "app.gleam",
                "import math as m\npub fn main() -> Int { echo m.inc(4) }",
            ),
            (
                "math.gleam",
                "pub fn inc(n: Int) -> Int { n+1 }\npub fn dec(n: Int) -> Int { n-1 }",
            ),
        ],
    );
    let full = cards(
        &dir,
        true,
        "pub fn main()->Int!Print\nGleam body only.\nm.inc(Int)->Int\n",
    );
    assert!(
        full.contains("Gleam with Aiv policy") && full.contains("math.dec fn(Int) -> Int as m.dec"),
        "{full}"
    );
}

#[test]
fn generated_json_calls_stay_out_of_cards_but_remain_resolved() {
    let manifest = r#"entry='app'
[modules.app]
exports=['main']
imports=['aiv/json']
[intent.'app.main']
via='aiv/json.get'"#;
    let source = r#"main req = #{count:req@qty(0),enabled:req@active(False),nested:#{key:req@id,display:req@name("")}}"#;
    let dir = project(manifest, &[("app.aivl", source)]);
    let full = cards(&dir, false, &format!("main req Value->Value\n{BODY}"));
    assert!(
        full.contains("json.has(v,k)") && full.contains("json.get(Value, String)"),
        "{full}"
    );
    let description = cli(dir.path(), &["describe", "app.main", "--json"]);
    let calls = description["inferred"]["calls"].as_array().unwrap();
    for name in [
        "aiv/json.get",
        "aiv/json.integer",
        "aiv/json.value",
        "aiv/json.obj",
    ] {
        assert!(calls.iter().any(|call| call == name), "{calls:?}");
    }
    let mixed = r#"main req =
  let key = req@key("")
  #{raw:req@qty,explicit:json.get(req,key),again:json.get(req,"q" <> key)}"#;
    let dir = project(manifest, &[("app.aivl", mixed)]);
    cards(
        &dir,
        false,
        &format!("main req Value->Value\n{BODY}json.get(Value,String)->Value\n"),
    );
}

#[test]
fn equation_cards_hide_indirect_helpers_and_self_calls() {
    let manifest = "entry='app'\n[modules.app]\nexports=['main']";
    let dir = project(
        manifest,
        &[(
            "app.aivl",
            "main = take(1) + take(2)\ntake x = nested(x)\nnested x = x + 1\nsecret = 0",
        )],
    );
    cards(&dir, false, &format!("main->Int\n{BODY}take(Int)->Int\n"));
    let dir = project(
        &format!("{manifest}\nimports=['aiv/json']"),
        &[(
            "app.aivl",
            "main r =\n  r@n(0) > 0 -> main(#{n:0})\n  _ -> r",
        )],
    );
    cards(&dir, false, &format!("main r Value->Value\n{BODY}"));
}

#[test]
fn compact_syntax_errors_have_targeted_reference_cards() {
    let dir = tempdir().unwrap();
    for (code, terms) in [
        ("P004", ["r@qty(0)", "#{", "$$"]),
        ("T003", ["String", "n Int", "json.array(xs)"]),
    ] {
        let reply = cli(dir.path(), &["teach", "--error", code, "--json"]);
        let card = reply["markdown"].as_str().unwrap();
        assert!(terms.iter().all(|term| card.contains(term)), "{card}");
    }
}

#[test]
fn scoped_parameter_fields_follow_typed_reads_and_shadowing() {
    let dir = project(
        "entry='app'\n[modules.app]\nexports=['main','inspect']\nimports=['data']\n[modules.data]\nexports=[]",
        &[
            (
                "data.aivl",
                "Row(a) = Row(count Int, visible Bool, value a, unused String)",
            ),
            (
                "app.aivl",
                r#"main = 0
inspect row Row(String) =
  let n = row.count + row.count
  case n
    0 if row.visible -> row.value
    _ ->
      let row = Row(count: 1, visible: True, value: 2, unused: "internal")
      row.unused"#,
            ),
        ],
    );
    let card = cli(dir.path(), &["teach", "app.inspect", "--json"]);
    assert_eq!(
        card["markdown"],
        format!(
            "inspect row Row(String)->String\n{BODY}row.count Int\nrow.value String\nrow.visible Bool\n"
        )
    );
    assert_eq!(
        card["markdown"],
        cli(dir.path(), &["ticket", "app.inspect"])["markdown"]
    );
}

#[test]
fn approval_card_names_the_domain_id_and_only_the_required_properties() {
    let root = Path::new("../../examples/approval");
    let card = cli(root, &["teach", "main.allowed", "--json"]);
    assert_eq!(
        card["markdown"],
        format!(
            "allowed chapter Chapter policy Policy->Bool\n{BODY}chapter.approvers List(ApproverId)\npolicy.minimum Int\ndistinct_count(List(a))->Int\n"
        )
    );
}
