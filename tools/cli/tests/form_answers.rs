//! What `aivk form` answers when it writes a value that cannot be right, and how a check
//! lists what is open. An author learns of a mistake where it was made, with the words
//! that the check has for it.
#![cfg(feature = "server")]
mod projects;
use projects::KIT;
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

/// The answer of the Kit: whether it was good, what it told and what it refused.
fn kit(root: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(KIT).args(args).current_dir(root).output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (out.status.success(), text(out.stdout), text(out.stderr))
}

/// Fill a form of an example. The value is written, whatever the Kit says about it.
#[track_caller]
fn filled(example: &str, form: &str, values: &[&str]) -> (TempDir, String) {
    let dir = projects::example(example);
    let (good, told, refused) = kit(dir.path(), &[&["form", form], values].concat());
    assert!(good, "{told}{refused}");
    let listing = projects::listing(dir.path(), form);
    for value in values.iter().filter(|value| !value.contains("+=")) {
        assert!(listing.lines().any(|line| line == *value), "{value}\n{listing}");
    }
    let note = "Written, and aivk check refuses it:\n";
    assert_eq!(told.ends_with(note), !refused.is_empty(), "{told}{refused}");
    (dir, refused)
}

#[test]
fn a_fill_ends_with_what_the_check_would_say() {
    for (example, form, values, why) in [
        ("checkout", "queue/payment", &["Pending.send=gateway.nothing"][..], "N201 · contracts/queue/payment.aivf · Pending.send has to name a call"),
        ("checkout", "queue/payment", &["people=Draft"], "U018 · contracts/queue/payment.aivf · people · It names no state that asks for a call"),
        ("checkout", "queue/payment", &["on=order"], "N201 · contracts/queue/payment.aivf · `on` names a field"),
        ("tasks", "queries/estimate", &["reads=effort, title"], "H005 · queries/estimate reads effort, title"),
        ("tasks", "queries/other", &["operation=task.other", "reads=effort"], "H005 · Missing equation task.other"),
        ("tasks", "access/task", &["sql.plaintext=nothing"], "P420 · contracts/access/task.aivf · The record Task has no field nothing."),
        ("tasks", "modules/task", &["imports+=aiv/nothing"], "A005 · The Kit has no module aiv/nothing."),
        ("documents", "collections/nodes", &["within=nothing"], "H001 · within in collections/nodes"),
        ("records", "records/tasks", &["capacity=nothing"], "H001 · Record capacity must name an Int field"),
        ("transfer", "transitions/inventory", &["balances=free, nothing"], "U018 · contracts/transitions/inventory.aivf · balances · State has no field nothing."),
        ("hello", "modules/main", &["grants=none"], "E301 · main.main uses print"),
        ("hello", "modules/main", &["grants=Bogus, Print"], "A008 · Unknown capability in main · Bogus"),
    ] {
        let (dir, refused) = filled(example, form, values);
        assert!(refused.starts_with(why), "{form} {values:?}\n{refused}");
        // Word for word, with its place and its command.
        let (good, _, check) = kit(dir.path(), &["check"]);
        assert!(!good && check == refused, "{form} {values:?}\n{refused}\n{check}");
    }
}

/// The state is wrong before anybody has given the other fields of it. What the Kit puts
/// in their place is nobody's mistake.
#[test]
fn a_fill_compares_what_is_there_and_leaves_out_what_is_open() {
    let state = "N201 · contracts/queue/payment.aivf · stage has no state Shipped. Each state of the form asks for its own call.\n";
    let (_dir, refused) = filled("checkout", "queue/payment", &["Shipped.send=gateway.charge"]);
    assert_eq!(refused, state);
    for (example, form, values) in [
        // A state that the program has, with three fields to come.
        ("checkout", "queue/payment", &["Unknown.send=gateway.charge"][..]),
        ("tasks", "queries/other", &["reads=effort"]),
    ] {
        let (_dir, refused) = filled(example, form, values);
        assert_eq!(refused, "", "{form} {values:?}");
    }
}

