//! The reading step over replies written for these tests. None is a trial of a model.
use serde_json::{Value, json};
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};

const HEADER: &str = "main who Person expense Expense =";
const REQUEST: &str = r#"decision = "may `who` approve `expense` right now?"
sentences = [
  "I want the team to approve expenses without me.",
  "Nobody approves their own.",
  "A manager approves the big ones.",
]
inputs = ["who Person", "expense Expense"]
types = """
Person(name String, manager Bool)
Expense(author String, amount Int, approved Bool)
"""
"#;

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

/// Six rules for one request. They differ in the limit, in its edge and in what
/// happens with an amount that is not positive.
const SIX: [(&str, &str); 6] = [
    ("low-1", "> 500"),
    ("low-2", "> 500"),
    ("floor-1", "> 1000"),
    ("floor-2", ">= 1000"),
    ("high-1", ">= 1000"),
    ("high-2", "> 1000"),
];

fn sample(name: &str, limit: &str) -> Value {
    let large = format!("expense.amount {limit} -> who.manager");
    let paid = match name {
        "high-2" => "expense.approved == True -> False",
        _ => "expense.approved -> False",
    };
    let mut rows = vec![
        (paid, "assumed"),
        ("who.name == expense.author -> False", "2"),
    ];
    if name.starts_with("floor") {
        rows.push(("expense.amount <= 0 -> False", "assumed"));
    }
    rows.extend([(large.as_str(), "3"), ("_ -> True", "1")]);
    rule(HEADER, &rows)
}

/// The third sentence read the other way round.
fn inverted() -> Value {
    let rows = [
        ("who.name == expense.author -> False", "2"),
        ("expense.approved -> False", "assumed"),
        ("expense.amount >= 1000 && who.manager -> False", "3"),
        ("expense.amount >= 1000 -> True", "assumed"),
        ("_ -> True", "1"),
    ];
    rule(HEADER, &rows)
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
    fn six(&self) -> Vec<String> {
        SIX.iter()
            .map(|(name, limit)| self.file(&format!("{name}.json"), sample(name, limit)))
            .collect()
    }
}

/// Several requests of one test get a file each.
fn written(desk: &Desk) -> String {
    desk.file("written.toml", REQUEST)
}

/// A handwritten reply. Each row comes with its reason.
fn rule(header: &str, rows: &[(&str, &str)]) -> Value {
    let code = rows
        .iter()
        .fold(header.to_string(), |code, (row, _)| code + "\n  " + row);
    let why: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(i, (_, from))| json!({"row":i + 1,"from":from}))
        .collect();
    json!({"code":code,"why":why})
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

/// The Kit corrects a rule as it corrects a program, and compares the corrected one.
#[test]
fn a_rule_with_a_known_correction_reads_as_the_corrected_one() {
    let desk = Desk::new();
    let request = written(&desk);
    let replies = [">", "=>"].map(|arrow| {
        let rows = [
            ("who.name == \"root\" -> True", "assumed"),
            ("who.name == expense.author -> False", "2"),
            ("expense.amount > 500 -> who.manager", "3"),
            ("_ -> True", "1"),
        ];
        let text = rule(HEADER, &rows).to_string();
        let text = match arrow {
            "=>" => text
                .replace(" -> ", " => ")
                .replace("\\\"root\\\"", "'root'"),
            _ => text,
        };
        desk.file(&format!("reply-{}.json", arrow.len()), text)
    });
    let [plain, other] = replies.each_ref().map(String::as_str);
    assert_eq!(accepted(&["check", &request, other])["ok"], true);
    let same = accepted(&["compare", &request, plain, other]);
    assert_eq!(same["open_decisions"], json!([]), "{same}");
}

