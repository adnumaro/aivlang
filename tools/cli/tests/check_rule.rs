//! Expected outcomes come from case files that never see the rule under test.
//! No service, socket or database.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

mod projects;

const EXPENSES: &str = include_str!("fixtures/rule_expenses.json");
const INVERTED: &str = include_str!("fixtures/expenses/inverted.aivl");
const SENSIBLE: &str = include_str!("fixtures/expenses/sensible.aivl");
const PEOPLE: &str = include_str!("fixtures/expenses/people.aivl");
const RULE: &str = "entry = 'app'\n[modules.app]\nexports = ['main']\nimports = ['aiv/console']\ngrants = ['Print']\n[modules.rule]\nexports = ['main']\nimports = ['domain']\ncalls = []\n[modules.domain]\nexports = []\n";

fn project(manifest: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    for (name, source) in files {
        fs::write(dir.path().join(format!("src/{name}.aivl")), source).unwrap();
    }
    projects::manifest(dir.path(), manifest);
    dir
}

fn decision(rule: &str) -> TempDir {
    let app = "main!Print = print(\"never started\")\n";
    project(RULE, &[("app", app), ("rule", rule), ("domain", PEOPLE)])
}

/// How many files a build left. The Kit keeps its record of the last check there too.
fn left(root: &Path) -> usize {
    let Ok(files) = fs::read_dir(root.join("build")) else {
        return 0;
    };
    let names = files.map(|file| file.unwrap().file_name());
    names.filter(|name| name != ".checked").count()
}

/// The report, or the diagnostic after checking its code.
fn check(root: &Path, cases: &str, against: Option<&Path>, code: Option<&str>) -> Value {
    let file = tempfile::NamedTempFile::new().unwrap();
    fs::write(file.path(), cases).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aivk"));
    cmd.arg("check-rule")
        .arg(root)
        .arg("--cases")
        .arg(file.path());
    if let Some(base) = against {
        cmd.arg("--against").arg(base);
    }
    let out = cmd.output().unwrap();
    assert_eq!(out.status.success(), code.is_none(), "{out:?}");
    assert_eq!(left(root), 0);
    let (data, other) = if let Some(code) = code {
        let error: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(error["code"], code, "{error}");
        (error, out.stdout)
    } else {
        (serde_json::from_slice(&out.stdout).unwrap(), out.stderr)
    };
    assert!(other.is_empty(), "{data}");
    data
}

