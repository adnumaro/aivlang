//! Replay archived answers through the reading step. No test calls a model.
//! Files under handwritten/ and every reply written below are fixtures, never trials.
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, process::Command};
use tempfile::{TempDir, tempdir};

const TRIAL: &str = "../../bench/readings";
const AUTHORS: [&str; 6] = [
    "opus-1", "opus-2", "sonnet-1", "sonnet-2", "haiku-1", "haiku-2",
];
const HEADER: &str = "main who:domain.Person expense:domain.Expense =";

fn kit(args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("reading")
        .args(args)
        .output()
        .unwrap();
    let (text, empty) = if output.status.success() {
        (output.stdout, output.stderr)
    } else {
        (output.stderr, output.stdout)
    };
    assert!(empty.is_empty(), "{}", String::from_utf8_lossy(&empty));
    (output.status.success(), String::from_utf8(text).unwrap())
}

fn accepted(args: &[&str]) -> Value {
    let (ok, text) = kit(args);
    assert!(ok, "{text}");
    serde_json::from_str(&text).unwrap()
}

fn refused(args: &[&str], code: &str) -> Value {
    let (ok, text) = kit(args);
    assert!(!ok, "{text}");
    let error: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(error["code"], code, "{error}");
    error
}

fn trial(file: &str) -> String {
    fs::read_to_string(format!("{TRIAL}/{file}")).unwrap()
}

fn request() -> String {
    format!("{TRIAL}/request.toml")
}

/// Pair each row with the reason that its author stored. Change neither.
fn archived(author: &str) -> Value {
    let answer: Value = serde_json::from_str(&trial(&format!("answers/{author}.json"))).unwrap();
    let rows: BTreeMap<String, Vec<usize>> = serde_json::from_str(&trial("rows.json")).unwrap();
    let why: Vec<_> = rows[author]
        .iter()
        .enumerate()
        .map(|(i, entry)| json!({"row":i + 1,"from":answer["why"][entry - 1]["from"]}))
        .collect();
    json!({"code":answer["code"],"why":why})
}

struct Desk(TempDir);
impl Desk {
    fn new() -> Self {
        Self(tempdir().unwrap())
    }
    fn file(&self, name: &str, text: impl ToString) -> String {
        let path = self.0.path().join(name);
        fs::write(&path, text.to_string()).unwrap();
        path.to_str().unwrap().into()
    }
    fn authors(&self) -> Vec<String> {
        AUTHORS
            .iter()
            .map(|a| self.file(&format!("{a}.json"), archived(a)))
            .collect()
    }
}

fn compare(request: &str, replies: &[String]) -> Value {
    let mut args = vec!["compare", request];
    args.extend(replies.iter().map(String::as_str));
    accepted(&args)
}

fn decision<'a>(report: &'a Value, field: &str, range: &str, manager: Option<&str>) -> &'a Value {
    let mut found = report["open_decisions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| {
            d["where"][field] == range
                && d["where"].get("who.manager") == manager.map(|m| json!(m)).as_ref()
        });
    let only = found
        .next()
        .unwrap_or_else(|| panic!("no {range} in {report}"));
    assert!(found.next().is_none(), "{range} is reported once");
    only
}

#[test]
fn the_ticket_holds_the_archived_request_and_one_reply_shape() {
    let (_, plain) = kit(&["ticket", &request()]);
    let (_, contrast) = kit(&["ticket", &request(), "--contrast"]);
    let archived = trial("request.md");
    for line in plain
        .lines()
        .filter(|l| l.starts_with('[') || l.starts_with("pub type"))
    {
        assert!(archived.contains(line), "{line}");
    }
    for needed in [
        "[1] \"",
        "[2] \"",
        "[3] \"",
        "pub type Expense",
        HEADER,
        "\"why\"",
        "assumed",
    ] {
        assert!(plain.contains(needed), "{needed}");
    }
    let extra: Vec<_> = contrast.lines().filter(|l| !plain.contains(l)).collect();
    assert!(
        matches!(extra.as_slice(), [line] if line.contains("most different rule")),
        "{extra:?}"
    );
}

#[test]
fn a_limit_that_no_sentence_gives_is_open_in_all_six_replies() {
    let desk = Desk::new();
    for (author, path) in AUTHORS.iter().zip(desk.authors()) {
        let report = accepted(&["check", &request(), &path]);
        let limit = if author.starts_with("opus") {
            "500"
        } else {
            "1000"
        };
        let open = report["open"].as_array().unwrap();
        let choice = open.iter().find(|o| o["literal"] == limit).expect(author);
        let row = &report["rows"][choice["row"].as_u64().unwrap() as usize - 1];
        // As mapped, this row cites sentence 3. The number is still a guess.
        assert_eq!(row["from"], "3", "{author}");
        let operator = choice["operator"].as_str().unwrap();
        assert!(
            row["rule"]
                .as_str()
                .unwrap()
                .contains(&format!("amount {operator} {limit}"))
        );
        assert_eq!(open.len(), if author.starts_with("sonnet") { 2 } else { 1 });
        assert!(
            report["limits"][0]
                .as_str()
                .unwrap()
                .contains("cannot tell")
        );
    }
}

