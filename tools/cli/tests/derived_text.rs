//! Run the generated vote against a separate, finite Aiv oracle. The oracle
//! enumerates blank strings in this corpus without calling the text library.
//! We observe the proposal at the vote boundary, before any database write.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const SPEC: &str = include_str!("../../../examples/review/product.toml");
const ORACLE: &str = include_str!("fixtures/derived_text_oracle.aivl");
const OBSERVER: &str = r#"main row =
  let doc = Document(status: Draft, title: row@title(""), content: row@content(""))
  let accepted = review.main(doc)
  #{accepted: accepted, title: doc.title, content: doc.content}
"#;

fn derive(root: &Path, args: &[&str]) -> Value {
    let output = Command::new(KIT)
        .current_dir(root)
        .args(["derive", "product.toml"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn run(root: &Path, main: &str, cases: &[Value]) -> Vec<Value> {
    let mut manifest: toml::Table = toml::from_str(
        "edition=3\nentry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']",
    )
    .unwrap();
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("main.aivl"), main).unwrap();
    let service = root.join("service");
    if service.exists() {
        // Keep the exact generated modules, imports and input contract.
        // Only the entry point changes to a pure JSON-lines observer.
        let generated: toml::Table =
            toml::from_str(&fs::read_to_string(service.join("aiv.toml")).unwrap()).unwrap();
        assert_eq!(generated["edition"].as_integer(), Some(5));
        manifest.insert("edition".into(), generated["edition"].clone());
        manifest["modules"]["main"]["imports"] = vec!["aiv/json", "domain", "review"].into();
        manifest.insert("inputs".into(), generated["inputs"].clone());
        for name in ["review", "domain"] {
            manifest["modules"]
                .as_table_mut()
                .unwrap()
                .insert(name.into(), generated["modules"][name].clone());
            let file = format!("{name}.aivl");
            fs::copy(service.join("src").join(&file), src.join(&file)).unwrap();
        }
    }
    fs::write(root.join("aiv.toml"), toml::to_string(&manifest).unwrap()).unwrap();
    let mut child = aivlang::beam_command(KIT, &[])
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .arg("run")
        .arg(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for case in cases {
        writeln!(stdin, "{case}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let rows: Vec<_> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), cases.len());
    rows
}

#[test]
fn pinned_profiles_distinguish_nonempty_from_nonblank_without_rewriting_text() {
    let values = ["", " ", "  ", "A", " A ", "0"];
    let mut cases = Vec::new();
    for title in values {
        for content in values {
            cases.push(json!({"title":title,"content":content}));
        }
    }
    // Enumerate inputs with a second implementation. The Aiv fixture decides
    // the expected vote. The first pair matches the generated preview.
    let spaces: Vec<_> = (char::MIN..=char::MAX)
        .filter(|c| c.is_whitespace())
        .collect();
    assert_eq!(spaces.len(), 25);
    for space in [
        " ",
        "\t\u{3000}\r\n",
        "\u{200b}",
        "\u{feff}",
        "\u{a0}0\u{2003}",
    ]
    .into_iter()
    .map(str::to_owned)
    .chain(
        spaces
            .into_iter()
            .filter(|c| *c != ' ')
            .map(|c| c.to_string()),
    ) {
        cases.push(json!({"title":space,"content":"x"}));
        cases.push(json!({"title":"x","content":space}));
    }
    assert_eq!(cases.len(), 94);
    let oracle = tempfile::tempdir().unwrap();
    let expected = run(oracle.path(), ORACLE, &cases);
    for (profile, fields, drift) in [
        ("nonempty", vec![], 16),
        ("title_only", vec!["title"], 6),
        ("content_only", vec!["content"], 6),
        ("both", vec!["title", "content"], 0),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut spec: toml::Table = toml::from_str(SPEC).unwrap();
        // Keep the product request fixed. Only the structured choices change.
        spec.insert(
            "requirement".into(),
            "A waiting-list offer must have a nonblank title and nonblank terms.".into(),
        );
        let doc = spec["document"].as_table_mut().unwrap();
        doc.remove("reject_blank");
        if !fields.is_empty() {
            doc.insert("reject_blank".into(), fields.clone().into());
        }
        fs::write(root.join("product.toml"), toml::to_string(&spec).unwrap()).unwrap();
        let preview = derive(root, &[]);
        let pin = preview["revision"].as_str().unwrap();
        assert_eq!(preview["requirement_interpreted"], false);
        for mode in ["--output", "--verify"] {
            let result = derive(root, &["--revision", pin, mode, "service"]);
            assert_eq!(preview["text_boundary"], result["text_boundary"]);
        }
        let query = Command::new(KIT)
            .current_dir(root)
            .args([
                "discover",
                "review.main",
                "service",
                "--args",
                "next.title",
                "--to",
                "Bool",
                "--json",
            ])
            .output()
            .unwrap();
        assert!(query.status.success(), "{query:?}");
        let discovered: Value = serde_json::from_slice(&query.stdout).unwrap();
        let expected_calls = if fields.is_empty() {
            json!([])
        } else {
            json!([{"operation":"aiv/text.nonblank","signature":"text.nonblank(String)->Bool"}])
        };
        assert_eq!(discovered["functions"], expected_calls, "{profile}");
        let observed = run(root, OBSERVER, &cases);
        let mut disagreements = 0;
        for (i, row) in observed.iter().enumerate() {
            let vote = row["accepted"].as_bool().unwrap();
            assert_eq!(vote, expected[i][profile], "{profile} {}", cases[i]);
            assert_eq!(row["title"], cases[i]["title"]);
            assert_eq!(row["content"], cases[i]["content"]);
            if i < 36 && vote != expected[i]["both"] {
                disagreements += 1;
            }
        }
        assert_eq!(disagreements, drift, "{profile}");
        assert_eq!(
            preview["text_boundary"],
            json!({"input":" ", "other_field":"x", "preserve_input":true,
                "accepted_as_title":observed[36]["accepted"],
                "accepted_as_content":observed[37]["accepted"]})
        );
    }
}