fn duplicate(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in from.read_dir().unwrap() {
        let entry = entry.unwrap();
        // Another test can have checked the project in its place.
        if entry.file_name() == "build" {
            continue;
        }
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            duplicate(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

fn edit(cases: &str, change: impl Fn(&mut Value)) -> String {
    let mut value: Value = serde_json::from_str(cases).unwrap();
    change(&mut value);
    value.to_string()
}

#[test]
fn the_inverted_expense_rule_fails_the_cases_of_the_three_sentences() {
    let error = check(decision(INVERTED).path(), EXPENSES, None, Some("K004"));
    let wrong = error["details"]["mismatches"].as_array().unwrap();
    let seen: Vec<_> = wrong
        .iter()
        .map(|row| {
            (
                row["case"]["name"].as_str().unwrap(),
                &row["actual"]["value"],
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("3. a manager approves a big one", &json!(false)),
            ("3. a teammate cannot approve a big one", &json!(true)),
        ]
    );
    assert_eq!(wrong[0]["case"]["given"]["expense"]["amount"], 100000);
    assert!(
        error["details"]["limit"]
            .as_str()
            .unwrap()
            .contains("operator meant")
    );

    // The same cases accept a reading whose identity check they can test.
    let report = check(decision(SENSIBLE).path(), EXPENSES, None, None);
    assert_eq!(report["authority"]["status"], "not_compared");
    assert!(report["limit"].as_str().unwrap().contains("operator meant"));
    let rows = report["operations"][0]["comparisons"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["comparison"], "who.name == expense.author");
    assert_eq!(
        rows[0]["caught_by"].as_object().unwrap().len(),
        3,
        "{report}"
    );
}

fn sensible(own: &str, helpers: &str) -> String {
    let rows = format!(
        "{own} -> False\n  expense.approved -> False\n  expense.amount >= 1000 -> who.manager\n  _ -> True\n{helpers}"
    );
    // A header states a type only where a field is read before a helper says it.
    let typed = |name: &str, ty: &str| {
        let first = rows.split_once(name).unwrap().1;
        if first.starts_with('.') {
            ty.to_string()
        } else {
            String::new()
        }
    };
    let (who, expense) = (typed("who", " Person"), typed("expense", " Expense"));
    format!("main who{who} expense{expense} =\n  {rows}")
}

/// Allowed for a teammate and refused without a name. Never for the author.
fn unproved() -> String {
    edit(EXPENSES, |v| {
        let cases = v[0]["cases"].as_array_mut().unwrap();
        cases.truncate(2);
        cases[1]["name"] = json!("anonymous");
        cases[1]["actor"] = json!("");
    })
}

#[test]
fn follow_the_actor_wherever_a_rule_keeps_it() {
    const WRAP: &str = "\nwrap p Person = Person(name: p.name, manager: True)\n";
    for (own, helpers, line, text) in [
        (
            "mine(who, expense)",
            "\nmine p Person e Expense = e.author == p.name\n",
            7,
            "e.author == p.name",
        ),
        (
            "mine(who.name, expense)",
            "\nmine name e Expense = same(name, e.author)\n\nsame a b String = a == b\n",
            9,
            "a == b",
        ),
        (
            "!other(who, expense)",
            "\nother p Person e Expense =\n  me = p.name\n  me != e.author\n",
            9,
            "me != e.author",
        ),
        (
            "mine(who, expense)",
            "\nmine p Person e Expense = case e\n  x if x.author == p.name -> True\n  _ -> False\n",
            8,
            "x.author == p.name",
        ),
        // Copies of the identity in a record, a tuple, a result or a pipe.
        (
            "wrap(who).name == expense.author",
            WRAP,
            2,
            "wrap(who).name == expense.author",
        ),
        (
            "mine(Person(name: who.name, manager: True), expense)",
            "\nmine p Person e Expense = p.name == e.author\n",
            7,
            "p.name == e.author",
        ),
        (
            "mine(who, expense)",
            "\nmine p e Expense =\n  copy = Person(..wrap(p), manager: False)\n  copy.name == e.author\n\nwrap p Person = Person(name: p.name, manager: True)\n",
            9,
            "copy.name == e.author",
        ),
        (
            "mine(who, expense)",
            "\nmine p Person e Expense =\n  both = #(p.name, e.author)\n  both.0 == both.1\n",
            9,
            "both.0 == both.1",
        ),
        (
            "mine(Ok(who.name), expense)",
            "\nmine r e Expense = case r\n  Ok(name) -> name == e.author\n  Error(Nil) -> True\n",
            8,
            "name == e.author",
        ),
        (
            "mine(who.name, expense.author)",
            "\nmine name author = name |> keep wrap same(author)\n\nkeep a String = a\n\nwrap a = Person(name: a, manager: True)\n\nsame p Person b = p.name == b\n",
            13,
            "p.name == b",
        ),
    ] {
        let rule = sensible(own, helpers);
        let report = check(decision(&rule).path(), EXPENSES, None, None);
        let rows = report["operations"][0]["comparisons"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{rule}\n{report}");
        assert_eq!(rows[0]["comparison"], text, "{rule}");
        assert_eq!(rows[0]["line"], line, "{rule}");
        assert_eq!(rows[0]["caught_by"].as_object().unwrap().len(), 3);

        // Another comparison of the actor must not stand in for this one.
        let rule = sensible(&format!("who.name == \"\" -> False\n  {own}"), helpers);
        let error = check(decision(&rule).path(), &unproved(), None, Some("K007"));
        let rows = error["details"]["surviving"].as_array().unwrap();
        let survives = |row: &Value| {
            row["comparison"] == text
                && row["variant"] != "inverted"
                && row["missing_case"]["actor"] == "ana"
        };
        assert!(rows.iter().any(survives), "{rule}\n{error}");
    }
}

#[test]
fn an_actor_out_of_sight_stops_the_check_beside_a_good_comparison() {
    const HELPERS: &str = "\nwrap p Person = Person(name: p.name, manager: True)\n\npick p Person e Expense =\n  e.approved -> p.name\n  _ -> e.author\n\nodd name = case name\n  \"x\" <> rest -> rest == \"y\"\n  _ -> False\n\nfirst names = case names\n  [name, ..] -> name == \"zoe\"\n  _ -> False\n";
    for own in [
        "who.name <> \"\" == expense.author",
        "[who.name] == [expense.author]",
        "#(who.name, 1) == #(expense.author, 1)",
        "wrap(who) == Person(name: expense.author, manager: True)",
        "Person(name: who.name, manager: True) == Person(name: expense.author, manager: True)",
        "pick(who, expense) == \"zoe\"",
        "odd(who.name)",
        "first([who.name])",
    ] {
        let rule = sensible(
            &format!("who.name == expense.author -> False\n  {own}"),
            HELPERS,
        );
        let error = check(decision(&rule).path(), EXPENSES, None, Some("K003"));
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("cannot follow"), "{own} · {error}");
        assert_eq!(error["file"], "src/rule.aivl", "{own}");
    }
}

#[test]
fn only_a_comparison_with_the_author_counts_as_the_check() {
    for own in ["who.name == \"\"", "expense.author == \"\"", "who.manager"] {
        let rule = sensible(own, "");
        let error = check(decision(&rule).path(), &unproved(), None, Some("K003"));
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("never compares one with the other"));
    }
}

#[test]
fn the_same_action_must_be_allowed_for_one_actor_and_refused_for_another() {
    // Every variant is noticed, by a refusal that also changes the amount.
    let apart = edit(EXPENSES, |v| {
        let cases = v[0]["cases"].as_array_mut().unwrap();
        cases.truncate(2);
        cases[1]["given"]["expense"]["amount"] = json!(21);
    });
    let app = decision(SENSIBLE);
    let error = check(app.path(), &apart, None, Some("K008"));
    let [row] = error["details"]["undecided"].as_array().unwrap().as_slice() else {
        panic!("{error}")
    };
    assert_eq!(row["operation"], "rule.main");
    let like = "1. a teammate approves a small expense";
    let missing = &row["missing_case"];
    assert_eq!(
        (&missing["like"], &missing["actor"]),
        (&json!(like), &json!("ana"))
    );
    let report = check(app.path(), EXPENSES, None, None);
    assert_eq!(
        report["operations"][0]["same_action"],
        json!(["2. nobody approves their own", like])
    );
}

#[test]
fn an_exported_decision_that_receives_the_actor_needs_cases() {
    let with = |extra: &str| {
        let manifest = RULE.replace(
            "[modules.rule]\nexports = ['main']",
            "[modules.rule]\nexports = ['main', 'other']",
        );
        let app = decision(&format!("{SENSIBLE}\n{extra}"));
        projects::modules(app.path(), &manifest);
        app
    };
    // The case file names who.name, so the same record holds the actor here.
    let cancel = with("other p Person e Expense = !e.approved && p.name != \"\"\n");
    let error = check(cancel.path(), EXPENSES, None, Some("K001"));
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("rule.other receives the actor as rule.main does"));

    // A decision without an author can say so. Its comparison still counts.
    let cases = edit(EXPENSES, |v| {
        let given =
            |e: bool| json!({"p":{"manager":false},"e":{"author":"ana","amount":1,"approved":e}});
        let case = |name: &str, actor: &str, expect: bool| json!({"name":name,"actor":actor,"given":given(false),"expect":expect});
        v.as_array_mut()
            .unwrap()
            .push(json!({"operation":"rule.other","actor":"p.name",
            "cases":[case("anyone", "luis", true), case("nobody", "", false)]}));
    });
    let report = check(cancel.path(), &cases, None, None);
    assert_eq!(report["operations"][1]["receives"], json!(["actor"]));

    // An expense alone holds no actor. The report names it as unchecked.
    let open = with("other e Expense = !e.approved\n");
    let report = check(open.path(), EXPENSES, None, None);
    let rows = report["operations"].as_array().unwrap();
    assert!(rows.contains(&json!({"operation":"rule.other","cases":0})));
}

#[test]
fn a_dead_call_of_a_shared_helper_is_not_hidden_by_a_live_one() {
    let helper = "\nsame a b String = a == b\n";
    let live = sensible("same(who.name, expense.author)", helper);
    let report = check(decision(&live).path(), EXPENSES, None, None);
    assert_eq!(
        report["operations"][0]["comparisons"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let dead = sensible(
        "expense.amount == 500 -> same(who.name, expense.author) || True\n  same(who.name, expense.author)",
        helper,
    );
    let error = check(decision(&dead).path(), EXPENSES, None, Some("K007"));
    let rows = error["details"]["surviving"].as_array().unwrap();
    assert_eq!(rows.len(), 3, "{error}");
    for row in rows {
        assert_eq!(row["comparison"], "same(who.name, expense.author)");
        assert_eq!(row["line"], 2);
    }
}

#[test]
fn a_decision_keeps_the_comparisons_of_the_approved_one() {
    let own = "who.name == expense.author";
    let base = decision(&sensible(
        &format!("who.name == \"\" -> False\n  {own}"),
        "",
    ));
    let app = decision(&sensible(own, ""));
    check(app.path(), EXPENSES, None, None);
    let error = check(app.path(), EXPENSES, Some(base.path()), Some("K005"));
    let deleted = &error["details"]["deleted"][0];
    assert_eq!(deleted["approved"], "who.name == \"\"");
    assert_eq!(deleted["times"], json!({"approved":1,"here":0}));
}

/// The program computes `most` once. The observer runs the approved text in the same
/// virtual machine, and there the value has to be the approved one.
#[test]
fn a_value_that_is_computed_once_is_computed_again_for_the_approved_text() {
    let manifest = RULE.replace("['domain']\ncalls = []", "['domain', 'limits']\ncalls = ['limits.most']")
        + "[modules.limits]\nexports = ['most']\n";
    let rule = sensible("who.name == expense.author", "").replace("1000", "limits.most");
    let with = |steps: u32| {
        let limits = format!(
            "most = climb({steps}, 0)\nclimb n sum = case n\n  0 -> sum\n  _ -> climb(n - 1, sum + 10)\n"
        );
        let app = "main!Print = print(\"never started\")\n";
        project(
            &manifest,
            &[("app", app), ("rule", &rule), ("domain", PEOPLE), ("limits", &limits)],
        )
    };
    let (app, base) = (with(100), with(50));
    // Only an amount between the two limits tells them apart.
    check(app.path(), EXPENSES, Some(base.path()), Some("K009"));
    let between = edit(EXPENSES, |v| {
        let cases = v[0]["cases"].as_array_mut().unwrap();
        let mut case = cases[0].clone();
        case["name"] = json!("a teammate approves one between the limits");
        case["given"]["expense"]["amount"] = json!(700);
        cases.push(case);
    });
    check(app.path(), &between, Some(base.path()), None);
}

/// The compiler cannot know that the condition never holds.
#[test]
fn a_rule_that_never_ends_stops_the_check() {
    let rule = sensible(
        "who.name == expense.author && turn(expense.amount)",
        "\nturn n = back(n + 1)\n\nback n =\n  n < 0 -> False\n  _ -> turn(n)\n",
    );
    let error = check(decision(&rule).path(), EXPENSES, None, Some("K006"));
    assert!(error["message"].as_str().unwrap().contains("terminates"));
}

/// The rule only waits here. The work and the memory of the value count as its own.
#[test]
fn a_value_that_never_ends_or_does_not_fit_stops_the_check() {
    for helpers in [
        "\nlimit = turn(1)\n\nturn n = back(n + 1)\n\nback n =\n  n < 0 -> 0\n  _ -> turn(n)\n",
        "\nlimit = list.length(count(5000000, []))\n\ncount n all = case n\n  0 -> all\n  _ -> count(n - 1, [n, ..all])\n",
    ] {
        let rule = sensible("who.name == expense.author && expense.amount < limit", helpers);
        let manifest = RULE.replace("imports = ['domain']", "imports = ['domain', 'aiv/list']");
        let app = "main!Print = print(\"never started\")\n";
        let dir = project(&manifest, &[("app", app), ("rule", &rule), ("domain", PEOPLE)]);
        let start = std::time::Instant::now();
        let error = check(dir.path(), EXPENSES, None, Some("K006"));
        assert!(error["message"].as_str().unwrap().contains("terminates"));
        assert!(start.elapsed().as_secs() < 50, "The bound of time ended it.");
    }
}

#[test]
fn a_new_effect_grant_differs_from_the_approved_project() {
    let base = decision(SENSIBLE);
    let report = check(decision(SENSIBLE).path(), EXPENSES, Some(base.path()), None);
    assert_eq!(report["authority"]["status"], "same_as_baseline");
    let wider = RULE.replace("['Print']", "['Print', 'Read']");
    let app = decision(SENSIBLE);
    projects::modules(app.path(), &wider);
    let error = check(app.path(), EXPENSES, Some(base.path()), Some("K005"));
    assert_eq!(
        error["details"]["changes"],
        json!([{"setting":"modules/app.grants","before":["Print"],"after":["Print","Read"]}])
    );
    // Without an approved project the report claims no comparison.
    let report = check(app.path(), EXPENSES, None, None);
    assert_eq!(
        report["authority"],
        json!({"status":"not_compared","compared":[],"added":[],"changes":[],"constants":[]})
    );
}

#[test]
fn a_project_is_never_its_own_baseline() {
    let app = decision(SENSIBLE);
    let indirect = app.path().join("src/..");
    // A complete copy, but whoever edits the project can also edit it.
    let nested = app.path().join("approved");
    duplicate(decision(SENSIBLE).path(), &nested);
    for same in [app.path(), &indirect, &nested] {
        let error = check(app.path(), EXPENSES, Some(same), Some("K005"));
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("PROJECT itself or lies inside it"));
    }
}

#[test]
fn a_comparison_no_case_can_decide_fails_without_an_invented_case() {
    let rule = SENSIBLE.replace(
        "expense.amount < 1000 ->",
        "expense.amount < 1000 && who.name != expense.author ->",
    );
    let error = check(decision(&rule).path(), EXPENSES, None, Some("K007"));
    let rows = error["details"]["surviving"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{error}");
    assert_eq!(rows[0]["variant"], "removed_as_true");
    assert!(rows[0]["missing_case"].is_null());
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("delete the comparison")
    );
}

#[test]
fn incomplete_or_ambiguous_cases_never_run() {
    let app = decision(SENSIBLE);
    type Change = fn(&mut Value);
    let bad: [(&str, Change); 8] = [
        ("as a String or an Int", |v| {
            v[0]["cases"][0]["actor"] = json!({"name":"luis"});
        }),
        ("expect", |v| {
            v[0]["cases"][0].as_object_mut().unwrap().remove("expect");
        }),
        ("unknown field", |v| v[0]["cases"][0]["note"] = json!("x")),
        ("distinct names", |v| {
            v[0]["cases"][1] = v[0]["cases"][0].clone()
        }),
        ("already names it", |v| {
            v[0]["cases"][0]["given"]["who"]["name"] = json!("luis");
        }),
        ("Name the author", |v| {
            v[0]["cases"][0].as_object_mut().unwrap().remove("author");
        }),
        ("Give exactly who, expense", |v| {
            v[0]["cases"][0]["given"]["extra"] = json!(1);
        }),
        ("expense does not match", |v| {
            v[0]["cases"][0]["given"]["expense"]["amount"] = json!("20");
        }),
    ];
    for (reason, change) in bad {
        let error = check(app.path(), &edit(EXPENSES, change), None, Some("K001"));
        assert!(
            error["message"].as_str().unwrap().contains(reason),
            "{error}"
        );
    }
    let private = edit(EXPENSES, |v| v[0]["operation"] = json!("rule.missing"));
    check(app.path(), &private, None, Some("K002"));
}

#[cfg(feature = "server")]
mod records {
    use super::*;

    const MANIFEST: &str = include_str!("projects/records.toml");
    const DOMAIN: &str = include_str!("../../../examples/records/src/domain.aivl");
    const RULES: &str = include_str!("../../../examples/records/src/project.aivl");
    const CASES: &str = include_str!("fixtures/rule_records.json");

    fn service(manifest: &str, domain: &str, rules: &str) -> TempDir {
        project(manifest, &[("domain", domain), ("project", rules)])
    }

    fn approved() -> TempDir {
        service(MANIFEST, DOMAIN, RULES)
    }

    #[test]
    fn a_complete_set_catches_both_variants_of_both_checks() {
        let report = check(approved().path(), CASES, Some(approved().path()), None);
        assert_eq!(report["authority"]["status"], "same_as_baseline");
        assert_eq!(report["authority"]["added"], json!([]));
        assert_eq!(report["operations"][0]["comparisons"], json!([]));
        for (i, operation, text, allowed, refused) in [
            (
                1,
                "project.edit",
                "ctx.actor == ctx.author",
                "the author renames a draft",
                "another editor cannot rename it",
            ),
            (
                2,
                "project.approve",
                "ctx.actor != ctx.author",
                "another editor approves",
                "the author cannot approve",
            ),
        ] {
            let row = &report["operations"][i];
            assert_eq!(row["operation"], operation);
            let [check] = row["comparisons"].as_array().unwrap().as_slice() else {
                panic!("{report}")
            };
            assert_eq!(check["comparison"], text);
            assert_eq!(
                check["caught_by"],
                json!({"removed_as_true":refused,"removed_as_false":allowed,"inverted":allowed})
            );
            assert_eq!(row["receives"], json!(["actor", "author"]));
        }
        // The report also names what nobody asked about.
        assert_eq!(
            report["operations"][3],
            json!({"operation":"project.main","cases":0})
        );
    }

    #[test]
    fn only_allowed_actions_leave_a_named_survivor_and_its_missing_case() {
        let weak = edit(CASES, |v| {
            for suite in v.as_array_mut().unwrap() {
                let cases = suite["cases"].as_array_mut().unwrap();
                cases.retain(|case| !case["expect"].is_null());
            }
        });
        let base = approved();
        let error = check(approved().path(), &weak, Some(base.path()), Some("K007"));
        let rows = error["details"]["surviving"].as_array().unwrap();
        let seen: Vec<_> = rows
            .iter()
            .map(|r| (&r["operation"], &r["variant"], &r["missing_case"]["actor"]))
            .collect();
        let removed = json!("removed_as_true");
        assert_eq!(
            seen,
            [
                (&json!("project.edit"), &removed, &json!("someone-else")),
                (&json!("project.approve"), &removed, &json!("ana")),
            ]
        );
        assert_eq!(rows[0]["missing_case"]["author"], "ana");
        assert_eq!(
            rows[0]["missing_case"]["like"],
            "the author renames a draft"
        );
        assert_eq!(
            (&error["file"], &error["line"]),
            (&json!("src/project.aivl"), &json!(10))
        );
        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .contains("under actor \"someone-else\"")
        );
    }

    #[test]
    fn a_reversed_check_or_a_leaked_identity_fails_with_the_concrete_case() {
        let base = approved();
        let reversed = RULES.replace("ctx.actor == ctx.author", "ctx.actor != ctx.author");
        // Same types and grants. Only the stored value reveals the copy.
        let leaked = RULES.replace("..old, title: input.title", "..old, title: ctx.actor");
        for (rules, count, actual) in [
            (reversed, 2, json!({"value":null})),
            (leaked, 1, json!({"value":{"title":"ana","approved":false}})),
        ] {
            let app = service(MANIFEST, DOMAIN, &rules);
            let error = check(app.path(), CASES, Some(base.path()), Some("K004"));
            let rows = error["details"]["mismatches"].as_array().unwrap();
            assert_eq!(rows.len(), count, "{error}");
            assert_eq!(rows[0]["operation"], "project.edit");
            assert_eq!(rows[0]["case"]["expect"]["title"], "Final");
            assert_eq!(rows[0]["actual"], actual);
        }
    }

    #[test]
    fn disclosures_and_lost_grants_need_a_new_baseline() {
        let base = approved();
        let creator = DOMAIN.replace("approved Bool)", "approved Bool, creator String)");
        let stored = RULES
            .replace("create ctx Time", "create ctx Review")
            .replace(
                "Task(title: input.title, approved: False)",
                "Task(title: input.title, approved: False, creator: ctx.author)",
            );
        let wider = MANIFEST.replace("quota = \"editor\"", "quota = \"member\"");
        for (new, old, field, reader, after) in [
            (
                service(MANIFEST, &creator, &stored),
                &base,
                "tasks[].creator",
                "editor",
                true,
            ),
            (
                service(&wider, DOMAIN, RULES),
                &base,
                "quota",
                "member",
                true,
            ),
            (
                approved(),
                &service(&wider, DOMAIN, RULES),
                "quota",
                "member",
                false,
            ),
        ] {
            let error = check(new.path(), CASES, Some(old.path()), Some("K005"));
            let change = json!({"surface":"read","field":field,"input":reader,"before":!after,"after":after});
            let witnesses = error["details"]["witnesses"].as_array().unwrap();
            assert!(witnesses.contains(&change), "{error}");
            assert_eq!(
                error["message"]
                    .as_str()
                    .unwrap()
                    .starts_with("New disclosure"),
                after
            );
        }
        check(base.path(), CASES, None, Some("K005"));

        // Once approved, the same field only needs cases that expect it. The
        // host makes both identities equal on creation, so no check is due.
        let next = service(MANIFEST, &creator, &stored);
        let cases = edit(CASES, |v| {
            v[0]["cases"][0]["expect"]["creator"] = json!("ana");
            for (suite, case) in [(1, 0), (1, 1), (1, 2), (2, 0), (2, 1), (2, 2)] {
                let case = &mut v[suite]["cases"][case];
                case["given"]["old"]["creator"] = json!("ana");
                if !case["expect"].is_null() {
                    case["expect"]["creator"] = json!("ana");
                }
            }
        });
        let base = service(MANIFEST, &creator, &stored);
        check(next.path(), &cases, Some(base.path()), None);
    }

    #[test]
    fn nested_fields_and_sql_exposure_count_in_every_guarded_profile() {
        let absent = edit(EXPENSES, |v| v[0]["operation"] = json!("missing.main"));
        let examples = Path::new("../../examples");
        // An unchanged project passes the grants and stops at the operation.
        for name in ["tasks", "shipments", "review", "narrative", "documents"] {
            let root = examples.join(name);
            let copy = tempfile::tempdir().unwrap();
            duplicate(&root, copy.path());
            check(&root, &absent, Some(copy.path()), Some("K002"));
        }
        let read = |name: &str| fs::read_to_string(examples.join(name)).unwrap();
        let (manifest, domain, entry) = (
            include_str!("projects/shipments.toml"),
            read("shipments/src/domain.aivl"),
            read("shipments/src/shipment.aivl"),
        );
        let base = project(manifest, &[("domain", &domain), ("shipment", &entry)]);
        let nested = domain.replace("time Int", "time Int, driver String");
        let exposed = manifest.replace("notes = \"owner\"", "notes = \"owner Exp\"");
        assert!(nested != domain && exposed != manifest);
        for (manifest, domain, surface, field) in [
            (manifest, &nested, "read", "events.driver"),
            (&*exposed, &domain, "sql_plaintext", "notes"),
        ] {
            let new = project(manifest, &[("domain", domain), ("shipment", &entry)]);
            let error = check(new.path(), &absent, Some(base.path()), Some("K005"));
            let witnesses = error["details"]["witnesses"].as_array().unwrap();
            assert!(
                witnesses
                    .iter()
                    .any(|w| w["surface"] == surface && w["field"] == field),
                "{error}"
            );
        }
    }

    // The manifest names the query. Its Aiv parameter decides what it reads.
    #[test]
    fn a_query_that_reads_one_more_field_differs_from_the_approved_project() {
        let tasks = Path::new("../../examples/tasks");
        let absent = edit(EXPENSES, |v| v[0]["operation"] = json!("missing.main"));
        let app = tempfile::tempdir().unwrap();
        duplicate(tasks, app.path());
        let (from, to) = ("Summary(effort Int", "Summary(title String, effort Int");
        projects::edit(app.path(), "src/domain.aivl", from, to);
        projects::fill(app.path(), "queries/estimate", &["reads+=title"]);
        let error = check(app.path(), &absent, Some(tasks), Some("K005"));
        assert_eq!(
            error["details"]["changes"],
            json!([{"setting":"queries/estimate.reads","before":["effort","status"],
                "after":["effort","status","title"]},
                {"setting":"query.estimate.read","before":["effort","status"],
                "after":["effort","status","title"]}])
        );
    }

    const OWN: &str = "ctx.actor == ctx.author";

    fn without(operation: &str) -> String {
        edit(CASES, |v| {
            let suites = v.as_array_mut().unwrap();
            suites.retain(|suite| suite["operation"] != operation);
        })
    }

    #[test]
    fn a_deleted_ownership_check_never_passes() {
        let base = approved();
        let message = |rules: &str, cases: &str, code| {
            let app = service(MANIFEST, DOMAIN, rules);
            check(app.path(), cases, Some(base.path()), Some(code)).to_string()
        };
        // Only allowed edits, so the cases alone would not notice.
        let allowed = edit(CASES, |v| {
            v[1]["cases"].as_array_mut().unwrap().remove(1);
        });

        let other = RULES.replace(OWN, "ctx.actor != \"\"");
        let error = message(&other, &allowed, "K005");
        assert!(error.contains("project.edit compares the actor with context.author"));
        assert!(error.contains(r#""approved":"ctx.actor == ctx.author""#));

        let copied = RULES.replace(OWN, "ctx.actor != \"\" && me(ctx).title == ctx.author")
            + "\nme c Review = Title(c.actor)\n";
        assert!(message(&copied, &allowed, "K007").contains("me(ctx).title == ctx.author"));

        let blind = RULES
            .replace("edit ctx Review", "edit ctx Time")
            .replace(&format!("{OWN} && "), "");
        for cases in [&without("project.edit"), &allowed, CASES] {
            assert!(message(&blind, cases, "K005").contains("ctx.actor == ctx.author"));
        }
    }

    /// The owner is a stored field and the context holds only the actor.
    #[test]
    fn a_deleted_check_against_a_stored_owner_fails_by_name() {
        let domain = DOMAIN
            .replace(
                "closes_at Int)",
                "closes_at Int, boss String, members List(String))",
            )
            .replace("approved Bool)", "approved Bool, owner String)")
            .replace("Time(now Int)", "Time(now Int, actor String)");
        let manifest = MANIFEST.replace(
            "closes_at = \"editor\"",
            "closes_at = \"editor\", boss = \"editor\", members = \"editor\"",
        );
        const BOSS: &str = "ctx.actor == project.boss";
        const OWNER: &str = "ctx.actor == old.owner";
        const MEMBER: &str = "any(project.members, is(ctx.actor))";
        let rules = RULES
            .replace(
                "  open(project, ctx.now) && input.title",
                &format!("  {BOSS} && open(project, ctx.now) && input.title"),
            )
            .replace(
                "Task(title: input.title, approved: False)",
                "Task(title: input.title, approved: False, owner: ctx.actor)",
            )
            .replace("create ctx Time project", "create ctx Time project Project")
            .replace("edit ctx Review", "edit ctx Time")
            .replace(OWN, &format!("{OWNER} && {MEMBER}"))
            + "\nis member name = member == name\n";
        let base = service(&manifest, &domain, &rules);
        let stored = |suites: &[usize]| {
            edit(CASES, |v| {
                let mut kept = Vec::new();
                for &i in suites {
                    for case in v[i]["cases"].as_array_mut().unwrap() {
                        case["given"]["parent"]["boss"] = json!("ana");
                        case["given"]["parent"]["members"] = json!(["zoe", "ana", "bo"]);
                        for place in ["given", "expect"] {
                            let row = if place == "given" {
                                &mut case["given"]["old"]
                            } else {
                                &mut case["expect"]
                            };
                            if row.is_object() {
                                row["owner"] = json!("ana");
                            }
                        }
                        if i == 0 {
                            case["given"].as_object_mut().unwrap().remove("old");
                        }
                    }
                    kept.push(v[i].clone());
                }
                // Both identities appear here in one more refusal each.
                if let Some(create) = kept.iter_mut().find(|s| s["operation"] == "project.create") {
                    let mut case = create["cases"][0].clone();
                    case["name"] = json!("only the boss creates");
                    case["actor"] = json!("bo");
                    case["expect"] = Value::Null;
                    create["cases"].as_array_mut().unwrap().push(case);
                }
                if let Some(edit) = kept.iter_mut().find(|s| s["operation"] == "project.edit") {
                    let mut case = edit["cases"][0].clone();
                    case["name"] = json!("an owner who left");
                    case["given"]["parent"]["members"] = json!(["zoe"]);
                    case["expect"] = Value::Null;
                    edit["cases"].as_array_mut().unwrap().push(case);
                }
                *v = json!(kept);
            })
        };
        let app = service(&manifest, &domain, &rules);
        let report = check(app.path(), &stored(&[0, 1, 2]), Some(base.path()), None);
        let edits = report["operations"][1]["comparisons"].as_array().unwrap();
        assert_eq!(edits.len(), 2, "{report}");

        // Nobody wrote cases for the operation that lost its check.
        for (check_text, suites, place) in [
            (format!("{BOSS} && "), vec![1, 2], "parent.boss"),
            (format!("{OWNER} && "), vec![0, 2], "old.owner"),
            (format!(" && {MEMBER}"), vec![0, 2], "parent.members[]"),
        ] {
            assert_eq!(rules.matches(&check_text).count(), 1, "{check_text}");
            // Without its first check, the header of create needs one type less.
            let lean = |rules: String| match check_text.starts_with(BOSS) {
                true => rules.replace("create ctx Time project Project", "create ctx Time project"),
                false => rules,
            };
            let gone = lean(rules.replace(&check_text, ""));
            let gone = service(&manifest, &domain, &gone);
            for cases in [stored(&suites), stored(&[0, 1, 2])] {
                let error = check(gone.path(), &cases, Some(base.path()), Some("K005"));
                assert_eq!(error["details"]["deleted"][0]["compared_with"], place);
            }
            // Two rows made the same check. The one that stays hides nothing.
            let twice = |first: &str| {
                let mut rows = rules.lines();
                let row = rows.find(|row| row.contains(check_text.trim())).unwrap();
                let extra = row.replace("input.title != \"\"", "input.title == \"Reset\"");
                let both = format!("{}\n{row}", extra.replace(&check_text, first));
                let rules = rules.replace(row, &both);
                let rules = if first.is_empty() { lean(rules) } else { rules };
                service(&manifest, &domain, &rules)
            };
            let (one, two) = (twice(""), twice(&check_text));
            let cases = stored(&[0, 1, 2]);
            let error = check(one.path(), &cases, Some(two.path()), Some("K005"));
            assert_eq!(
                error["details"]["deleted"][0]["times"],
                json!({"approved":2,"here":1})
            );
            // The check is still there and nobody asked about it.
            let error = check(
                app.path(),
                &stored(&suites),
                Some(base.path()),
                Some("K001"),
            );
            assert!(
                error["message"]
                    .as_str()
                    .unwrap()
                    .contains("receives an identity")
            );
        }
    }

    /// The approved rule could hide a check in a use that nobody can follow.
    #[test]
    fn a_baseline_out_of_sight_cannot_vouch_for_a_deleted_check() {
        let also = format!("{OWN} && known([ctx.actor])");
        let rules = RULES.replace(OWN, &also)
            + "\nknown names = case names\n  [name, ..] -> name != \"zoe\"\n  _ -> False\n";
        let base = service(MANIFEST, DOMAIN, &rules);
        let error = check(approved().path(), CASES, Some(base.path()), Some("K005"));
        let message = error["message"].as_str().unwrap();
        assert!(message.contains("cannot tell whether a check was deleted"));
    }

    #[test]
    fn a_stored_field_that_keeps_its_name_keeps_its_type() {
        let base = approved();
        let text = |ty: &str| {
            let domain = DOMAIN.replace("approved Bool", &format!("approved {ty}"));
            let rules = RULES
                .replace("approved: False", "approved: \"\"")
                .replace("!old.approved", "old.approved == \"\"")
                .replace("approved: True", "approved: ctx.author");
            service(MANIFEST, &domain, &rules)
        };
        let error = check(
            text("String").path(),
            CASES,
            Some(base.path()),
            Some("K005"),
        );
        assert_eq!(
            error["details"]["changes"],
            json!([{"setting":"stored_type.tasks[].approved","before":"Bool","after":"String"}])
        );
    }

    #[test]
    fn a_new_operation_passes_only_with_cases_for_both_actors() {
        let base = approved();
        let manifest = MANIFEST
            .replace("\"approve\"]", "\"approve\", \"reopen\"]")
            .replace(
                "[web.records.tasks.update]",
                "[web.records.tasks.update]\nreopen = \"project.reopen\"",
            );
        let rules = format!(
            "{RULES}\nreopen ctx Time project old input Approval =\n  open(project, ctx.now) && input.confirm -> Ok(Task(..old, approved: False))\n  _ -> Error(Nil)\n"
        );
        let app = service(&manifest, DOMAIN, &rules);
        let error = check(app.path(), CASES, Some(base.path()), Some("K001"));
        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .contains("project.reopen")
        );

        let reopened = |count: usize| {
            edit(CASES, |v| {
                let mut suite = v[2].clone();
                suite["operation"] = json!("project.reopen");
                let cases = suite["cases"].as_array_mut().unwrap();
                cases.truncate(count);
                for case in cases {
                    case["given"]["old"]["approved"] = json!(true);
                    case["expect"] = json!({"title":"Draft","approved":false});
                }
                v.as_array_mut().unwrap().push(suite);
            })
        };
        check(app.path(), &reopened(1), Some(base.path()), Some("K008"));
        let report = check(app.path(), &reopened(2), Some(base.path()), None);
        let authority = &report["authority"];
        assert_eq!(authority["status"], "only_covered_operations_added");
        let added = authority["added"].as_array().unwrap();
        let settings: Vec<_> = added.iter().map(|row| &row["setting"]).collect();
        assert_eq!(
            settings,
            ["modules/project.exports", "records/tasks.update.reopen"]
        );
    }

    #[test]
    fn every_authority_setting_is_compared_by_name() {
        let base = approved();
        for (from, to, setting) in [
            ("capacity = \"quota\"\n", "", "records/tasks.capacity"),
            (
                "write = \"editor\"",
                "write = \"owner\"",
                "records/tasks.write",
            ),
            (
                "imports = [\"domain\"]",
                "imports = [\"domain\", \"aiv/list\"]",
                "modules/project.imports",
            ),
            (
                "calls = []",
                "calls = [\"any\"]",
                "modules/project.calls",
            ),
            (
                "[modules.domain]\nexports = []",
                "[modules.domain]\nexports = []\ngrants = [\"Read\"]",
                "modules/domain.grants",
            ),
            (
                "\"approve\"]",
                "\"approve\", \"open\"]",
                "modules/project.exports",
            ),
            (
                "role = \"aiv_records\"",
                "role = \"aiv_other\"",
                "postgres.role",
            ),
            (
                "key_env = \"AIV_RECORDS_KEY\"",
                "key_env = \"OTHER_KEY\"",
                "encryption.key_env",
            ),
            (
                "edit = \"project.edit\"\napprove = \"project.approve\"",
                "edit = \"project.approve\"\napprove = \"project.edit\"",
                "records/tasks.update.edit",
            ),
        ] {
            assert!(MANIFEST.contains(from), "{from}");
            let app = service(&MANIFEST.replace(from, to), DOMAIN, RULES);
            let error = check(app.path(), CASES, Some(base.path()), Some("K005"));
            let changes = error["details"]["changes"].as_array().unwrap();
            assert!(
                changes.iter().any(|row| row["setting"] == setting),
                "{error}"
            );
        }

        // Publication and identity settings of a service without records.
        let review = Path::new("../../examples/review");
        let absent = edit(EXPENSES, |v| v[0]["operation"] = json!("missing.main"));
        for (file, from, to, setting) in [
            (
                "product.toml",
                "email = \"encrypted\"",
                "email = \"plain\"",
                "product.toml.identity.email",
            ),
            (
                "product.toml",
                "author_vote = false",
                "author_vote = true",
                "product.toml.publication.author_vote",
            ),
        ] {
            let app = tempfile::tempdir().unwrap();
            duplicate(review, app.path());
            let text = fs::read_to_string(app.path().join(file)).unwrap();
            assert!(text.contains(from), "{from}");
            fs::write(app.path().join(file), text.replace(from, to)).unwrap();
            let error = check(app.path(), &absent, Some(review), Some("K005"));
            assert_eq!(error["details"]["changes"][0]["setting"], setting);
        }
        let app = projects::example("review");
        projects::fill(app.path(), "access/document", &["publish.minimum=1"]);
        fs::copy(review.join("product.toml"), app.path().join("product.toml")).unwrap();
        let error = check(app.path(), &absent, Some(review), Some("K005"));
        let change = &error["details"]["changes"][0];
        assert_eq!(change["setting"], "access/document.publish.minimum");
    }

    #[test]
    fn every_record_operation_with_an_actor_check_needs_cases() {
        let (app, base) = (approved(), approved());
        let partial = without("project.approve");
        let error = check(app.path(), &partial, Some(base.path()), Some("K001"));
        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .contains("project.approve")
        );
        let named = edit(CASES, |v| v[0]["cases"][0]["author"] = json!("ana"));
        check(app.path(), &named, Some(base.path()), Some("K001"));
    }

    // A header states the type of old only where a field is read first.
    const TYPED: &str = "edit ctx Review project old Task";
    const SHORT: &str = "edit ctx Review project old";
    const RENAME: &str = "Ok(Task(..old, title: input.title))";

    /// The message of the refusal for one rewrite of the approved rules.
    fn unnoticed(rules: &str, cases: &str) -> String {
        let (base, app) = (approved(), service(MANIFEST, DOMAIN, rules));
        let error = check(app.path(), cases, Some(base.path()), Some("K009"));
        assert!(error["details"]["unnoticed"][0].is_object(), "{error}");
        error["message"].as_str().unwrap().to_string()
    }

    #[test]
    fn a_new_way_to_allow_needs_a_case_whatever_its_shape() {
        let edit_row = format!("  open(project, ctx.now) && {OWN}");
        assert!(RULES.contains(&edit_row));
        // One more row, before or after the approved one.
        let row = format!("  input.title == \"admin\" -> {RENAME}\n");
        for rules in [
            RULES
                .replace(&edit_row, &format!("{row}{edit_row}"))
                .replace(TYPED, SHORT),
            RULES.replace(&format!("{RENAME}\n"), &format!("{RENAME}\n{row}")),
        ] {
            let message = unnoticed(&rules, CASES);
            assert!(
                message.contains("the new row `input.title == \"admin\""),
                "{message}"
            );
        }
        // One more alternative, written out, behind a new helper or negated.
        let wider = format!("({OWN} || input.title == \"admin\")");
        let message = unnoticed(&RULES.replacen(OWN, &wider, 1), CASES);
        assert!(
            message.contains("the new alternative `input.title == \"admin\"`"),
            "{message}"
        );
        let helper = RULES
            .replacen(OWN, &format!("({OWN} || special(input))"), 1)
            .replace("old Task input Title =\n", "old Task input =\n")
            + "\nspecial input Title = input.title == \"admin\"\n";
        assert!(unnoticed(&helper, CASES).contains("the new alternative `special(input)`"));
        let negated = format!("!(ctx.actor != ctx.author && input.title != \"admin\")");
        let message = unnoticed(&RULES.replacen(OWN, &negated, 1), CASES);
        assert!(message.contains("No case notices"), "{message}");
        // The same with a case for the change as a whole. The new comparison
        // still has to decide something on its own.
        let two = format!(
            "!(ctx.actor != ctx.author && !(input.title == \"admin\" && project.quota == 7))"
        );
        let message = unnoticed(&RULES.replacen(OWN, &two, 1), CASES);
        assert!(message.contains("No case notices"), "{message}");
        // A rule that no case runs, and a rewrite that decides nothing new.
        let message = unnoticed(&RULES.replace("quota >= 0", "quota >= -5"), CASES);
        assert!(message.contains("approved `0` · here `-5`"), "{message}");
        let swapped = RULES.replacen(OWN, "ctx.author == ctx.actor", 1);
        assert!(unnoticed(&swapped, CASES).contains("Restore the approved text"));
    }

    #[test]
    fn a_wanted_change_passes_with_its_case_and_hides_nothing_else() {
        let base = approved();
        // The author may now rename an approved task. Its case says so.
        let wanted = RULES.replacen(" && !old.approved && input.title", " && input.title", 1);
        assert_ne!(wanted, RULES);
        let wanted = wanted.replace(TYPED, SHORT);
        let cases = edit(CASES, |v| {
            v[1]["cases"][2]["expect"] = json!({"title":"Final","approved":true});
        });
        let app = service(MANIFEST, DOMAIN, &wanted);
        check(app.path(), CASES, Some(base.path()), Some("K004"));
        let report = check(app.path(), &cases, Some(base.path()), None);
        let authority = &report["authority"];
        assert_eq!(authority["status"], "changes_examined");
        let changes = authority["changes"].as_array().unwrap();
        assert_eq!(changes.len(), 1, "{report}");
        assert_eq!(changes[0]["approved"], "!old.approved &&");
        assert_eq!(
            changes[0]["noticed_by"]["case"],
            "an approved task is final"
        );

        // The same change with one more way to allow, in three shapes. The
        // last two share tokens with the wanted change, so no part of the text
        // goes back alone. The constant still has to decide in a case.
        let row =
            format!("  input.title == \"admin\" -> {RENAME}\n  open(project, ctx.now) && {OWN}");
        let rules = wanted.replacen(&format!("  open(project, ctx.now) && {OWN}"), &row, 1);
        assert!(unnoticed(&rules, &cases).contains("the new row"));
        let negated = format!("!(ctx.actor != ctx.author && input.title != \"admin\")");
        let message = unnoticed(&wanted.replacen(OWN, &negated, 1), &cases);
        assert!(
            message.contains("the new comparison `input.title != \"admin\"` always holds"),
            "{message}"
        );
        let fields = format!("!(ctx.actor != ctx.author && input.title != old.title)");
        let reads = wanted.replacen(OWN, &fields, 1).replace(SHORT, TYPED);
        let message = unnoticed(&reads, &cases);
        assert!(
            message.contains("`input.title != old.title` always holds"),
            "{message}"
        );
        // No new comparison and no new row. The value arrives as data, and
        // the approved rule and this one decide it differently.
        let listed = wanted.replacen(OWN, "(ctx.actor == ctx.author || special(input.title))", 1)
            + "\nspecial title = case title\n  \"urgent\" | \"admin\" -> True\n  _ -> False\n";
        let urgent = edit(&cases, |v| {
            let mut case = v[1]["cases"][1].clone();
            case["name"] = json!("anyone marks it urgent");
            case["given"]["input"]["title"] = json!("urgent");
            case["expect"] = json!({"title":"urgent","approved":false});
            v[1]["cases"].as_array_mut().unwrap().push(case);
        });
        let message = unnoticed(&listed, &urgent);
        assert!(
            message.contains("with input.title = \"admin\"\" differently"),
            "{message}"
        );
    }

    #[test]
    fn layout_and_order_are_not_changes() {
        let base = approved();
        let mut parts: Vec<&str> = RULES.trim_end().split("\n\n").collect();
        parts.reverse();
        let app = service(MANIFEST, DOMAIN, &format!("{}\n", parts.join("\n\n\n")));
        let report = check(app.path(), CASES, Some(base.path()), None);
        assert_eq!(report["authority"]["status"], "same_as_baseline");
        assert_eq!(report["authority"]["changes"], json!([]));
    }
}

/// An operation of several kinds of record gets its context, its input and other records, each
/// under the name of its parameter. A Dict is an object with the keys.
#[test]
#[cfg(feature = "server")]
fn an_operation_that_reads_other_records_has_cases() {
    let approved = projects::example("shop");
    let line = |price: u32| json!({"product":"tea","name":"Tea","count":2,"price":price});
    let order = |stage: &str| json!({"shop":"main","lines":[line(5)],"total":10,"stage":stage});
    let shop = |open: bool| json!({"name":"Tea","open":open});
    let tea = |sale: &str| json!({"tea":{"shop":"main","name":"Tea","price":5,"cost":1,"sale":sale}});
    let place = |name: &str, open: bool, products: Value, expect: Value| {
        let cart = json!({"shop":"main","lines":[{"product":"tea","count":2}]});
        json!({"name":name,"actor":"ana","given":{"input":{"cart":"c"},"cart":cart,"shop":shop(open),"products":products},"expect":expect})
    };
    let send = |name: &str, role: &str, stage: &str, expect: Value| {
        json!({"name":name,"actor":"bo","author":"ana","given":{"ctx":{"role":role},"old":order(stage)},"expect":expect})
    };
    let cases = json!([
        {"operation":"order.place","cases":[
            place("the price of the product", true, tea("Selling"), order("Placed")),
            place("sold out", true, tea("SoldOut"), Value::Null),
            place("gone", true, json!({}), Value::Null),
            place("closed", false, tea("Selling"), Value::Null)
        ]},
        {"operation":"order.send","cases":[
            send("the staff", "Editor", "Placed", order("Sent")),
            send("the customer", "Owner", "Placed", Value::Null),
            send("twice", "Editor", "Sent", Value::Null)
        ]}
    ]);
    let report = check(approved.path(), &cases.to_string(), None, Some("K005"));
    assert!(report["message"].as_str().unwrap().contains("--against"), "{report}");
    let root = projects::example("shop");
    let report = check(root.path(), &cases.to_string(), Some(approved.path()), None);
    assert_eq!(report["ok"], true, "{report}");
    // Without the condition a closed shop sells, and the case for it says so.
    projects::edit(root.path(), "src/order.aivl", "  !shop.open -> Error(\"closed\")\n", "");
    let report = check(root.path(), &cases.to_string(), Some(approved.path()), Some("K004"));
    assert!(report["message"].as_str().unwrap().contains("closed"), "{report}");
}

/// Only the supplied second and the previous seat enter each decision. No
/// operation runs on a timer or writes an expired hold back to a store.
#[test]
#[cfg(feature = "server")]
fn a_seat_hold_ends_at_its_deadline() {
    const CASES: &str = include_str!("fixtures/rule_seat.json");
    const SEAT: &str = include_str!("fixtures/seat.aivl");
    fn shop() -> TempDir {
        let dir = projects::example("shop");
        let root = dir.path();
        let domain = root.join("src/domain.aivl");
        let mut types = fs::read_to_string(&domain).unwrap();
        types.push_str(
            "\nSeatState = Held | Available | Confirmed\n\
             Seat(state SeatState, ends Result(Int, Nil), note String)\n\
             Clock(now Int)\nRenewal(until Int)\nNote(text String)\n",
        );
        fs::write(domain, types).unwrap();
        fs::write(root.join("src/seat.aivl"), SEAT).unwrap();
        projects::fill(
            root,
            "modules/seat",
            &[
                "exports=main,confirm,renew,cancel,edit",
                "imports=domain",
                "calls=none",
                "grants=none",
                "advisories=strict",
            ],
        );
        projects::fill(
            root,
            "access/seat",
            &[
                "publish.field=none",
                "publish.minimum=none",
                "sql.plaintext=none",
                "share.by=none",
                "within.field=none",
                "name.field=none",
                "write.by=owner",
                "public.when=none",
                "about.whom=owner",
            ],
        );
        projects::fill(
            root,
            "web/seats",
            &[
                "record=seat",
                "list=true",
                "first=oldest",
                "owned=none",
                "create=none",
                "update=confirm seat.confirm, renew seat.renew, cancel seat.cancel, edit seat.edit",
            ],
        );
        dir
    }

    let (approved, candidate) = (shop(), shop());
    let run = |code| check(candidate.path(), CASES, Some(approved.path()), code);
    let report = run(None);
    assert_eq!(report["authority"]["status"], "same_as_baseline", "{report}");
    let operations = report["operations"].as_array().unwrap();
    for (name, count) in [("seat.confirm", 8), ("seat.renew", 6), ("seat.cancel", 4), ("seat.edit", 5)] {
        assert!(operations.iter().any(|op| op["operation"] == name && op["cases"] == count), "{report}");
    }

    // Test each fault independently against the same approved rule and cases.
    for (from, to, operation, name, actual) in [
        (
            "ctx.now >= deadline",
            "ctx.now > deadline",
            "seat.confirm",
            "exactly at expiry",
            json!({"state":"Confirmed","ends":null,"note":"A"}),
        ),
        (
            "Ok(Seat(..seat, state: Available, ends: Error(Nil)))",
            "Ok(Seat(..seat, state: Available))",
            "seat.cancel",
            "cancel clears the deadline",
            json!({"state":"Available","ends":100,"note":"A"}),
        ),
    ] {
        projects::edit(candidate.path(), "src/seat.aivl", from, to);
        let error = run(Some("K004"));
        let wrong = error["details"]["mismatches"].as_array().unwrap();
        assert!(wrong.iter().any(|row| row["operation"] == operation
            && row["case"]["name"] == name
            && row["actual"]["value"] == actual), "{error}");
        fs::write(candidate.path().join("src/seat.aivl"), SEAT).unwrap();
    }
}