#[test]
fn derived_situations_find_the_three_open_points_and_the_shared_guess() {
    let desk = Desk::new();
    let report = compare(&request(), &desk.authors());
    assert_eq!(report["open_decisions"].as_array().unwrap().len(), 3);
    for (range, manager, allow, refuse) in [
        (
            "..0",
            None,
            vec!["opus-1", "opus-2", "haiku-1", "haiku-2"],
            vec!["sonnet-1", "sonnet-2"],
        ),
        (
            "501..999",
            Some("false"),
            vec!["sonnet-1", "sonnet-2", "haiku-1", "haiku-2"],
            vec!["opus-1", "opus-2"],
        ),
        (
            "1000",
            Some("false"),
            vec!["sonnet-1", "haiku-2"],
            vec!["opus-1", "opus-2", "sonnet-2", "haiku-1"],
        ),
    ] {
        let point = decision(&report, "expense.amount", range, manager);
        assert_eq!(point["allow"]["replies"], json!(allow));
        assert_eq!(point["refuse"]["replies"], json!(refuse));
        assert_eq!(point["allows_less"], "refuse");
        assert_eq!(point["case"]["expense"]["approved"], false);
        assert_ne!(
            point["case"]["who"]["name"],
            point["case"]["expense"]["author"]
        );
    }
    let shared = &report["shared_by_all"];
    let [guess] = shared["assumptions"].as_array().unwrap().as_slice() else {
        panic!("{shared}")
    };
    assert_eq!(guess["where"], json!({"expense.approved":"true"}));
    assert_eq!(guess["allowed"], false);
    // One author spelled the same assumption differently.
    assert_eq!(
        guess["rows"],
        json!([
            "expense.approved -> False",
            "expense.approved == True -> False"
        ])
    );
    assert_eq!(shared["literals"], json!([]));
    assert!(
        report["limits"][0]
            .as_str()
            .unwrap()
            .contains("not correctness")
    );
}

#[test]
fn the_inverted_rule_is_refused_and_then_shown_apart() {
    let desk = Desk::new();
    let source = trial("inverted/src/inverted.aivl");
    refused(
        &[
            "check",
            &request(),
            &format!("{TRIAL}/inverted/src/inverted.aivl"),
        ],
        "RD02",
    );
    let bare = desk.file("bare.json", json!({"code":source,"why":[]}));
    let error = refused(&["check", &request(), &bare], "RD03");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("Row 1 has no reason")
    );

    let labeled = format!("{TRIAL}/handwritten/inverted.json");
    let fixture: Value = serde_json::from_str(&trial("handwritten/inverted.json")).unwrap();
    assert_eq!(
        fixture["code"], source,
        "the reasons were added, the rule was not touched"
    );
    accepted(&["check", &request(), &labeled]);
    let mut replies = desk.authors();
    replies.push(labeled);
    let report = compare(&request(), &replies);
    assert_eq!(report["open_decisions"].as_array().unwrap().len(), 5);
    // Every pending expense of another person from 1000 up: managers, then the rest.
    let managers = decision(&report, "expense.amount", "1000..", Some("true"));
    assert_eq!(managers["refuse"]["replies"], json!(["inverted"]));
    let others = decision(&report, "expense.amount", "1001..", Some("false"));
    assert_eq!(others["allow"]["replies"], json!(["inverted"]));
    let edge = decision(&report, "expense.amount", "1000", Some("false"));
    assert_eq!(
        edge["allow"]["replies"],
        json!(["sonnet-1", "haiku-2", "inverted"])
    );
    for point in [managers, others, edge] {
        assert_eq!(point["where"]["expense.author"], "!= who.name");
        assert_eq!(point["where"]["expense.approved"], "false");
    }
}

#[test]
fn every_row_needs_one_valid_reason_and_every_sentence_a_row() {
    let desk = Desk::new();
    let good = archived("opus-1");
    let check = |why: Value, code: &str| {
        let mut reply = good.clone();
        reply["why"] = why;
        let error = refused(
            &["check", &request(), &desk.file("reply.json", &reply)],
            code,
        );
        error["message"].as_str().unwrap().to_string()
    };
    let row = |row: usize, from: &str| json!({"row":row,"from":from});
    let [a, b, c, d] = [row(1, "assumed"), row(2, "2"), row(3, "3"), row(4, "1")];
    assert!(check(json!([a, b, d]), "RD03").contains("Row 3 has no reason · expense.amount > 500"));
    check(json!([a, b, c, d, d]), "RD03");
    check(json!([a, b, c, d, row(5, "1")]), "RD03");
    check(json!([a, b, c, row(4, "4")]), "RD03");
    check(json!([a, b, c, row(4, "0")]), "RD03");
    check(json!([a, b, c, row(4, "obvious")]), "RD03");
    assert!(check(json!([a, b, row(3, "assumed"), d]), "RD04").contains("No row cites sentence 3"));
    check(json!([{"row":1,"from":"assumed","note":"extra"}]), "RD02");
}

