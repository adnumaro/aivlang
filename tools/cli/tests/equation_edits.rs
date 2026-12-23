//! Exercise the real scoped editor against a source file with CRLF rows.
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};
use std::{fs, path::Path};
use tempfile::{TempDir, tempdir};

const POLICY: &str = "entry='app'
[modules.app]
exports=['main','greeting','combine','keep']
imports=['aiv/console']
grants=['Print']
";
const SOURCE: &str = "main!Print = \"λ\" |> greeting print\r\n\
greeting name =   \"Hello, \" <> name <> \"!\"  \r\n\
secret = 97931\r\n\
combine left right = left + right\r\n\
keep x = x";
const HELLO: &str = "=   \"Hello, \" <> name <> \"!\"";
/// What every card says between the signature and the calls.
const BODY: &str = "Edition 5 body only. A declaration without parameters is a value. With effects write ().
name,n |> f\"$0 $1:d\" builds a String, and stages such as print can follow. Inputs and tuple indices start at zero. Use :d only and always for Int.
";

fn project(policy: &str, source: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"), policy).unwrap();
    fs::write(root.join("src/app.aivl"), source).unwrap();
    dir
}

fn run(root: &Path, args: &[&str], input: &str) -> Output {
    let source = root.join("src/app.aivl");
    let policy = root.join("aiv.toml");
    let before = fs::read(&source).unwrap();
    let config = fs::read(&policy).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(fs::read(source).unwrap(), before);
    assert_eq!(fs::read(policy).unwrap(), config);
    assert!(!root.join("build").exists());
    out
}

fn success(out: Output) -> Value {
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn reject(out: Output, code: &str) -> Value {
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["code"], code, "{err}");
    err
}

#[test]
fn equation_cards_reveal_checked_names_types_and_effects_without_the_answer() {
    let dir = project(POLICY, SOURCE);
    let root = dir.path();
    let focused = success(run(root, &["focus", "app.greeting"], ""));
    assert_eq!(
        focused["source"],
        "greeting name =   \"Hello, \" <> name <> \"!\""
    );
    assert_eq!(focused["effects"], json!([]));
    let main = success(run(root, &["focus", "app.main"], ""));
    assert_eq!(main["effects"], json!(["Print"]));
    assert_eq!(main["source"], SOURCE.lines().next().unwrap());
    for (op, signature, header, calls) in [
        (
            "app.main",
            "main -> String",
            "main->String!Print",
            "print(String)->String\ngreeting(String)->String\n",
        ),
        (
            "app.greeting",
            "greeting name String -> String",
            "greeting name String->String",
            "",
        ),
        (
            "app.combine",
            "combine left Int right Int -> Int",
            "combine left Int right Int->Int",
            "",
        ),
        ("app.keep", "keep x -> a", "keep x->a", ""),
    ] {
        let card = success(run(root, &["teach", op, "--json"], ""));
        let issued = success(run(root, &["ticket", op], ""));
        assert_eq!(card["markdown"], issued["markdown"]);
        assert_eq!(card["markdown"], format!("{header}\n{BODY}{calls}"));
        let reference = success(run(root, &["teach", op, "--reference", "--json"], ""));
        let text = reference["markdown"].as_str().unwrap();
        for expected in [
            "edition 5",
            signature,
            "one expression",
            "Indent two spaces per level",
            "No leading =, comments or declarations",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        for hidden in ["Hello,", "secret", "97931", "left + right", "λ"] {
            assert!(!text.contains(hidden), "{text}");
        }
        if op == "app.main" {
            assert!(
                text.contains("Effects: Print") && text.contains("print(String)"),
                "{text}"
            );
        } else {
            assert!(
                text.contains("Pure.") && !text.contains("print(String)"),
                "{text}"
            );
        }
    }
    reject(run(root, &["teach", "app.secret", "--json"], ""), "C002");
    for cmd in ["focus", "ticket", "fill"] {
        reject(run(root, &[cmd, "app.secret"], "1"), "C002");
    }
}

#[test]
fn fill_only_replaces_the_expression_and_preserves_line_endings() {
    let dir = project(POLICY, SOURCE);
    let root = dir.path();
    let replacement = "\"https://example.test/β?x=1\" <> name";
    // The Kit owns the space after =. Every other byte stays.
    let expected = SOURCE.replace(HELLO, &format!("= {replacement}"));
    for ending in ["", "\n", "\r\n"] {
        let out = run(
            root,
            &["fill", "app.greeting", "--emit"],
            &format!("{replacement}{ending}"),
        );
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, expected.as_bytes());
    }
    let out = run(root, &["fill", "app.keep", "--emit"], "x\r\n");
    assert_eq!(out.stdout, SOURCE.as_bytes());
    let ok = success(run(root, &["fill", "app.combine"], "(left + right) * 2"));
    assert_eq!(ok, json!({"operation":"app.combine","ok":true}));
}

