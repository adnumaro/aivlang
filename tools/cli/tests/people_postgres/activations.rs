//! What the database keeps of each activation of the forms, and what an operator reads of it.
use super::keys::{another_root, renew};
use super::service::App;
use crate::projects;
use postgres::{Client, NoTls};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};

/// Whether the command was good, what it told, and what it refused.
fn history(app: &App) -> (bool, String, String) {
    app.told(app.kit("grants").arg("--history"), None)
}

/// The key of an approver, and the file that trusts it.
fn approver(folder: &Path) -> (String, String) {
    let place = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    let (key, trust) = (place("alice"), place("trust"));
    let out = Command::new(env!("CARGO_BIN_EXE_aivk")).args(["contract", "key", "alice", "--key", &key]).output().unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    let public = said.lines().last().unwrap().rsplit(' ').next().unwrap();
    fs::write(&trust, format!("project tasks\napprovals 1\napprover alice {public}\n")).unwrap();
    (key, trust)
}

#[test]
fn a_changed_deadline_rule_needs_a_new_activation() {
    use super::kinds::Site;
    use serde_json::json;
    let mut site = Site::new("shop", json!({"name":"Tickets","open":true}), &[], projects::seats);
    let value = json!({"shop":"main","state":"Held","ends":null,"note":"A"});
    let key = site.done("editor", "POST", "/seats", json!({"id":"one","value":value}));
    let path = format!("/seats/{key}");
    projects::edit(site.app.project(), "src/seat.aivl", "not_held", "already_free");
    site.app.refused(site.app.kit("audit").arg("--active"), "P422", "Active grants unconfirmed");
    site.app.refused(&mut site.app.command(&["people", "expire", "seat"]), "P430", "active forms");
    assert_eq!(site.read("editor", &path), Some(value.clone()));
    site.app.activate(1);
    site.denied("editor", "GET", &path, serde_json::Value::Null);
    site.host = site.app.serve();
    assert_eq!(site.read("editor", &path), Some(value));
    let audit = site.app.ok(site.app.kit("audit").args(["--deep", "--active", "--json"]), None);
    assert_eq!(audit["active_forms_match"], true);
    let (ok, lines, error) = history(&site.app);
    assert!(ok, "{error}");
    assert_eq!(lines.matches("+ Deadline rules SHA-256 ").count(), 2, "{lines}");
    assert_eq!(lines.matches("- Deadline rules SHA-256 ").count(), 1, "{lines}");
}