/// Another form, a module or a record can still come, so there is nothing to compare.
#[test]
fn a_fill_says_nothing_about_what_is_not_there_yet() {
    for (example, form, values) in [
        ("checkout", "queue/payment", &["Pending.send=shop.place"][..]),
        ("checkout", "queue/payment", &["Pending.request=later.charge"]),
        ("documents", "collections/nodes", &["refs=flow later"]),
        ("tasks", "modules/later", &["exports=main"]),
        ("tasks", "modules/task", &["imports+=later"]),
        ("tasks", "queries/later", &["operation=later.answer", "reads=effort"]),
        ("tasks", "access/later", &["title=member"]),
    ] {
        let (_dir, refused) = filled(example, form, values);
        assert_eq!(refused, "", "{form} {values:?}");
    }
    // The first list with documents asks for the forms of the others. They come next.
    let dir = projects::example("documents");
    fs::remove_dir_all(dir.path().join("contracts/collections")).unwrap();
    let list = ["form", "collections/flows", "limit=8", "document=true"];
    let (good, _, refused) = kit(dir.path(), &list);
    assert!(good && refused.is_empty(), "{refused}");
    let (_, _, check) = kit(dir.path(), &["check"]);
    assert!(check.contains(" has no form. Fill it with aivk form collections/"), "{check}");
    // Without sources there is no program to compare with, and without the form of the
    // service there is no call.
    let dir = projects::example("checkout");
    fs::remove_file(dir.path().join("contracts/outbound/gateway.aivf")).unwrap();
    let (good, _, refused) = kit(dir.path(), &["form", "queue/payment", "Pending.send=gateway.nothing"]);
    assert!(good && refused.is_empty(), "{refused}");
    fs::remove_dir_all(dir.path().join("src")).unwrap();
    let (good, _, refused) = kit(dir.path(), &["form", "access/payment", "order=editor"]);
    assert!(good && refused.is_empty(), "{refused}");
}

/// A value that fits gets no other word than before.
#[test]
fn a_fill_that_fits_ends_as_it_did() {
    for (example, form, values) in [
        ("checkout", "queue/payment", &["people=Draft, Pending"][..]),
        ("documents", "access/project", &["notes=member"]),
        ("tasks", "modules/task", &["grants=Print"]),
        ("records", "records/tasks", &["write=owner"]),
    ] {
        let (_dir, refused) = filled(example, form, values);
        assert_eq!(refused, "", "{form} {values:?}");
    }
}

#[test]
fn a_check_has_a_sentence_for_each_open_field_and_each_code_at_the_margin() {
    let dir = projects::example("checkout");
    let root = dir.path();
    let form = "queue/payment";
    projects::fill(root, form, &["Unknown.send=gateway.charge", "people=Draft"]);
    let (good, _, refused) = kit(root, &["check"]);
    let all = "U001 · contracts/queue/payment.aivf · Unknown.key · Still open. It takes input.
    Unknown.request · Still open. It takes module.function.
    Unknown.settle · Still open. It takes module.function.
  Fill it with aivk form queue/payment Unknown.key=.. Unknown.request=.. Unknown.settle=..
U018 · contracts/queue/payment.aivf · people · It names no state that asks for a call, so nobody could ask for one. Add it, as aivk form queue/payment people+=Pending.
";
    assert!(!good && refused == all, "{refused}");
    // One field, one line.
    let dir = projects::example("tasks");
    projects::fill(dir.path(), "queries/other", &["operation=task.estimate"]);
    let (good, _, refused) = kit(dir.path(), &["check"]);
    let one = "U001 · contracts/queries/other.aivf · reads · Still open. It takes field, .. as its value. Fill it with aivk form queries/other reads=..\n";
    assert!(!good && refused == one, "{refused}");
}

/// The number of fields that a fill tells is the number of lines that the listing has.
#[test]
fn a_fill_counts_what_the_listing_shows() {
    for (example, form) in [
        ("documents", "access/project"),
        ("documents", "collections/nodes"),
        ("checkout", "queue/payment"),
        ("tasks", "modules/task"),
    ] {
        let dir = projects::example(example);
        let (_, listed, _) = kit(dir.path(), &["form", form]);
        let listed: Vec<_> = listed.lines().filter(|line| line.contains('=') && !line.contains(' ') || line.contains(", ") && !line.contains("aivk")).collect();
        let (_, told, _) = kit(dir.path(), &["form", form, listed[0]]);
        let count = listed.len();
        assert!(told.starts_with(&format!("{form} · {count} of {count} filled.\n")), "{listed:#?}\n{told}");
        let (_, all, _) = kit(dir.path(), &["form"]);
        assert!(all.contains(&format!("{form} · {count} of {count} filled.\n")), "{all}");
    }
}

#[test]
fn a_reader_that_is_none_is_refused_under_the_name_of_the_field() {
    let dir = projects::example("documents");
    let (good, _, refused) = kit(dir.path(), &["form", "access/project", "notes=reader"]);
    let why = "U003 · contracts/access/project.aivf · notes · This value is not accepted. notes takes owner | editor | member | public.\n";
    assert!(!good && refused == why, "{refused}");
}