#[test]
fn indented_case_can_replace_or_be_replaced_by_a_short_expression() {
    let before = "left + right";
    let after = "case left\r\n  0 -> 0\r\n  _ -> left * right";
    for (old, new) in [(before, after), (after, before)] {
        let source = SOURCE.replace(before, old);
        let dir = project(POLICY, &source);
        let out = run(dir.path(), &["fill", "app.combine", "--emit"], new);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, SOURCE.replace(before, new).as_bytes());
    }
}

// Only for old editions. In the one syntax a case starts beside its =.
#[test]
fn gone_a_case_can_start_below_the_header() {
    let before = "left + right";
    let after = "case left {\r\n  0 -> 0\r\n  _ -> left * right\r\n}";
    let source = SOURCE.replace(before, &format!("\r\n  {after}"));
    let dir = project(POLICY, &source);
    let root = dir.path();
    let focused = success(run(root, &["focus", "app.combine"], ""));
    assert_eq!(
        focused["source"],
        format!("combine left:Int right = \r\n  {after}")
    );
    let out = run(root, &["fill", "app.combine", "--emit"], before);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, source.replace(after, before).as_bytes());
}

#[test]
fn decision_rows_are_one_editable_body_with_a_checked_fallback() {
    let rows = "left < right -> left\r\n  _ -> right";
    let source = SOURCE.replace("= left + right", &format!("=\r\n  {rows}"));
    let dir = project(POLICY, &source);
    let root = dir.path();
    let focus = success(run(root, &["focus", "app.combine"], ""));
    assert_eq!(focus["source"], format!("combine left right =\r\n  {rows}"));
    let ticket = success(run(root, &["ticket", "app.combine"], ""));
    assert_eq!(
        ticket["markdown"],
        format!("combine left Int right Int->Int\n{BODY}")
    );
    let reference = success(run(
        root,
        &["teach", "app.combine", "--reference", "--json"],
        "",
    ));
    let lesson = reference["markdown"].as_str().unwrap();
    assert!(lesson.contains("n < 0 -> 0\n_ -> n") && !lesson.contains("left < right"));
    let body = "left == right -> 0\r\n_ -> left + right\r\n";
    let expected = SOURCE.replace(
        "= left + right",
        "=\n  left == right -> 0\r\n  _ -> left + right",
    );
    let out = run(root, &["fill", "app.combine", "--emit"], body);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, expected.as_bytes());
    let edits = json!([{"operation":"app.combine","base":ticket["base"],"body":body}]);
    let batch = success(run(
        root,
        &["compose", "--allow", "app.combine"],
        &edits.to_string(),
    ));
    assert_eq!(batch["modules"]["app"], expected);
    let out = run(root, &["fill", "app.combine", "--emit"], "left + right");
    assert_eq!(out.stdout, SOURCE.as_bytes());
    let inline = project(POLICY, SOURCE);
    let out = run(inline.path(), &["fill", "app.combine", "--emit"], body);
    assert_eq!(out.stdout, expected.as_bytes());
    reject(
        run(root, &["fill", "app.combine"], &format!("{body}rogue = 1")),
        "C004",
    );
    reject(
        run(root, &["fill", "app.combine"], "left > right -> 1"),
        "P003",
    );
}

