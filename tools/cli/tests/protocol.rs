//! Exercise the compiler and actual BEAM entry points. No database is required.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const TX_MANIFEST: &str = include_str!("../../../examples/protocol/aiv.toml");
const DOMAIN: &str = include_str!("../../../examples/protocol/src/domain.aivl");
const VOTE: &str = include_str!("../../../examples/protocol/src/reserve.aivl");
const VIEW: &str = include_str!("../../../examples/protocol/view/src/main.aivl");
const VIEW_MANIFEST: &str = include_str!("../../../examples/protocol/view/aiv.toml");

fn fixture(manifest: &str, src: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("aiv.toml"), manifest).unwrap();
    if manifest.contains("modules.domain") {
        fs::write(root.join("src/domain.aivl"), DOMAIN).unwrap();
        fs::write(root.join("src/reserve.aivl"), src).unwrap();
    } else {
        fs::write(root.join("src/main.aivl"), src).unwrap();
    }
    dir
}

fn kit(mode: &str, path: &Path) -> Command {
    let mut cmd = Command::new(KIT);
    cmd.arg(mode)
        .arg(path)
        .env("ERL_FLAGS", "+S 1:1 +A 1")
        .env_remove("AIV_TEST_DATABASE_URL")
        .env_remove("AIV_DATABASE_URL")
        .env_remove("AIV_ADMIN_DATABASE_URL")
        .env_remove("AIV_PROTOCOL_SECRET");
    cmd
}

#[track_caller]
fn checked(mode: &str, path: &Path, code: &str) -> Value {
    let out = kit(mode, path).arg("--json").output().unwrap();
    assert_eq!(
        out.status.success(),
        code.is_empty(),
        "expected {code} at {mode}, output {out:?}"
    );
    let payload: Value = serde_json::from_slice(if out.status.success() {
        &out.stdout
    } else {
        &out.stderr
    })
    .unwrap();
    assert_eq!(payload["ok"], code.is_empty(), "{payload}");
    if !code.is_empty() {
        assert_eq!(payload["code"], code, "{payload}");
        if code.starts_with('L') {
            assert!(
                payload["line"].is_number() && payload["column"].is_number(),
                "{payload}"
            );
        }
    }
    payload
}

#[track_caller]
fn expect(manifest: &str, src: &str, code: &str) {
    let dir = fixture(manifest, src);
    checked("check", dir.path(), code);
}