#[test]
fn the_ticket_holds_the_request_and_one_reply_shape() {
    let desk = Desk::new();
    let request = written(&desk);
    let (_, plain) = kit(&["ticket", &request]);
    let (_, contrast) = kit(&["ticket", &request, "--contrast"]);
    for needed in [
        "[1] \"",
        "[2] \"",
        "[3] \"",
        "Expense(author String, amount Int, approved Bool)",
        HEADER,
        "\"why\"",
        "assumed",
    ] {
        assert!(plain.contains(needed), "{needed}\n{plain}");
    }
    let extra: Vec<_> = contrast.lines().filter(|l| !plain.contains(l)).collect();
    assert!(
        matches!(extra.as_slice(), [line] if line.contains("most different rule")),
        "{extra:?}"
    );
}

#[test]
fn a_limit_that_no_sentence_gives_is_open_in_every_reply() {
    let desk = Desk::new();
    let request = written(&desk);
    for ((name, limit), path) in SIX.iter().zip(desk.six()) {
        let report = accepted(&["check", &request, &path]);
        let open = report["open"].as_array().unwrap();
        let number = limit.rsplit(' ').next().unwrap();
        let choice = open.iter().find(|o| o["literal"] == number).expect(name);
        let row = &report["rows"][choice["row"].as_u64().unwrap() as usize - 1];
        // The row cites sentence 3. The number is still a guess.
        assert_eq!(row["from"], "3", "{name}");
        let rule = row["rule"].as_str().unwrap();
        assert!(rule.contains(&format!("amount {limit}")), "{rule}");
        assert_eq!(open.len(), if name.starts_with("floor") { 2 } else { 1 });
        let limits = report["limits"][0].as_str().unwrap();
        assert!(limits.contains("cannot tell"));
    }
}