#[test]
fn scoped_edits_treat_leading_bindings_and_their_result_as_one_body() {
    let rows = "let total = left + right\r\n  total < 0 -> 0\r\n  _ -> total";
    let source = SOURCE.replace("= left + right", &format!("=\r\n  {rows}"));
    let dir = project(POLICY, &source);
    let root = dir.path();
    let focus = success(run(root, &["focus", "app.combine"], ""));
    assert_eq!(focus["source"], format!("combine left right =\r\n  {rows}"));
    let ticket = success(run(root, &["ticket", "app.combine"], ""));
    for body in [
        "let total = left + right\nlet n = total * 2\nn",
        "let total = case left\n  0 -> right\n  _ -> left + right\nlet n = total * 2\nn",
        "let n = left + right\nn == 0 -> 0\n_ -> n",
        "left + right",
    ] {
        let rows = if body.starts_with("let") { "\n  " } else { " " };
        let body_rows = body.replace('\n', "\n  ");
        let expected = SOURCE.replace("= left + right", &format!("={rows}{body_rows}"));
        let out = run(root, &["fill", "app.combine", "--emit"], body);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, expected.as_bytes());
        let edits = json!([{"operation":"app.combine","base":ticket["base"],"body":body}]);
        let batch = success(run(
            root,
            &["compose", "--allow", "app.combine"],
            &edits.to_string(),
        ));
        assert_eq!(batch["modules"]["app"], expected);
    }
    for body in [
        "let n = left + right\nn\nrogue = 2",
        "let n = left + right\nn > 0 -> 0\nlet x = 1\n_ -> x",
        "let n = left + right extra = 1\nn",
        "let n = left + right } fn injected() { 1\nn",
        "let n = left + right\nn // comment",
    ] {
        reject(run(root, &["fill", "app.combine"], body), "C004");
        let edits = json!([{"operation":"app.combine","base":ticket["base"],"body":body}]);
        reject(
            run(
                root,
                &["compose", "--allow", "app.combine"],
                &edits.to_string(),
            ),
            "C004",
        );
    }
    reject(
        run(
            root,
            &["fill", "app.combine"],
            "let n = left + right\nn > 0",
        ),
        "C008",
    );
}

#[test]
fn equation_replies_cannot_add_comments_or_declarations() {
    let dir = project(POLICY, SOURCE);
    let root = dir.path();
    for body in [
        "",
        "   ",
        "x\n\n",
        "\nx",
        "x\r",
        "x\rinjected = 1",
        "x\ninjected = 1",
        "x\r\ninjected = 1",
        "x\n    injected = 1",
        "case x\n  _ -> x\ninjected = 1",
        "x\u{2028}injected = 1",
        "x /// hidden",
        "x // comment",
        "x //// module",
        "x injected = 1",
        "x } fn injected() { 1",
        "= x",
    ] {
        reject(run(root, &["fill", "app.keep", "--emit"], body), "C004");
    }
    for body in ["x x", "x 77", "x }", "x\nmain!Print = Nil"] {
        let out = run(root, &["fill", "app.keep", "--emit"], body);
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        let err: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(err["ok"], false, "{err}");
    }
}

#[test]
fn signatures_and_reachable_effects_remain_fixed_including_other_exports() {
    let dir = project(POLICY, SOURCE);
    let root = dir.path();
    reject(run(root, &["fill", "app.main"], "\"λ\""), "C005");
    reject(run(root, &["fill", "app.main"], "Nil"), "C008");
    reject(run(root, &["fill", "app.keep"], "x + 1"), "C008");
    reject(run(root, &["fill", "app.combine"], "left == right"), "C008");
    let policy = "entry='app'\n[modules.app]\nexports=['main','value','keep']";
    let source = "main = value(1)\nvalue n Int = n\nkeep x = case value(0)\n  _ -> x";
    let dir = project(policy, source);
    let root = dir.path();
    let body = "case n\n  0 -> 0\n  _ -> keep(n)";
    let err = reject(run(root, &["fill", "app.value"], body), "C008");
    assert!(
        err["message"].as_str().unwrap().contains("app.keep"),
        "{err}"
    );
}

#[test]
fn recursion_cannot_specialize_a_private_helper_reachable_from_main() {
    let policy = "entry='app'\n[modules.app]\nexports=['main','value']";
    let source = "main = 1 |> value keep\nvalue n Int = n\nkeep x = case value(0)\n  _ -> x";
    let dir = project(policy, source);
    let root = dir.path();
    let body = "case n\n  0 -> 0\n  _ -> keep(n)";
    let err = reject(run(root, &["fill", "app.value"], body), "C008");
    assert!(
        err["message"].as_str().unwrap().contains("app.keep"),
        "{err}"
    );
    let ticket = success(run(root, &["ticket", "app.value"], ""));
    let proposal = json!([{"operation":"app.value","base":ticket["base"],"body":body}]);
    reject(
        run(
            root,
            &["compose", "--allow", "app.value"],
            &proposal.to_string(),
        ),
        "C008",
    );
}

