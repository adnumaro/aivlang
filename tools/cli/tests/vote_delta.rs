#![cfg(feature = "server")]
//! Differential observation of the packaged, pure Document -> Bool vote.
//! Only the two enum cases are exhaustive. Strings use six fixed representatives.
//! A match cannot approve a delivery, establish equivalence or test the access gate.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Output};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const SPEC: &str = include_str!("../../../examples/review/product.toml");
type Case = (&'static str, &'static str, &'static str);
const OUTSIDE: Case = ("Draft", "Z", "A");

fn run(root: &Path, program: &str, args: &[&str]) -> Output {
    aivlang::beam_command(program, &[])
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

fn kit(root: &Path, args: &[&str]) -> Value {
    let output = run(root, KIT, args);
    assert!(output.status.success(), "{args:?} {output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

// Pin the checked constructor layout before passing synthetic tuples to BEAM.
// A new field or tag must trigger review of the profile, never silent truncation.
fn scope(root: &Path) -> Vec<Case> {
    let context = kit(root, &["context", "domain", "service", "--types", "--json"]);
    let types = &context["types"];
    assert_eq!(
        types["domain.Document"]["constructors"],
        json!(["Document(status Status, title String, content String)"])
    );
    let statuses = ["Draft", "Published"];
    assert_eq!(types["domain.Status"]["constructors"], json!(statuses));
    let texts = ["", " ", "  ", "A", " A ", "0"];
    let mut cases = Vec::new();
    for status in statuses {
        for title in texts {
            for content in texts {
                cases.push((status, title, content));
            }
        }
    }
    assert_eq!(cases.len(), 72);
    cases
}

struct Observed {
    policy: String,
    rows: Vec<(Case, bool)>,
    outside: bool,
}

fn observe(fields: &[&str], minimum: i64, mutant: bool) -> Observed {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut spec: toml::Table = toml::from_str(SPEC).unwrap();
    spec["requirement"] = "Review documents under the selected publication policy.".into();
    spec["publication"]["minimum"] = minimum.into();
    spec["document"]
        .as_table_mut()
        .unwrap()
        .insert("reject_blank".into(), fields.to_vec().into());
    fs::write(root.join("product.toml"), toml::to_string(&spec).unwrap()).unwrap();
    let preview = kit(root, &["derive", "product.toml"]);
    let revision = preview["revision"].as_str().unwrap();
    let pinned = |mode| {
        [
            "derive",
            "product.toml",
            "--revision",
            revision,
            mode,
            "service",
        ]
    };
    let generated = kit(root, &pinned("--output"));
    assert_eq!(generated["access"]["vote"], "predicate");
    assert_eq!(generated["access"]["minimum"], minimum);
    if mutant {
        // A type-correct change outside the profile still invalidates the pinned tree.
        fs::write(
            root.join("service/src/document.aivl"),
            "main next = next.title != \"\" && next.content != \"\" && next.title != \"Z\"\n",
        )
        .unwrap();
        let check = run(root, KIT, &pinned("--verify"));
        assert!(!check.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&check.stderr).unwrap()["code"],
            "S004"
        );
    }
    let mut cases = scope(root);
    let build = run(root, KIT, &["build", "service"]);
    assert!(build.status.success(), "{build:?}");
    cases.push(OUTSIDE);
    fs::write(root.join("cases.json"), serde_json::to_vec(&cases).unwrap()).unwrap();
    fs::write(root.join("observe.escript"), OBSERVER).unwrap();
    // Each package gets a fresh VM. Neither the service nor its database is started.
    let out = run(
        root,
        "escript",
        &["observe.escript", "service/build/document.escript"],
    );
    assert!(out.status.success(), "{out:?}");
    let mut votes: Vec<bool> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(votes.len(), cases.len());
    assert_eq!(cases.pop(), Some(OUTSIDE));
    Observed {
        policy: generated["access"]["policy"].as_str().unwrap().to_string(),
        outside: votes.pop().unwrap(),
        rows: cases.into_iter().zip(votes).collect(),
    }
}

fn opened(before: &Observed, after: &Observed) -> Vec<Case> {
    assert_eq!(before.rows.len(), after.rows.len());
    before
        .rows
        .iter()
        .zip(&after.rows)
        .filter_map(|(&(x, old), &(y, new))| {
            assert_eq!(x, y);
            (!old && new).then_some(x)
        })
        .collect()
}

#[test]
fn compiled_votes_can_change_in_both_directions_or_hide_a_real_change() {
    let base = observe(&[], 2, false);
    let both = observe(&["title", "content"], 2, false);
    assert_eq!(base.policy, both.policy);
    assert!(opened(&base, &both).is_empty());
    let closed = opened(&both, &base);
    assert_eq!(closed.len(), 32);
    assert_eq!(closed[0], ("Draft", " ", " "));

    let title = observe(&["title"], 2, false);
    let content = observe(&["content"], 2, false);
    let openings = opened(&title, &content);
    let closures = opened(&content, &title);
    assert_eq!((openings.len(), closures.len()), (12, 12));
    assert_eq!(openings[0], ("Draft", " ", "A"));
    assert_eq!(closures[0], ("Draft", "A", " "));

    // A quorum change lies outside the vote even if every String were tested.
    let quorum = observe(&[], 3, false);
    assert_ne!(base.policy, quorum.policy);
    assert_eq!(base.rows, quorum.rows);
    let mutant = observe(&[], 2, true);
    assert_eq!(base.rows, mutant.rows);
    assert!(base.outside && !mutant.outside, "{OUTSIDE:?}");
}

// Only load the Kit's own temporary build. Call the exported Aiv operation
// directly without adding a raw transaction mode to a guarded application.
const OBSERVER: &str = r#"#!/usr/bin/env escript
%%! -noinput
-mode(compile).
main([File]) ->
    spawn(fun() -> receive after 5000 -> halt(70) end end),
    {ok, Sections} = escript:extract(File, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    lists:foreach(fun({Path, Bytes}) ->
        Name = list_to_atom(filename:rootname(Path)),
        {module, Name} = code:load_binary(Name, Path, Bytes)
    end, Files),
    {ok, Cases} = file:read_file("cases.json"),
    io:put_chars(json:encode([vote(Row) || Row <- json:decode(Cases)])).

vote([Tag, Title, Content]) ->
    Status = case Tag of <<"Draft">> -> draft; <<"Published">> -> published end,
    'aivapp@@document':main({document, Status, Title, Content}).
"#;