/// The folder of a project stands where it stands for `outbound/`, also if its name
/// could be one of a field.
#[test]
fn a_folder_with_a_project_is_the_project_for_every_kind_of_form() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    projects::place("documents", &root.join("doc"));
    let (good, whole, _) = kit(&root.join("doc"), &["form", "access/project"]);
    assert!(good && whole.contains("\nnotes="), "{whole}");
    for form in ["access/project", "collections/nodes", "modules/project", "web/projects"] {
        let (_, own, _) = kit(&root.join("doc"), &["form", form]);
        let (good, told, refused) = kit(root, &["form", form, "doc"]);
        assert!(good && told == own, "{form}\n{told}{refused}");
    }
    let (good, told, refused) = kit(root, &["form", "access/project", "doc", "notes=member"]);
    assert!(good && refused.is_empty(), "{told}{refused}");
    assert!(projects::listing(&root.join("doc"), "access/project").contains("\nnotes=member\n"));
    // Any other word is a field, and the record has none of this name.
    let (good, _, refused) = kit(&root.join("doc"), &["form", "access/project", "salary"]);
    let why = "U002 · contracts/access/project.aivf · salary · The record has no such field. It has title, sheets, flows, nodes, connections, scenes, layers, pins, notes.\n";
    assert!(!good && refused == why, "{refused}");
}

/// The field names the effects, and a check knows each of them and no other.
#[test]
fn the_grants_of_a_module_are_the_ones_that_the_field_names() {
    let dir = projects::example("hello");
    let (_, told, _) = kit(dir.path(), &["form", "modules/main", "grants"]);
    let (_, names) = told.split_once("They are ").unwrap();
    let (plain, scoped) = names.lines().next().unwrap().split_once(", and ").unwrap();
    let plain: Vec<_> = plain.split([',', ' ']).filter(|word| !["", "and"].contains(word)).collect();
    assert_eq!(plain.len(), 8, "{told}");
    // External asks hex.pm, so a fill does not compare it.
    for grant in plain.iter().filter(|grant| **grant != "External") {
        let (_dir, refused) = filled("hello", "modules/main", &[&format!("grants+={grant}")]);
        assert!(!refused.contains("A008"), "{grant} {refused}");
    }
    for grant in ["Read<store>", "Write<store>"] {
        assert!(scoped.contains(grant), "{told}");
        let (_dir, refused) = filled("hello", "modules/main", &[&format!("grants+={grant}")]);
        assert!(!refused.contains("A008"), "{grant} {refused}");
    }
}

/// A type can be a `Case` and a field a `test`. Only the name of a service, of a transition and
/// of a record with a rule, which is the name of its module, cannot be one of these words.
#[test]
fn a_program_with_words_of_another_language_as_names_has_its_forms() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    let config = fs::read_to_string("../../examples/tasks/aiv.toml").unwrap();
    fs::write(root.join("aiv.toml"), config).unwrap();
    let domain = "Ticket(title String, implement Int, test String, macro List(Row))\nCase(opened Int)\nRow(id String, else String)\nBrief(implement Int)\nAsk(echo Int)\nReply(delegate Int)\n";
    fs::write(root.join("src/domain.aivl"), domain).unwrap();
    let rule = "main next Ticket = next.title != \"\" && next.test != \"\"\n\nauto view Brief request Ask = Reply(delegate: request.echo + view.implement)\n";
    fs::write(root.join("src/ticket.aivl"), rule).unwrap();
    for (form, values) in [
        ("modules/domain", &["exports=none"][..]),
        ("modules/ticket", &["exports=auto,main", "imports=aiv/tx,domain", "auto.goal=Answer"]),
        ("access/ticket", &["test=member", "implement=member", "macro=member"]),
        ("web/import", &["list=true"]),
        ("collections/macro", &["limit=8", "write=editor"]),
        ("queries/derive", &["operation=ticket.auto", "reads=implement"]),
    ] {
        projects::fill(root, form, values);
    }
    let (good, told, refused) = kit(root, &["check"]);
    assert!(good, "{told}{refused}");
    projects::fill(root, "access/case", &["opened=member"]);
    let (good, _, refused) = kit(root, &["check"]);
    assert!(!good && refused.contains("contracts/access/case.aivf") && refused.contains("no module can have this name"), "{refused}");
    for form in ["outbound/case", "transitions/test"] {
        let (good, _, refused) = kit(root, &["form", form, "host=localhost"]);
        assert!(!good && refused.starts_with("U013 · "), "{refused}");
    }
}