#[test]
fn implicit_imports_never_supply_authority_or_silently_add_reachable_effects() {
    let policy = "entry='app'\n[modules.app]\nexports=['main']\n";
    for (permissions, diagnostic) in [
        ("grants=['Print']", "A002"),
        ("imports=['aiv/console']", "E301"),
        ("imports=['aiv/console']\ngrants=['Print']", "C005"),
    ] {
        let dir = project(&format!("{policy}{permissions}"), "main!Print = \"old\"");
        reject(
            run(dir.path(), &["fill", "app.main"], "print(\"new\")"),
            diagnostic,
        );
    }
}

#[test]
fn protected_intent_is_checked_during_edits_and_prose_stays_out_of_cards() {
    let policy = format!("{POLICY}\n[intent.'app.main']\ngoal='internal_note'\nvia='app.greeting'");
    let dir = project(&policy, SOURCE);
    let root = dir.path();
    let ticket = success(run(root, &["ticket", "app.main"], ""));
    assert!(
        !ticket["markdown"]
            .as_str()
            .unwrap()
            .contains("internal_note")
    );
    let body = "print(\"Hello\")";
    reject(run(root, &["fill", "app.main", "--emit"], body), "D001");
    let proposal = json!([{"operation":"app.main","base":ticket["base"],"body":body}]);
    reject(
        run(
            root,
            &["compose", "--allow", "app.main"],
            &proposal.to_string(),
        ),
        "D001",
    );
    for (code, guidance) in [
        ("P003", "Indent continuation lines"),
        ("D001", "direct call"),
    ] {
        let advice = success(run(root, &["teach", "--error", code, "--json"], ""));
        assert!(
            advice["markdown"].as_str().unwrap().contains(guidance),
            "{advice}"
        );
    }
}

#[test]
fn compose_rechecks_each_equation_and_the_combined_byte_ranges() {
    let dir = project(POLICY, SOURCE);
    let root = dir.path();
    let ticket = success(run(root, &["ticket", "app.greeting"], ""));
    let base = &ticket["base"];
    let command = [
        "compose",
        "--allow",
        "app.greeting",
        "--allow",
        "app.combine",
    ];
    let greeting = json!({"operation":"app.greeting","base":base,"body":"name <> \"β\"\n"});
    let second = "case left\n  0 -> 0\n  _ -> right * left";
    let combine = json!({"operation":"app.combine","base":base,"body":second});
    let expected = SOURCE
        .replace(HELLO, "= name <> \"β\"")
        .replace("left + right", second);
    let batch = json!([combine, greeting]).to_string();
    for edits in [&batch, &json!([greeting, combine]).to_string()] {
        let revised = success(run(root, &command, edits));
        assert_eq!(
            revised,
            json!({"ok":true, "base":base, "modules":{"app":expected}})
        );
    }
    for (body, code) in [("left\nrogue = 1", "C004"), ("left == right", "C008")] {
        let bad = json!({"operation":"app.combine","base":base,"body":body});
        reject(
            run(root, &command, &json!([greeting, bad]).to_string()),
            code,
        );
    }
    fs::write(root.join("src/app.aivl"), SOURCE.replace("97931", "1")).unwrap();
    reject(run(root, &command, &batch), "C006");
}

#[test]
fn ordinary_inferred_functions_still_need_explicit_signatures() {
    for edition in [1, 2, 3] {
        let policy = format!("edition={edition}\nentry='app'\n[modules.app]\nexports=['main']");
        let dir = project(&policy, "pub pure main() { 42 }");
        reject(
            run(dir.path(), &["teach", "app.main", "--json"], ""),
            "C003",
        );
        for cmd in ["focus", "ticket", "fill"] {
            reject(run(dir.path(), &[cmd, "app.main"], "0"), "C003");
        }
    }
}