#[test]
fn the_database_says_since_when_somebody_could_read_a_field() {
    let mut app = App::new("none", "5", &[]);
    let folder = tempfile::tempdir().unwrap();
    let (key, trust) = approver(folder.path());
    // Somebody approves the change of one field.
    projects::fill(app.project(), "access/task", &["notes=member"]);
    let seal = |expect: &[&str]| {
        let mut kit = Command::new(env!("CARGO_BIN_EXE_aivk"));
        kit.args(["contract", "seal", "--key", &key]).args(expect).current_dir(app.project());
        let out = kit.env("AIV_TRUST_FILE", &trust).stdin(Stdio::null()).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let review = seal(&[]);
    seal(&["--expect", review.trim_end().rsplit(' ').next().unwrap()]);
    app.ok(app.kit("grants").args(["--expect", "1"]).env("AIV_TRUST_FILE", &trust), None);
    // One that is refused leaves no row.
    app.refused(app.kit("grants").args(["--expect", "1"]), "P421", "");
    let disabled = app.ok(app.kit("grants").args(["--disable", "--expect", "2"]), None);
    assert_eq!((&disabled["epoch"], &disabled["enabled"]), (&3.into(), &false.into()));
    // The type of the record is no line of a form, and another one needs an activation too.
    projects::edit(app.project(), "src/domain.aivl", "notes String", "notes String, place Result(String, Nil)");
    app.activate(3);
    app.activate(4);
    let (ok, whole, err) = history(&app);
    assert!(ok, "{err}");
    let mut time = |epoch: u8| -> String {
        app.space.one(&format!("SELECT to_char(at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS') || ' UTC' FROM $S.activations WHERE epoch = {epoch}"))
    };
    let start = format!("1 · {} · No approval was asked for.\n  + access/task\n  + access/task about.whom=owner\n  + access/task effort=member\n", time(1));
    assert!(whole.starts_with(&start) && whole.contains("\n  + web/tasks owned=5\n"), "{whole}");
    let public = fs::read_to_string(&trust).unwrap();
    let public = &public.trim_end().rsplit(' ').next().unwrap()[..16];
    let rest = format!(
        "\n2 · {} · Approved by alice {public}\n  + access/task notes=member\n3 · {} · Closed for everybody.\n4 · {} · No approval was asked for.\n  The same forms, with another type of a record or of an operation.\n5 · {} · No approval was asked for.\n  The same forms.\n",
        time(2), time(3), time(4), time(5)
    );
    assert!(whole.contains(&rest), "{rest}\n{whole}");
    assert_eq!(app.space.one::<i64>("SELECT count(*) FROM $S.activations"), 5);

    // The login of the service has no way to the table.
    let mut service = Client::connect(&app.space.url("serve"), NoTls).unwrap();
    let table = format!("{}.activations", app.schema());
    for sql in ["SELECT * FROM $T", "INSERT INTO $T VALUES (9, now(), '')", "UPDATE $T SET at = now()", "DELETE FROM $T", "TRUNCATE $T"] {
        let why = service.batch_execute(&sql.replace("$T", &table)).unwrap_err();
        assert_eq!(why.code().unwrap().code(), "42501", "{sql}");
    }

    // With another root or other keys it says the same.
    for change in [another_root, renew] {
        let (mut migrate, _) = change(&mut app);
        app.ok(&mut migrate, None);
        assert_eq!(history(&app), (true, whole.clone(), String::new()));
    }

    // A row that somebody has changed is named, and the others are still there.
    for (change, back) in [
        ("SET at = at - interval '1 day' WHERE epoch = 2", "SET at = at + interval '1 day' WHERE epoch = 2"),
        ("SET sealed = (SELECT sealed FROM $S.activations WHERE epoch = 4) WHERE epoch = 2", ""),
    ] {
        app.space.run(&format!("UPDATE $S.activations {change}"));
        let (ok, told, err) = history(&app);
        assert!(!ok && told.starts_with(&start) && told.contains("\n2 · This row does not open. Somebody has changed it.\n3 · "), "{told}");
        assert!(err.contains("P404") && err.contains("activations WHERE epoch='2'") && !err.contains("epoch='1'"), "{err}");
        if !back.is_empty() {
            app.space.run(&format!("UPDATE $S.activations {back}"));
            assert!(history(&app).0);
        }
    }
    let older = std::mem::replace(&mut app.key, "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789".into());
    let previous = fs::read_to_string(app.project().join("aiv.toml")).unwrap().replace("AIV_TASKS_KEY", "AIV_OLDER_TASKS_KEY");
    fs::write(app.project().join("previous.toml"), previous).unwrap();
    let mut again = app.kit("migrate");
    again.arg("--from").arg(app.project().join("previous.toml")).arg("--leaked").env("AIV_OLDER_TASKS_KEY", &older);
    app.refused(&mut again, "P405", "activations WHERE epoch='2'");
    // The numbers have no gap, so a row that is gone is missed too.
    app.key = older;
    app.space.run("DELETE FROM $S.activations WHERE epoch IN (1, 2, 5)");
    let (ok, told, err) = history(&app);
    assert!(!ok && told.starts_with("1 to 2 · No row is there. Somebody has removed it.\n3 · ") && told.contains("\n5 · No row is there. Somebody has removed it.\n"), "{told}");
    assert!(err.contains("epoch BETWEEN 1 AND 2") && err.contains("epoch='5'"), "{err}");
    app.space.run("DELETE FROM $S.activations WHERE epoch = 4; UPDATE $S.contract SET grant_epoch = 3");
    let (ok, told, err) = history(&app);
    assert!(!ok && told.contains("\nThe contract has other forms than the last row.") && err.contains("contract WHERE singleton"), "{told}{err}");
}

/// Every namespace has this table from its first deployment on, so a later one does not make up for it.
#[test]
fn a_namespace_without_the_table_of_the_activations_is_refused() {
    let mut app = App::new("none", "5", &[]);
    let role = app.space.role();
    app.space.run(&format!("GRANT SELECT ON $S.activations TO {role}"));
    app.refused(&mut app.kit("audit"), "P404", "grants");
    app.space.run("DROP TABLE $S.activations");
    for (command, code) in [("audit", "P404"), ("deploy", "P407"), ("audit", "P404")] {
        app.refused(&mut app.kit(command), code, "Unexpected columns, types, defaults");
    }
    app.refused(app.kit("grants").args(["--expect", "1"]), "P4", "");
}