#[test]
fn the_kit_exposes_only_protocol_sites_and_keeps_source_positions() {
    let out = checked("protocol", Path::new("../../examples/protocol"), "");
    let steps = out["steps"].as_array().unwrap();
    let names = steps
        .iter()
        .map(|s| s["action"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, ["begin", "inspect", "commit", "cancel"]);
    for step in steps {
        let at = step["offset"].as_u64().unwrap() as usize;
        assert!(VOTE[at..].starts_with("protocol."), "{step}");
        assert_eq!(step["operation"], "reserve.main");
    }
    assert_eq!(steps[2]["origin"], steps[3]["origin"]);
    assert_eq!(steps[0]["binds"], steps[2]["origin"]);
    assert!(!out.to_string().contains("invalid"));
    let bad = fixture(
        TX_MANIFEST,
        &VOTE.replace("protocol.commit(t)", "protocol.cancel(t,\"x\")"),
    );
    checked("protocol", bad.path(), "");
    fs::write(
        bad.path().join("src/reserve.aivl"),
        VOTE.replace("  key !=", "  let consumed = protocol.commit(t)\n  key !="),
    )
    .unwrap();
    let out = checked("protocol", bad.path(), "L003");
    assert_eq!(out["line"], 5);
}

fn loan() -> String {
    VOTE.replace("  key !=", "  let b = protocol.borrow(t)\n  key !=")
}

#[cfg(feature = "server")]
fn vote(src: &str) {
    let dir = fixture(TX_MANIFEST, src);
    let mut child = kit("run", dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for seats in [0, 1, 8, 9] {
        let frame =
            json!({"intent":{"id":"a","key":"r","version":0,"value":{"seats":seats}},"state":{}});
        writeln!(stdin, "{frame}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let lines = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .collect::<Vec<_>>();
    let cancel = json!({"reject":"invalid"});
    let commit = json!({"commit":true});
    assert_eq!(lines, [cancel.clone(), commit.clone(), commit, cancel]);
}

#[test]
#[cfg(feature = "server")]
fn named_predicate_and_bounded_closure_cast_the_same_real_votes() {
    vote(VOTE);
    vote(&loan().replace("protocol.inspect(t,valid)", "valid(protocol.read(b))"));
    vote(&VOTE.replace("protocol.inspect(t,valid)", "valid(next)"));
}

#[test]
fn transactions_are_bound_to_the_actual_proposal_and_one_terminal_vote() {
    // These bodies no longer give next its type.
    let typed = loan().replace("main key next", "main key String next Reservation");
    for (before, replacement, code) in [
        (
            "protocol.begin(next)",
            "1 |> Reservation protocol.begin",
            "L001",
        ),
        (
            "let b =",
            "let second = protocol.begin(next)\n  let b =",
            "L001",
        ),
        (
            "let b =",
            "let early = protocol.commit(t)\n  let b =",
            "L003",
        ),
        (
            "let b =",
            "let early = protocol.cancel(t,\"x\")\n  let b =",
            "L003",
        ),
        ("let b =", "let alias = t\n  let b =", "L003"),
        (
            "protocol.commit(t)",
            "main(key <> \"!\",next,prior)",
            "L001",
        ),
        (
            "protocol.inspect(t,valid)",
            "protocol.inspect(b,valid)",
            "T001",
        ),
    ] {
        expect(TX_MANIFEST, &typed.replace(before, replacement), code);
    }
    let raw = TX_MANIFEST.replace("\"domain\"", "\"domain\",\"aiv/tx\"");
    expect(&raw, &VOTE.replace("protocol.commit(t)", "Commit"), "L004");
    let omit = typed.split("\n  let t").next().unwrap().to_owned() + " Commit\n";
    expect(&raw, &omit, "L001");
}

#[test]
fn loans_cannot_escape_through_closures_generic_helpers_or_collections() {
    for (expr, code) in [
        ("[b]", "L002"),
        ("#(b,1)", "L002"),
        ("identity(b)", "L002"),
        ("case b\n    saved -> saved", "L002"),
    ] {
        let source = format!(
            "identity x = x\n{}",
            loan().replace("  key !=", &format!("  let leaked = {expr}\n  key !="))
        );
        expect(TX_MANIFEST, &source, code);
    }
}

#[test]
fn synchronous_callbacks_do_not_expand_effect_grants() {
    let manifest = TX_MANIFEST
        .replace("\"domain\"", "\"domain\",\"aiv/console\"")
        .replace(
            "[modules.reserve]",
            "[modules.reserve]\ngrants = [\"Print\"]",
        );
    let effectful = VOTE.replace(
        "valid r Reservation = r.seats > 0 && r.seats <= 8",
        "valid r Reservation!Print =\n  let _ = print(\"observed\")\n  r.seats > 0",
    );
    expect(&manifest, &effectful, "E201");
    expect(
        &manifest,
        &effectful.replace("Reservation,Nil) =", "Reservation,Nil)!Print ="),
        "E207",
    );
    let impure = VIEW.replace(
        "answer generation current =",
        "answer generation current!Print =\n  let logged = print(\"observed\")",
    );
    expect(VIEW_MANIFEST, &impure, "L005");
}

#[test]
fn reopened_view_rejects_late_answers_in_the_actual_vm() {
    run_view(Path::new("../../examples/protocol/view"));
}

fn run_view(path: &Path) {
    let out = kit("run", path).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"applied\n");
    assert!(out.stderr.is_empty());
}

#[test]
fn tickets_are_affine_and_distinguish_views_even_with_identical_keys() {
    for (before, after, code) in [
        (
            "  let fresh = protocol.reopen(old)\n  let ticket = protocol.ask(fresh)",
            "  let ticket = protocol.ask(old)\n  let fresh = protocol.reopen(old)",
            "L003",
        ),
        (
            "  let fresh = protocol.reopen(old)\n  let ticket = protocol.ask(fresh)",
            "  let ticket = protocol.ask(old)\n  let closed_old = protocol.close(old)\n  let fresh = protocol.open(\"screen\",generation)",
            "L003",
        ),
        (
            "let outcome =",
            "let abandoned = protocol.drop(ticket)\n  let outcome =",
            "L003",
        ),
        (
            "let outcome =",
            "let another = protocol.open(\"screen\",generation)\n  let outcome =",
            "L004",
        ),
        (
            "let closed =",
            "let reused = protocol.drop(ticket)\n  let closed =",
            "L003",
        ),
        (
            "let closed =",
            "let expired = protocol.close(fresh)\n  let closed =",
            "L003",
        ),
        ("let closed = protocol.close(fresh)\n  ", "", "L004"),
        ("let ticket =", "let copy = fresh\n  let ticket =", "L003"),
        (
            "let ticket = protocol.ask(fresh)",
            "let ticket = protocol.ask(old)",
            "L003",
        ),
    ] {
        expect(VIEW_MANIFEST, &VIEW.replace(before, after), code);
    }
    let known = VIEW.replace(
        "protocol.open(\"screen\",generation)",
        "protocol.open(\"screen\",4)",
    );
    expect(
        VIEW_MANIFEST,
        &known.replace("ticket,current", "ticket,4"),
        "L003",
    );
    expect(
        VIEW_MANIFEST,
        &known.replace("ticket,current", "ticket,5"),
        "",
    );
}

#[test]
fn legitimate_drop_and_path_sensitive_cancellation_compile() {
    let source = VIEW.replace(
        "let outcome =",
        "let abandoned = protocol.ask(fresh)\n  let dropped = protocol.drop(abandoned)\n  let outcome =",
    );
    expect(VIEW_MANIFEST, &source, "");
    let left = VIEW.replace(
        "protocol.close(fresh)",
        "case current == generation\n    True -> protocol.close(fresh)\n    False -> Nil",
    );
    expect(VIEW_MANIFEST, &left, "L004");
    expect(
        VIEW_MANIFEST,
        &left.replace("False -> Nil", "False -> protocol.close(fresh)"),
        "",
    );
    expect(
        VIEW_MANIFEST,
        &VIEW.replace(
            "let fresh =",
            "let abandoned = protocol.ask(old)\n  let fresh =",
        ),
        "",
    );
}

#[test]
fn comparison_on_a_fixed_typed_vote() {
    let direct = VOTE.replace("protocol.inspect(t,valid)", "valid(next)");
    let ordinary = direct
        .replace("  let t = protocol.begin(next)\n", "")
        .replace("protocol.commit(t)", "Commit")
        .replace("protocol.cancel(t,", "Reject(");
    let explicit = loan().replace("protocol.inspect(t,valid)", "valid(protocol.read(b))");
    let labels = ["ordinary", "direct", "inspect", "loan"];
    let projects = [
        fixture(&TX_MANIFEST.replace("aiv/protocol", "aiv/tx"), &ordinary),
        fixture(TX_MANIFEST, &direct),
        fixture(TX_MANIFEST, VOTE),
        fixture(TX_MANIFEST, &explicit),
    ];
    let mut costs: [Vec<u128>; 4] = std::array::from_fn(|_| Vec::new());
    for i in 0..14 {
        for offset in 0..4 {
            let j = (i + offset) % 4;
            let start = Instant::now();
            checked("check", projects[j].path(), "");
            if i >= 2 {
                costs[j].push(start.elapsed().as_micros())
            }
        }
    }
    for (i, samples) in costs.iter_mut().enumerate() {
        samples.sort_unstable();
        let source = [&ordinary, &direct, VOTE, &explicit][i];
        let tokens = tiktoken_rs::o200k_base_singleton()
            .encode_ordinary(source)
            .len();
        println!(
            "{}",
            json!({"variant":labels[i],"check_us":samples,"o200k":tokens})
        );
    }
}

#[test]
fn discovery_uses_the_same_callback_and_entry_boundaries() {
    let query = |operation: &str, path: &str, args: &[&str]| {
        let out = Command::new(KIT)
            .args(["discover", operation, path, "--json"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let data: Value = serde_json::from_slice(&out.stdout).unwrap();
        data["functions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["operation"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    let tx = query(
        "reserve.main",
        "../../examples/protocol",
        &["--from", "Transaction(next)", "--to", "Bool"],
    );
    assert!(tx.iter().any(|op| op == "aiv/protocol.inspect"), "{tx:?}");
    assert!(
        query(
            "main.answer",
            "../../examples/protocol/view",
            &["--name", "protocol.inspect"]
        )
        .is_empty()
    );
    assert!(
        query("main.main", "../../examples/protocol/view", &["--all"])
            .iter()
            .all(|op| !op.starts_with("aiv/protocol."))
    );
}

fn checked_card(path: &Path) -> String {
    let invoke = |mode| {
        let out = Command::new(KIT)
            .args([mode, "reserve.main"])
            .arg(path)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let card = invoke("teach");
    let ticket: Value = serde_json::from_str(&invoke("ticket")).unwrap();
    assert_eq!(ticket["markdown"], card);
    card
}

#[test]
fn operation_cards_include_resolved_callbacks_once_without_strengthening_intent() {
    let card = checked_card(Path::new("../../examples/protocol"));
    let signature = "valid(Reservation)->Bool";
    assert_eq!(card.lines().filter(|line| *line == signature).count(), 1);
    assert!(!card.contains("r.seats"));
    let tokens = |s: &str| tiktoken_rs::o200k_base_singleton().encode_ordinary(s).len();
    let previous = card.replace(&format!("{signature}\n"), "");
    println!(
        "reservation card with callback {} bytes / {} tokens, without {} bytes / {} tokens",
        card.len(),
        tokens(&card),
        previous.len(),
        tokens(&previous)
    );

    // A named callback and an ordinary direct call have different contracts.
    let manifest = format!("{TX_MANIFEST}\n[intent.'reserve.main']\nvia='reserve.valid'\n");
    expect(&manifest, VOTE, "D001");
    let both = VOTE
        .replace("main key next", "main key String next")
        .replace("key != \"\"", "valid(next)");
    let direct = fixture(&manifest, &both);
    assert_eq!(checked_card(direct.path()).matches(signature).count(), 1);
    expect(
        &manifest.replace("via='reserve.valid'", "via='aiv/protocol.inspect'"),
        VOTE,
        "",
    );
}

#[test]
fn callback_spelling_names_its_module_and_grants_still_apply() {
    let manifest = TX_MANIFEST.replace(
        "imports = [\"aiv/protocol\", \"domain\"]",
        "imports = [\"aiv/protocol\", \"domain\", \"aiv/tx\", \"review\"]\ncalls = ['review.valid']",
    ) + "\n[modules.review]\nimports = ['domain']\nexports = ['valid']\n";
    let dir = fixture(
        &manifest,
        "main key String next prior Result(Reservation,Nil) =
  let t = protocol.begin(next)
  protocol.inspect(t,review.valid) -> protocol.commit(t)
  _ -> protocol.cancel(t,\"invalid\")
",
    );
    fs::write(
        dir.path().join("src/review.aivl"),
        "valid r Reservation = r.seats > 0\n",
    )
    .unwrap();
    let card = checked_card(dir.path());
    assert!(card.contains("review.valid(Reservation)->Bool"), "{card}");
    assert!(card.contains("protocol.inspect("));
    fs::write(
        dir.path().join("aiv.toml"),
        manifest.replace("calls = ['review.valid']", "calls = []"),
    )
    .unwrap();
    checked("check", dir.path(), "A010");
}

#[test]
fn scoped_body_replacements_cannot_bypass_the_lifetime_pass() {
    let dir = fixture(TX_MANIFEST, VOTE);
    for (body, expected) in [
        ("let t = protocol.begin(next)\nprotocol.commit(t)", None),
        (
            "let t = protocol.begin(next)\nlet moved = t\nprotocol.commit(moved)",
            None,
        ),
        (
            "let t = protocol.begin(next)\nlet early = protocol.commit(t)\nprotocol.commit(t)",
            Some("L003"),
        ),
        (
            "let t = protocol.begin(next)\nlet copy = t\nprotocol.commit(t)",
            Some("L003"),
        ),
    ] {
        let mut child = Command::new(KIT)
            .args(["fill", "reserve.main"])
            .arg(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.success(), expected.is_none(), "{out:?}");
        if let Some(code) = expected {
            let report: Value = serde_json::from_slice(&out.stderr).unwrap();
            assert_eq!(report["code"], code);
        }
        assert_eq!(
            fs::read_to_string(dir.path().join("src/reserve.aivl")).unwrap(),
            VOTE
        );
    }
}

#[test]
fn resolved_aliases_and_conservative_limits_are_explicit() {
    let regular = "main key String next Reservation prior Result(Reservation,Nil) =
  let t = protocol.begin(next)
  protocol.commit(t)
";
    let manifest = TX_MANIFEST.replace("\"domain\"", "\"domain\",\"aiv/tx\"");
    expect(&manifest, regular, "");
    expect(
        &manifest,
        &regular.replace(
            "protocol.commit(t)",
            "let first = protocol.commit(t)\n  protocol.commit(t)",
        ),
        "L003",
    );
    let moved = regular.replace(
        "protocol.commit(t)",
        "let moved = t\n  protocol.commit(moved)",
    );
    expect(&manifest, &moved, "");
    expect(
        &manifest,
        &regular.replace(
            "protocol.commit(t)",
            "case t\n    moved as alias -> protocol.commit(moved)",
        ),
        "L002",
    );
    // Delegating a vote to a helper still requires interprocedural reasoning.
    let forwarded = regular.replace("protocol.commit(t)", "decide(t)")
        + "decide t Transaction(Reservation) = protocol.commit(t)";
    expect(&manifest, &forwarded, "L002");
}

#[test]
fn guards_cannot_hide_live_moved_or_consumed_handles_in_containers() {
    let src = loan();
    let prefix = src
        .split("  key !=")
        .next()
        .unwrap()
        .replace("main key next", "main key String next Reservation");
    let guard = |value: &str| {
        format!(
            "{prefix}  let owner = t\n  let active = b\n  case key
    _ if {value} == {value} -> protocol.commit(owner)
    _ -> protocol.cancel(owner,\"invalid\")\n"
        )
    };
    expect(TX_MANIFEST, &guard("[Ok(#(key))]"), "");
    for value in ["[t]", "#(b)", "Ok(owner)", "[Ok(#(active))]"] {
        expect(TX_MANIFEST, &guard(value), "L002");
    }
    let consumed = VIEW.replace(
        "protocol.close(fresh)",
        "case current\n    _ if [ticket] == [ticket] -> protocol.close(fresh)\n    _ -> protocol.close(fresh)",
    );
    expect(VIEW_MANIFEST, &consumed, "L002");
}

#[test]
fn nested_final_bindings_cannot_export_loans_or_requests() {
    let loan = VOTE.replace(
        "  key !=",
        "  let leaked = case key\n    _ ->\n      let hidden = protocol.borrow(t)\n      hidden\n  key !=",
    );
    let subject = VOTE.replace(
        "protocol.commit(t)",
        "case protocol.borrow(t)\n    x as y -> protocol.commit(t)",
    );
    let ticket = VIEW.replace(
        "let ticket =",
        "let leaked = case current\n    _ ->\n      let hidden = protocol.ask(fresh)\n      hidden\n  let ticket =",
    );
    expect(TX_MANIFEST, &loan, "L002");
    expect(TX_MANIFEST, &subject, "L002");
    expect(VIEW_MANIFEST, &ticket, "L002");
}

#[test]
fn local_moves_preserve_loans_and_terminal_votes_on_beam() {
    let moved = loan()
        .replace(
            "  key !=",
            "  let owner = t\n  let data = b\n  let t = owner\n  key !=",
        )
        .replace("protocol.inspect(t,valid)", "valid(protocol.read(data))");
    #[cfg(feature = "server")]
    vote(&moved);
    for (before, after, code) in [
        ("let data =", "let again = t\n  let data =", "L003"),
        ("read(data)", "read(b)", "L003"),
        ("commit(t)", "commit(owner)", "L003"),
        (
            "let t = owner",
            "let escaped = [data]\n  let t = owner",
            "L002",
        ),
        ("let data = b", "let data = case key\n    _ -> b", "L002"),
        (
            "let data = b",
            "let data = case key\n    _ ->\n      let hidden = b\n      hidden",
            "L002",
        ),
    ] {
        expect(TX_MANIFEST, &moved.replace(before, after), code);
    }
}

#[test]
fn moved_requests_keep_their_issuing_view_and_expiry() {
    let moved = VIEW
        .replace(
            "let outcome =",
            "let screen = fresh\n  let pending = ticket\n  let outcome =",
        )
        .replace("reply(fresh,ticket", "reply(screen,pending")
        .replace("close(fresh)", "close(screen)");
    let dir = fixture(VIEW_MANIFEST, &moved);
    run_view(dir.path());
    let report = checked("protocol", dir.path(), "");
    let steps = report["steps"].as_array().unwrap();
    let names = steps
        .iter()
        .map(|s| s["action"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        ["open", "reopen", "ask", "move", "move", "reply", "close"]
    );
    assert_eq!(steps[3]["origin"], steps[1]["binds"]);
    assert_eq!(steps[4]["origin"], steps[2]["binds"]);
    assert_eq!(steps[5]["origin"], steps[3]["binds"]);
    assert_eq!(steps[5]["ticket"], steps[4]["binds"]);
    assert_eq!(steps[3]["offset"], moved.find("fresh\n").unwrap());
    assert_eq!(steps[4]["offset"], moved.find("ticket\n").unwrap());

    let joined = moved.replace(
        "protocol.close(screen)",
        "case current == generation\n    True ->\n      let v = screen\n      protocol.close(v)\n    False -> protocol.close(screen)",
    );
    expect(VIEW_MANIFEST, &joined, "");

    for (before, after, code) in [
        ("reply(screen,pending", "reply(fresh,pending", "L003"),
        ("reply(screen,pending", "reply(screen,ticket", "L003"),
        (
            "let outcome =",
            "let ignored = protocol.drop(pending)\n  let outcome =",
            "L003",
        ),
        (
            "let closed =",
            "let ignored = protocol.drop(pending)\n  let closed =",
            "L003",
        ),
        (
            "let closed =",
            "let reused = pending\n  let closed =",
            "L003",
        ),
        (
            "let outcome = protocol.reply(screen",
            "let other = protocol.open(\"screen\",generation+1)\n  let outcome = protocol.reply(other",
            "L003",
        ),
        (
            "let outcome =",
            "let skipped = case current == generation\n    True ->\n      let moved = pending\n      Nil\n    False -> Nil\n  let outcome =",
            "L004",
        ),
    ] {
        expect(VIEW_MANIFEST, &moved.replace(before, after), code);
    }
    // Both operations must invalidate the request itself, before the next
    // reply can fail on the expired view.
    for end in ["close", "reopen"] {
        let retired = format!(
            "let ended = protocol.{end}(screen)\n  let ignored = protocol.drop(pending)\n  let outcome ="
        );
        let expired = moved
            .replace("  let closed = protocol.close(screen)\n", "")
            .replace("let outcome =", &retired);
        let dir = fixture(VIEW_MANIFEST, &expired);
        assert_eq!(checked("check", dir.path(), "L003")["line"], 8);
    }
    let known = moved.replace("open(\"screen\",generation)", "open(\"screen\",4)");
    expect(
        VIEW_MANIFEST,
        &known.replace("pending,current", "pending,4"),
        "L003",
    );
}

// The two tests below hold spellings that the language no longer has: an import
// alias and a function without a name. They keep the expectations of that time.
#[test]
fn callback_spelling_follows_import_aliases_and_grants_still_apply() {
    let manifest = TX_MANIFEST.replace(
        "imports = [\"aiv/protocol\", \"domain\"]",
        "imports = [\"aiv/protocol\", \"domain\", \"aiv/tx\", \"review\"]\ncalls = ['review.valid']",
    ) + "\n[modules.review]\nimports = ['domain']\nexports = ['valid']\n";
    let source = r#"import domain
import aiv/tx
import aiv/protocol as life
import review as gate
pub pure main(key:String,next:domain.Reservation,prior:Result(domain.Reservation,Nil))->tx.Decision {
  let t = life.begin(next)
  case life.inspect(t,gate.valid) {
    True -> life.commit(t)
    False -> life.cancel(t,"invalid")
  }
}
"#;
    let dir = fixture(&manifest, source);
    fs::write(
        dir.path().join("src/review.aivl"),
        "valid r Reservation = r.seats > 0\n",
    )
    .unwrap();
    let card = checked_card(dir.path());
    assert!(
        card.contains("gate.valid(domain.Reservation)->Bool"),
        "{card}"
    );
    assert!(!card.contains("review.valid"));
    assert!(card.contains("life.inspect("));
    fs::write(
        dir.path().join("aiv.toml"),
        manifest.replace("calls = ['review.valid']", "calls = []"),
    )
    .unwrap();
    checked("check", dir.path(), "A010");
    fs::write(
        dir.path().join("src/reserve.aivl"),
        source.replace(
            "life.inspect(t,gate.valid)",
            "life.inspect(t,fn(row){ gate.valid(row) })",
        ),
    )
    .unwrap();
    checked("check", dir.path(), "A010");
}

#[test]
fn unnamed_callbacks_keep_the_old_codes() {
    let printing = TX_MANIFEST
        .replace("\"domain\"", "\"domain\",\"aiv/console\"")
        .replace(
            "[modules.reserve]",
            "[modules.reserve]\ngrants = [\"Print\"]",
        );
    let inspect =
        |callback: &str| VOTE.replace("inspect(t,valid)", &format!("inspect(t,{callback})"));
    #[cfg(feature = "server")]
    vote(&inspect("fn(row){ key != \"\" && valid(row) }"));
    let anonymous = fixture(TX_MANIFEST, &inspect("fn(row){ row.seats > 0 }"));
    assert!(!checked_card(anonymous.path()).contains("valid(Reservation)->Bool"));
    expect(
        &printing,
        &inspect("fn(row){ console.println(key) valid(row) }"),
        "E201",
    );
    for (expr, code) in [
        ("fn(){ protocol.read(b) }", "E203"),
        ("protocol.inspect(t,fn(row){ fn(){ row } })", "E203"),
        ("protocol.inspect(t,fn(row){ b })", "L002"),
        ("protocol.inspect(t,fn(row){ #(row,b) })", "L002"),
        ("protocol.inspect(t,fn(row){ identity(#(b,row)) })", "L002"),
        (
            "protocol.inspect(t,fn(row){ case row { _ if b == b -> True _ -> False } })",
            "L002",
        ),
        (
            "protocol.inspect(t,fn(row){ case row { _ if [b] == [b] -> True _ -> False } })",
            "L002",
        ),
        (
            "protocol.inspect(t,fn(row){ let copy = b valid(row) })",
            "L002",
        ),
        ("protocol.inspect(t,fn(row){ protocol.commit(t) })", "L002"),
    ] {
        let source = format!(
            "identity x = x\n{}",
            loan().replace("  key !=", &format!("  let leaked = {expr}\n  key !="))
        );
        expect(TX_MANIFEST, &source, code);
    }
}
