//! Expected outcomes come from case files that never see the rule under test.
//! No service, socket or database.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

const EXPENSES: &str = include_str!("fixtures/rule_expenses.json");
const INVERTED: &str = include_str!("../../../bench/readings/inverted/src/inverted.aivl");
const SENSIBLE: &str = include_str!("../../../bench/readings/moves-opus.aivl");
const PEOPLE: &str = include_str!("../../../bench/readings/grid/src/domain.aivl");
const RULE: &str = "edition = 4\nentry = 'app'\n[modules.app]\nexports = ['main']\nimports = ['aiv/console']\ngrants = ['Print']\n[modules.rule]\nexports = ['main']\nimports = ['domain']\n[modules.domain]\nexports = []\n";

fn project(manifest: &str, files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    for (name, source) in files {
        fs::write(dir.path().join(format!("src/{name}.aivl")), source).unwrap();
    }
    dir
}

fn decision(rule: &str) -> TempDir {
    let app = "main!Print = ~p\"never started\"\n";
    project(RULE, &[("app", app), ("rule", rule), ("domain", PEOPLE)])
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
    assert!(!root.join("build").exists());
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
    assert_eq!(report["grants"], "none_declared");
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

#[test]
fn follow_the_actor_through_names_helpers_and_guards_but_never_guess() {
    let sensible = |own: &str, helpers: &str| {
        format!(
            "main who:domain.Person expense:domain.Expense =\n  {own} -> False\n  expense.approved -> False\n  expense.amount >= 1000 -> who.manager\n  _ -> True\n{helpers}"
        )
    };
    for (own, helpers, module_line, text) in [
        (
            "mine(who, expense)",
            "\nmine p:domain.Person e:domain.Expense = e.author == p.name\n",
            7,
            "e.author == p.name",
        ),
        (
            "mine(who.name, expense)",
            "\nmine name e:domain.Expense = same(name, e.author)\n\nsame a:String b:String = a == b\n",
            9,
            "a == b",
        ),
        (
            "!other(who, expense)",
            "\nother p:domain.Person e:domain.Expense =\n  let me = p.name\n  me != e.author\n",
            9,
            "me != e.author",
        ),
        (
            "mine(who, expense)",
            "\nmine p:domain.Person e:domain.Expense = case e\n  x if x.author == p.name -> True\n  _ -> False\n",
            8,
            "x.author == p.name",
        ),
    ] {
        let rule = sensible(own, helpers);
        let report = check(decision(&rule).path(), EXPENSES, None, None);
        let rows = report["operations"][0]["comparisons"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{rule}\n{report}");
        assert_eq!(rows[0]["comparison"], text, "{rule}");
        assert_eq!(rows[0]["line"], module_line, "{rule}");
        assert_eq!(rows[0]["caught_by"].as_object().unwrap().len(), 3);
    }
    // Unknown uses and an absent comparison stop before any case runs.
    for own in [
        "who.name <> \"\" == expense.author",
        "[who.name] == [expense.author]",
        "domain.Person(who.name, True) == domain.Person(expense.author, True)",
        "expense.author == \"\"",
    ] {
        check(
            decision(&sensible(own, "")).path(),
            EXPENSES,
            None,
            Some("K003"),
        );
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
    let bad: [(&str, Change); 7] = [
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

    const MANIFEST: &str = include_str!("../../../examples/records/aiv.toml");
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
        let base = approved();
        let report = check(base.path(), CASES, Some(base.path()), None);
        assert_eq!(report["grants"], "same_as_baseline");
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
        }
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
        let error = check(base.path(), &weak, Some(base.path()), Some("K007"));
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
        let leaked = RULES.replace("title: input.title", "title: ctx.actor");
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
        let creator = DOMAIN.replace("approved: Bool) }", "approved: Bool, creator: String) }");
        let stored = RULES
            .replace("create ctx:domain.Time", "create ctx:domain.Review")
            .replace(
                "Task(input.title, False)",
                "Task(input.title, False, ctx.author)",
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
        check(next.path(), &cases, Some(next.path()), None);
    }

    #[test]
    fn nested_fields_and_sql_exposure_count_in_every_guarded_profile() {
        let absent = edit(EXPENSES, |v| v[0]["operation"] = json!("missing.main"));
        let examples = Path::new("../../examples");
        // An unchanged project passes the grants and stops at the operation.
        for name in ["tasks", "shipments", "review", "narrative", "documents"] {
            let root = examples.join(name);
            check(&root, &absent, Some(&root), Some("K002"));
        }
        let read = |name: &str| fs::read_to_string(examples.join(name)).unwrap();
        let (manifest, domain, entry) = (
            read("shipments/aiv.toml"),
            read("shipments/src/domain.aivl"),
            read("shipments/src/shipment.aivl"),
        );
        let base = project(&manifest, &[("domain", &domain), ("shipment", &entry)]);
        let nested = domain.replace("time: Int", "time: Int, driver: String");
        let exposed = manifest.replace("notes = \"owner\"", "notes = \"owner Exp\"");
        assert!(nested != domain && exposed != manifest);
        for (manifest, domain, surface, field) in [
            (&manifest, &nested, "read", "events.driver"),
            (&exposed, &domain, "sql_plaintext", "notes"),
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

    #[test]
    fn every_record_operation_with_an_actor_check_needs_cases() {
        let base = approved();
        let partial = edit(CASES, |v| {
            v.as_array_mut().unwrap().pop();
        });
        let error = check(base.path(), &partial, Some(base.path()), Some("K001"));
        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .contains("project.approve")
        );
        let named = edit(CASES, |v| v[0]["cases"][0]["author"] = json!("ana"));
        check(base.path(), &named, Some(base.path()), Some("K001"));
    }
}