#[test]
fn derived_situations_find_the_three_open_points_and_the_shared_guess() {
    let desk = Desk::new();
    let report = compare(&written(&desk), &desk.six());
    assert_eq!(report["open_decisions"].as_array().unwrap().len(), 3);
    for (range, manager, allow, refuse) in [
        (
            "..0",
            None,
            vec!["low-1", "low-2", "high-1", "high-2"],
            vec!["floor-1", "floor-2"],
        ),
        (
            "501..999",
            Some("false"),
            vec!["floor-1", "floor-2", "high-1", "high-2"],
            vec!["low-1", "low-2"],
        ),
        (
            "1000",
            Some("false"),
            vec!["floor-1", "high-2"],
            vec!["low-1", "low-2", "floor-2", "high-1"],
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
fn the_inverted_rule_is_refused_without_reasons_and_then_shown_apart() {
    let desk = Desk::new();
    let request = written(&desk);
    let reply = inverted();
    let source = desk.file("inverted.aivl", reply["code"].as_str().unwrap());
    refused(&["check", &request, &source], "RD02");
    let bare = desk.file("bare.json", json!({"code":reply["code"],"why":[]}));
    let error = refused(&["check", &request, &bare], "RD03");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("Row 1 has no reason"));

    let labeled = desk.file("inverted.json", reply);
    accepted(&["check", &request, &labeled]);
    let mut replies = desk.six();
    replies.push(labeled);
    let report = compare(&request, &replies);
    assert_eq!(report["open_decisions"].as_array().unwrap().len(), 5);
    // Every pending expense of another person from 1000 up: managers, then the rest.
    let managers = decision(&report, "expense.amount", "1000..", Some("true"));
    assert_eq!(managers["refuse"]["replies"], json!(["inverted"]));
    let others = decision(&report, "expense.amount", "1001..", Some("false"));
    assert_eq!(others["allow"]["replies"], json!(["inverted"]));
    let edge = decision(&report, "expense.amount", "1000", Some("false"));
    assert_eq!(
        edge["allow"]["replies"],
        json!(["floor-1", "high-2", "inverted"])
    );
    for point in [managers, others, edge] {
        assert_eq!(point["where"]["expense.author"], "!= who.name");
        assert_eq!(point["where"]["expense.approved"], "false");
    }
}

#[test]
fn three_separate_points_stay_apart_however_the_rule_is_written() {
    let desk = Desk::new();
    let loose = desk.file(
        "loose.json",
        rule(
            HEADER,
            &[
                ("who.name == expense.author -> False", "2"),
                ("expense.amount > 1000 -> who.manager", "3"),
                ("_ -> True", "1"),
            ],
        ),
    );
    let apart = json!("!= who.name");
    // By hand: strict also refuses approved expenses, amounts of zero or less
    // and amounts from 501 to 1000 without a manager.
    let points = [
        json!({"expense.amount":"..0","expense.approved":"false","expense.author":apart}),
        json!({"expense.approved":"true","expense.author":apart}),
        json!({"expense.amount":"501..1000","expense.approved":"false","expense.author":apart,"who.manager":"false"}),
    ];
    let rows = [
        ("expense.approved -> False", "assumed"),
        ("expense.amount <= 0 -> False", "assumed"),
        ("who.name == expense.author -> False", "2"),
        ("expense.amount > 500 -> who.manager", "3"),
        ("_ -> True", "1"),
    ];
    let strict = desk.file("strict.json", rule(HEADER, &rows));
    let report = compare(&written(&desk), &[strict.clone(), loose.clone()]);
    let open = report["open_decisions"].as_array().unwrap();
    assert_eq!(open.len(), 3, "{report}");
    let over = "expense.amount > 1000 -> who.manager";
    for (((point, range), refuse), allow) in open
        .iter()
        .zip(&points)
        .zip([rows[1].0, rows[0].0, rows[3].0])
        .zip([
            vec!["_ -> True"],
            vec!["_ -> True", over],
            vec!["_ -> True"],
        ])
    {
        assert_eq!(&point["where"], range);
        assert_eq!(point["refuse"]["replies"], json!(["strict"]));
        assert_eq!(point["refuse"]["rows"], json!([refuse]));
        assert_eq!(point["allow"]["replies"], json!(["loose"]));
        assert_eq!(point["allow"]["rows"], json!(allow));
    }
    // An approved expense over 1000 without a manager is refused by both. The
    // derived amounts over 1000 are 1001 and 1002.
    assert_eq!(open[1]["where_also_covers"], 2);
    assert_eq!(open[0]["where_also_covers"], 0);
    // The example has no second reason to refuse, such as a negative amount.
    let case = &open[1]["case"];
    assert!(case["expense"]["amount"].as_i64().unwrap() > 0);
    assert!(case["who"]["manager"] == true || case["expense"]["amount"].as_i64().unwrap() <= 500);

    for (name, rows) in [
        (
            "joined",
            vec![
                (
                    "expense.approved || expense.amount <= 0 || who.name == expense.author -> False",
                    "2",
                ),
                rows[3],
                rows[4],
            ],
        ),
        (
            "result",
            vec![
                rows[2],
                ("expense.approved -> False", "3"),
                (
                    "_ -> expense.amount > 0 && (expense.amount <= 500 || who.manager)",
                    "1",
                ),
            ],
        ),
        (
            "permission",
            vec![
                rows[2],
                (
                    "!(expense.approved || expense.amount <= 0) && !(expense.amount > 500 && !who.manager) -> True",
                    "1",
                ),
                ("_ -> False", "3"),
            ],
        ),
        (
            "permissions",
            vec![
                rows[2],
                (
                    "!expense.approved && expense.amount > 0 && expense.amount <= 500 -> True",
                    "1",
                ),
                (
                    "!expense.approved && expense.amount > 0 && who.manager -> True",
                    "3",
                ),
                ("_ -> False", "assumed"),
            ],
        ),
    ] {
        let other = desk.file(&format!("{name}.json"), rule(HEADER, &rows));
        let same = compare(&written(&desk), &[strict.clone(), other.clone()]);
        assert_eq!(same["open_decisions"], json!([]), "{name} is the same rule");
        let report = compare(&written(&desk), &[other, loose.clone()]);
        let open = report["open_decisions"].as_array().unwrap();
        let found: Vec<_> = open.iter().map(|d| d["where"].clone()).collect();
        assert_eq!(found, points, "{name}");
    }
}

#[test]
fn two_spellings_of_one_rule_give_the_same_decisions() {
    let desk = Desk::new();
    let two = desk.file(
        "two.toml",
        REQUEST.replace(
            "  \"I want the team to approve expenses without me.\",\n",
            "",
        ),
    );
    let reply = |name: &str, rows: &[(&str, &str)]| desk.file(name, rule(HEADER, rows));
    let allow = reply(
        "allow.json",
        &[
            ("who.manager && !expense.approved -> True", "1"),
            ("_ -> False", "2"),
        ],
    );
    let deny = reply(
        "deny.json",
        &[
            ("!who.manager -> False", "1"),
            ("expense.approved -> False", "2"),
            ("_ -> True", "assumed"),
        ],
    );
    let limit = reply(
        "limit.json",
        &[("expense.amount <= 500 -> True", "1"), ("_ -> False", "2")],
    );
    let same = compare(&two, &[allow.clone(), deny.clone()]);
    assert_eq!(same["open_decisions"], json!([]));
    // By hand: may a person who is no manager approve a small expense, may a
    // small approved expense be approved again, may a manager pass the limit.
    let small = "..500";
    let expected = json!([
        [{"expense.amount":small,"who.manager":"false"}, {"who.manager":"false"}, "limit"],
        [{"expense.amount":small,"expense.approved":"true","who.manager":"true"}, {"expense.approved":"true"}, "limit"],
        [{"expense.amount":"501..","expense.approved":"false","who.manager":"true"}, {"expense.amount":"501.."}, "other"],
    ]);
    for other in [allow, deny] {
        let report = compare(&two, &[other, limit.clone()]);
        let found: Vec<_> = report["open_decisions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                assert_eq!(d["where_also_covers"], 0);
                assert_eq!(d["refuse"]["because"].as_array().unwrap().len(), 1);
                let allows = &d["allow"]["replies"][0];
                let allows = if allows == "limit" { "limit" } else { "other" };
                json!([d["where"], d["refuse"]["because"][0], allows])
            })
            .collect();
        assert_eq!(json!(found), expected);
    }
}

#[test]
fn each_exemption_is_one_decision_with_its_facts() {
    let desk = Desk::new();
    let request = desk.file(
        "order.toml",
        "decision = \"may it ship?\"\nsentences = [\"Ship it.\"]\ninputs = [\"size Int\", \"vip Bool\", \"urgent Bool\"]\n",
    );
    let reply = |name: &str, rows: &[&str]| {
        let rows: Vec<_> = rows.iter().map(|row| (*row, "1")).collect();
        desk.file(name, rule("main size Int vip Bool urgent Bool =", &rows))
    };
    let because = |replies: [String; 2], side: &str| -> Vec<Value> {
        let report = compare(&request, &replies);
        let open = report["open_decisions"].as_array().unwrap();
        open.iter().map(|d| d[side]["because"].clone()).collect()
    };
    // By hand: does a vip pass the limit, and does an urgent order pass it.
    let plain = reply("plain.json", &["size > 500 -> False", "_ -> True"]);
    let exempt = reply(
        "exempt.json",
        &[
            "vip -> True",
            "urgent -> True",
            "size > 500 -> False",
            "_ -> True",
        ],
    );
    assert_eq!(
        because([plain, exempt], "allow"),
        [json!([{"urgent":"true"}]), json!([{"vip":"true"}])]
    );
    // By hand: may a small order ship, and may an urgent order of a vip.
    let nothing = reply("nothing.json", &["vip -> False", "_ -> False"]);
    let some = reply(
        "some.json",
        &["size < 10 -> True", "vip && urgent -> True", "_ -> False"],
    );
    let mut found = because([nothing, some], "allow");
    found.sort_by_key(|facts| facts.to_string());
    assert_eq!(
        found,
        [
            json!([{"size":"..9"}]),
            json!([{"urgent":"true","vip":"true"}])
        ]
    );
}

#[test]
fn ordered_limits_give_one_decision_for_each_band() {
    let desk = Desk::new();
    let header = "main price Int budget Int spent Int =";
    let request = desk.file(
        "order.toml",
        "decision = \"may we buy it?\"\nsentences = [\"Watch the money.\"]\ninputs = [\"price Int\", \"budget Int\", \"spent Int\"]\n",
    );
    let replies = [(100, 10), (500, 20), (1000, 30)].map(|(price, spent)| {
        let rows = [
            format!("price > {price} -> False"),
            format!("spent > {spent} -> False"),
        ];
        let rows = [(rows[0].as_str(), "1"), (&rows[1], "1"), ("_ -> True", "1")];
        desk.file(&format!("up_to_{price}.json"), rule(header, &rows))
    });
    let report = compare(&request, &replies);
    // By hand: 101 to 500 and 501 to 1000 for the price, 11 to 20 and 21 to 30
    // for what was spent.
    let mut found: Vec<_> = report["open_decisions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let because = &d["refuse"]["because"][0];
            (
                because.to_string(),
                d["refuse"]["replies"].as_array().unwrap().len(),
            )
        })
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            (r#"{"price":"101.."}"#.to_string(), 1),
            (r#"{"price":"101.."}"#.to_string(), 2),
            (r#"{"spent":"11.."}"#.to_string(), 1),
            (r#"{"spent":"11.."}"#.to_string(), 2),
        ]
    );

    let linked = [100, 500, 1000, 5000, 9000].map(|over| {
        let limit = format!("price > {over} -> False");
        let rows = [
            ("price > budget -> False", "1"),
            ("spent > budget -> False", "1"),
            (limit.as_str(), "1"),
            ("_ -> True", "1"),
        ];
        desk.file(&format!("over_{over}.json"), rule(header, &rows))
    });
    let mut args = vec!["compare", &request];
    args.extend(linked.iter().map(String::as_str));
    let error = refused(&args, "RD06");
    let message = error["message"].as_str().unwrap();
    for part in [
        "Compare fewer replies",
        "price, budget, spent",
        "literals 100, 500, 1000, 5000, 9000",
    ] {
        assert!(message.contains(part), "{message}");
    }
}

#[test]
fn a_literal_is_tried_only_on_the_fields_it_meets() {
    let desk = Desk::new();
    let unread: Vec<_> = (0..12).map(|i| format!("other{i} Bool")).collect();
    let inputs = [
        "amount Int",
        "weight Int",
        "checked Bool",
        "vip Bool",
        "paid Bool",
    ];
    for extra in [&[][..], &unread] {
        let inputs: Vec<_> = inputs
            .into_iter()
            .chain(extra.iter().map(String::as_str))
            .collect();
        let request = desk.file(
            "orders.toml",
            format!(
                "decision = \"may the order ship?\"\nsentences = [\"Small orders ship at once.\", \"Heavy ones need a check.\"]\ninputs = {inputs:?}\n"
            ),
        );
        let header = format!("main {} =", inputs.join(" "));
        let replies = ["500", "1000"].map(|limit| {
            let small = format!("amount <= {limit} -> paid");
            let rows = [
                ("weight > 20 -> checked", "2"),
                (small.as_str(), "1"),
                ("_ -> vip", "assumed"),
            ];
            desk.file(&format!("up_to_{limit}.json"), rule(&header, &rows))
        });
        let report = compare(&request, &replies);
        // By hand: 499 to 501, 999 to 1001 and three intervals for the amount.
        // 19 to 21 and two intervals for the weight. Three inputs of Bool.
        assert_eq!(report["situations"], 9 * 5 * 8);
        let found: Vec<_> = report["open_decisions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| (d["where"].clone(), d["allow"]["replies"][0].clone()))
            .collect();
        let light = |paid: &str, vip: &str| json!({"amount":"501..1000","weight":"..20","paid":paid,"vip":vip});
        assert_eq!(
            found,
            [
                (light("true", "false"), json!("up_to_1000")),
                (light("false", "true"), json!("up_to_500")),
            ]
        );
    }
}

#[test]
fn a_row_that_never_decides_answers_for_no_sentence() {
    let desk = Desk::new();
    let refuse = |rows: &[(&str, &str)], code: &str| {
        let reply = desk.file("reply.json", rule(HEADER, rows));
        let error = refused(&["check", &written(&desk), &reply], code);
        error["message"].as_str().unwrap().to_string()
    };
    let impossible = "expense.amount < 0 && expense.amount > 0 -> False";
    let rows = [
        (impossible, "2"),
        (
            "expense.approved && expense.approved == False -> False",
            "3",
        ),
        ("_ -> True", "1"),
    ];
    let message = refuse(&rows, "RD07");
    assert!(message.starts_with("Row 1 never decides"), "{message}");
    assert!(message.ends_with(impossible), "{message}");
    let covered = refuse(
        &[
            ("who.name == expense.author -> False", "2"),
            ("expense.amount > 500 -> who.manager", "3"),
            ("expense.amount > 1000 -> False", "assumed"),
            ("_ -> True", "1"),
        ],
        "RD07",
    );
    assert!(covered.starts_with("Row 3 never decides"), "{covered}");
    // The language demands a last row, so an unused one is fine until it is
    // the only row that cites a sentence.
    let all = |last: &'static str| {
        [
            ("who.name == expense.author -> False", "2"),
            ("expense.amount > 500 -> who.manager", "3"),
            ("expense.amount <= 500 -> True", "1"),
            ("_ -> False", last),
        ]
    };
    let good = desk.file("good.json", rule(HEADER, &all("assumed")));
    let report = accepted(&["check", &written(&desk), &good]);
    // By hand: 499 to 501 and one value on each side. Both flags are free.
    let decides: Vec<_> = report["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["situations"].as_u64().unwrap())
        .collect();
    assert_eq!(decides, [10, 4, 6, 0]);
    let unfinished = [
        ("who.name == expense.author -> False", "2"),
        ("expense.amount > 500 -> who.manager", "3"),
        ("expense.amount <= 500 -> True", "assumed"),
        ("_ -> True", "1"),
    ];
    assert!(refuse(&unfinished, "RD04").contains("Only the last row cites sentence 1"));

    let bad = desk.file("bad.json", rule(HEADER, &rows));
    let error = refused(&["compare", &written(&desk), &good, &bad], "RD07");
    assert_eq!(error["details"]["reply"], bad);
}

#[test]
fn one_decision_with_a_hole_is_reported_once() {
    let desk = Desk::new();
    let own = ("who.name == expense.author -> False", "2");
    let [only, any] = [
        ("only", "expense.amount != 500 -> False"),
        ("any", "expense.amount == 500 -> True"),
    ]
    .map(|(name, row)| {
        let rows = [own, (row, "3"), ("_ -> True", "1")];
        desk.file(&format!("{name}.json"), rule(HEADER, &rows))
    });
    let report = compare(&written(&desk), &[only, any]);
    let [point] = report["open_decisions"].as_array().unwrap().as_slice() else {
        panic!("{report}")
    };
    assert_eq!(
        point["where"],
        json!({"expense.amount":"..499 or 501..","expense.author":"!= who.name"})
    );
    assert_eq!(point["where_also_covers"], 0);
}

#[test]
fn an_escaped_text_is_the_same_literal_as_the_plain_one() {
    let desk = Desk::new();
    let request = desk.file(
        "tags.toml",
        "decision = \"ok?\"\nsentences = [\"Decide by tag.\"]\ninputs = [\"tag String\"]\n",
    );
    let tagged = |name: &str, tag: &str, rest: &str| {
        let row = format!("tag == \"{tag}\" -> True");
        let last = format!("_ -> {rest}");
        let rows = [(row.as_str(), "1"), (last.as_str(), "1")];
        desk.file(name, rule("main tag String =", &rows))
    };
    let escaped = tagged("escaped.json", "\\u{61}", "False");
    let anything = tagged("anything.json", "z", "True");
    let report = compare(&request, &[escaped.clone(), anything]);
    let [point] = report["open_decisions"].as_array().unwrap().as_slice() else {
        panic!("{report}")
    };
    assert_eq!(point["where"], json!({"tag":"!= \"a\""}));
    assert_ne!(point["case"]["tag"], "a");

    let plain = tagged("plain.json", "a", "False");
    let report = compare(&request, &[escaped, plain]);
    assert_eq!(report["open_decisions"], json!([]));
    assert_eq!(report["shared_by_all"]["literals"], json!(["\"a\""]));
}

#[test]
fn every_row_needs_one_valid_reason_and_every_sentence_a_row() {
    let desk = Desk::new();
    let good = sample("low-1", "> 500");
    let check = |why: Value, code: &str| {
        let mut reply = good.clone();
        reply["why"] = why;
        let error = refused(
            &["check", &written(&desk), &desk.file("reply.json", &reply)],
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
        refused(&["check", &written(&desk), &reply], expected)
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
        "expense.approved -> False\n  _ -> late(who)\n\nlate who Person = who.manager",
        "expense.approved -> \"no\"\n  _ -> \"yes\"",
    ] {
        check(format!("{HEADER}\n  {rows}"), "RD05");
    }
    for (rows, message) in [
        (
            "_ -> !expense.approved && who.manager",
            "at least one condition",
        ),
        (
            "expense.amount > 9223372036854775807 -> False\n  _ -> True",
            "Use integers between",
        ),
    ] {
        let error = check(format!("{HEADER}\n  {rows}"), "RD05");
        let found = error["message"].as_str().unwrap();
        assert!(found.contains(message), "{found}");
    }
}

#[test]
fn literals_match_by_value_and_two_integers_meet_without_any_literal() {
    let desk = Desk::new();
    let request = desk.file(
        "request.toml",
        r#"decision = "may the order ship?"
sentences = ["Orders above 1,000 units or below -5 wait, even at 0.500 or 2.5 each.", "Travel ships when the stock covers it.", "The tag vip always ships."]
inputs = ["asked Int", "stock Int", "kind Kind", "tag String"]
types = "Kind = Travel | Office"
"#,
    );
    let order = |name: &str, limit: &str, covers: &str| {
        let code = format!(
            "main asked Int stock Int kind Kind tag String =\n  tag == \"vip\" -> True\n  asked > {limit} -> False\n  asked < -5 -> False\n  kind == Travel -> asked {covers} stock\n  _ -> False"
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

    // Parentheses hide neither the literal nor its comparison.
    let grouped = accepted(&["check", &request, &order("grouped.json", "(500)", "<=")]);
    assert_eq!(
        grouped["open"],
        json!([{"row":2,"literal":"500","operator":">"}])
    );
    assert!(
        grouped["limits"][1]
            .as_str()
            .unwrap()
            .contains("whatever the number refers to")
    );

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
    let reply = sample("high-1", ">= 1000");
    let twins = ["one.json", "two.json"].map(|name| desk.file(name, &reply));
    let report = compare(&written(&desk), &twins);
    assert_eq!(report["open_decisions"], json!([]));
    assert_eq!(report["agree"], report["situations"]);
    assert_eq!(report["shared_by_all"]["literals"], json!(["1000"]));
    let [one, _] = &twins;
    refused(&["compare", &written(&desk), one, one], "RD06");
}

#[test]
fn an_unusable_request_is_refused_before_any_author_sees_it() {
    let desk = Desk::new();
    let good = REQUEST.to_owned();
    for (from, to) in [
        ("sentences = [", "sentence = ["),
        ("Nobody approves", "Nobody\\napproves"),
        ("\"who Person\"", "\"who:Person\""),
        ("amount Int", "amount Float"),
        ("name String", "name List(String)"),
    ] {
        assert!(good.contains(from), "{from}");
        let bad = desk.file("bad.toml", good.replace(from, to));
        refused(&["ticket", &bad], "RD01");
    }
}