#[test]
fn a_rule_must_pass_the_normal_check_and_stay_comparable() {
    let desk = Desk::new();
    let check = |code: String, expected: &str| {
        let reply = desk.file("reply.json", json!({"code":code,"why":[]}));
        refused(&["check", &request(), &reply], expected)
    };
    let error = check(
        format!("{HEADER}\n  expense.total > 5 -> False\n  _ -> True"),
        "T001",
    );
    assert_eq!(
        (&error["line"], &error["file"]),
        (&json!(2), &json!("src/reply.aivl"))
    );
    check("main who expense =\n  _ -> True".into(), "RD02");
    for rows in [
        "expense.amount * 2 > 1000 -> False\n  _ -> True",
        "expense.amount > 9007199254740993 -> False\n  _ -> True",
        "expense.approved -> False\n  _ -> late(who)\n\nlate who:domain.Person = who.manager",
        "expense.approved -> \"no\"\n  _ -> \"yes\"",
    ] {
        check(format!("{HEADER}\n  {rows}"), "RD05");
    }
}

#[test]
fn literals_match_by_value_and_two_integers_meet_without_any_literal() {
    let desk = Desk::new();
    let request = desk.file(
        "request.toml",
        r#"decision = "may the order ship?"
sentences = ["Orders above 1,000 units or below -5 wait, even at 0.500 or 2.5 each.", "Travel ships when the stock covers it.", "The tag vip always ships."]
inputs = ["asked:Int", "stock:Int", "kind:Kind", "tag:String"]
types = "pub type Kind { Travel Office }"
"#,
    );
    let order = |name: &str, limit: &str, covers: &str| {
        let code = format!(
            "main asked:Int stock:Int kind:domain.Kind tag:String =\n  tag == \"vip\" -> True\n  asked > {limit} -> False\n  asked < -5 -> False\n  kind == domain.Travel -> asked {covers} stock\n  _ -> False"
        );
        let why: Vec<_> = ["3", "1", "1", "2", "assumed"]
            .iter()
            .enumerate()
            .map(|(i, from)| json!({"row":i + 1,"from":from}))
            .collect();
        desk.file(name, json!({"code":code,"why":why}))
    };
    let covered = order("covered.json", "1000", "<=");
    assert_eq!(accepted(&["check", &request, &covered])["open"], json!([]));
    // Parts of a number, a positive 5 and decimals do not count as given.
    for limit in ["100", "5", "500", "2", "1001"] {
        let open = accepted(&["check", &request, &order("other.json", limit, "<=")]);
        assert_eq!(
            open["open"],
            json!([{"row":2,"literal":limit,"operator":">"}])
        );
    }

    let strict = order("strict.json", "1000", "<");
    let report = compare(&request, &[covered, strict]);
    let [point] = report["open_decisions"].as_array().unwrap().as_slice() else {
        panic!("{report}")
    };
    assert_eq!(point["where"]["stock"], "== asked -5..1000");
    assert_eq!(point["where"]["tag"], "!= \"vip\"");
    assert_eq!(point["refuse"]["replies"], json!(["strict"]));
}

#[test]
fn agreement_still_reports_the_limit_that_everybody_guessed() {
    let desk = Desk::new();
    let reply = archived("haiku-1");
    let twins = ["one.json", "two.json"].map(|name| desk.file(name, &reply));
    let report = compare(&request(), &twins);
    assert_eq!(report["open_decisions"], json!([]));
    assert_eq!(report["agree"], report["situations"]);
    assert_eq!(report["shared_by_all"]["literals"], json!(["1000"]));
    let [one, _] = &twins;
    refused(&["compare", &request(), one, one], "RD06");
}

#[test]
fn an_unusable_request_is_refused_before_any_author_sees_it() {
    let desk = Desk::new();
    let good = trial("request.toml");
    for (from, to) in [
        ("sentences = [", "sentence = ["),
        ("Nadie puede", "Nadie\\npuede"),
        ("\"who:Person\"", "\"who Person\""),
        ("amount: Int", "amount: Float"),
        ("name: String", "name: List(String)"),
    ] {
        assert!(good.contains(from), "{from}");
        let bad = desk.file("bad.toml", good.replace(from, to));
        refused(&["ticket", &bad], "RD01");
    }
}
