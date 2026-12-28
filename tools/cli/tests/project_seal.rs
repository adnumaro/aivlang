#![cfg(feature = "server")]
//! One approval for every form that is not of a service outside. Real keys, a trust
//! file outside the project, and no network.
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::{TempDir, tempdir};

mod projects;
use projects::KIT;

const SEAL: &str = "contracts/project.seal";

/// A project with roles, and the keys of two approvers outside it.
struct Desk {
    root: TempDir,
    keys: TempDir,
}

impl Desk {
    fn new(example: &str, approvals: usize) -> Self {
        let desk = Self {
            root: projects::example(example),
            keys: tempdir().unwrap(),
        };
        let mut trust = format!("project shop\napprovals {approvals}\n");
        for name in ["alice", "bob"] {
            let file = desk.key(name);
            let (ok, said) = desk.kit(false, &["contract", "key", name, "--key", &file]);
            assert!(ok, "{said}");
            let public = said.lines().last().unwrap().rsplit(' ').next().unwrap();
            trust += &format!("approver {name} {public}\n");
        }
        fs::write(desk.keys.path().join("trust"), trust).unwrap();
        desk
    }

    fn key(&self, name: &str) -> String {
        self.keys.path().join(name).to_str().unwrap().into()
    }

    fn root(&self) -> &Path {
        self.root.path()
    }

    /// `trusted` is whether this environment names a trust file.
    fn kit(&self, trusted: bool, args: &[&str]) -> (bool, String) {
        let mut command = Command::new(KIT);
        command.args(args).current_dir(self.root());
        command.stdin(Stdio::null()).env_remove("AIV_TRUST_FILE");
        if trusted {
            command.env("AIV_TRUST_FILE", self.keys.path().join("trust"));
        }
        let out = command.output().unwrap();
        let text = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
        (out.status.success(), text)
    }

    #[track_caller]
    fn good(&self, args: &[&str]) -> String {
        let (ok, said) = self.kit(true, args);
        assert!(ok, "{args:?} {said}");
        said
    }

    #[track_caller]
    fn refused(&self, args: &[&str], why: &str) {
        let (ok, said) = self.kit(true, args);
        assert!(!ok && said.contains(why), "{args:?} {why}\n{said}");
    }

    /// Review and then sign exactly that. Returns the review.
    #[track_caller]
    fn sign(&self, name: &str) -> String {
        let key = self.key(name);
        let review = self.good(&["contract", "seal", "--key", &key]);
        let expect = review.trim_end().rsplit(' ').next().unwrap();
        let said = self.good(&["contract", "seal", "--key", &key, "--expect", expect]);
        assert!(said.starts_with(&format!("Signed {SEAL} · {name} ")), "{said}");
        review
    }
}

#[test]
fn an_approval_is_asked_for_only_where_keys_are_trusted() {
    let desk = Desk::new("tasks", 1);
    // Nobody named a trust file, so nothing changes for whoever has no keys.
    let (ok, said) = desk.kit(false, &["build"]);
    assert!(ok, "{said}");
    let none = "U011 · contracts/project.seal · Nobody has approved the forms of this project. An operator reviews the forms with aivk contract seal --key FILE.";
    desk.refused(&["build"], none);
    desk.refused(&["serve", "--port", "0"], none);
    // An author goes on, and reads what is missing.
    let said = desk.good(&["check"]);
    assert!(said.contains(&none["U011 · ".len()..]), "{said}");
    let review = desk.sign("alice");
    let start = "Review · every form but those of outside services · your first approval, so all of it\n  + access/task\n  + access/task effort=member\n";
    assert!(review.starts_with(start), "{review}");
    assert!(review.contains("\n  + queries/estimate reads=effort, status\n"), "{review}");
    let said = desk.good(&["build"]);
    assert!(said.contains("Approved · the other forms · alice "), "{said}");
    // The contracts are signed and not the program, so an edit of src/ keeps it.
    projects::edit(desk.root(), "src/task.aivl", "\"invalid_task\"", "\"no_task\"");
    desk.good(&["build"]);
    let again = desk.good(&["contract", "seal", "--key", &desk.key("alice")]);
    assert!(again.contains("changes since your last approval\n  none\n"), "{again}");
}

#[test]
fn a_change_of_authority_shows_as_text_and_waits_for_an_approval() {
    let desk = Desk::new("tasks", 1);
    desk.sign("alice");
    projects::fill(desk.root(), "access/task", &["notes=member"]);
    let why = "U006 · contracts/project.seal · The forms are not as they were approved:\n  + access/task notes=member\n  Undo what you did not mean.";
    desk.refused(&["build"], why);
    let said = desk.good(&["contract", "seal"]);
    assert!(said.contains("Nobody has approved it.\n  + access/task notes=member\n"), "{said}");
    // The author's own seal has no signature, and the review shows the same line.
    desk.refused(&["build"], "0 of 1 approvals");
    let review = desk.sign("alice");
    let lines = "changes since your last approval\n  + access/task notes=member\n";
    assert!(review.contains(lines), "{review}");
    desk.good(&["build"]);
    let text = fs::read_to_string(desk.root().join(SEAL)).unwrap();
    assert!(text.contains("\napproved\n  access/task\n  access/task effort=member\n  access/task notes=member\n"), "{text}");
    // A role that goes away is a change too.
    projects::fill(desk.root(), "access/task", &["title=owner"]);
    desk.refused(&["build"], "\n  - access/task title=member\n");
}

/// The time of a session grants something also as the Kit begins it, so whoever signs reads it, and
/// what it means. A site without a service has no session.
#[test]
fn the_review_says_how_long_a_session_lasts() {
    let desk = Desk::new("desk", 1);
    let line = |minutes: &str, time: &str| {
        format!("pages/sitemap session_minutes={minutes} (a person signs in again {time} after they did, however often they come back)\n")
    };
    let start = line("720", "12 hours");
    let review = desk.sign("alice");
    assert!(review.contains(&format!("\n  + {start}")), "{review}");
    let text = fs::read_to_string(desk.root().join(SEAL)).unwrap();
    assert!(text.contains("\n  pages/sitemap session_minutes=720\n"), "{text}");
    for (minutes, time) in [("1", "1 minute"), ("15", "15 minutes"), ("1500", "1 day and 1 hour"), ("576000", "400 days")] {
        projects::fill(desk.root(), "pages/sitemap", &[&format!("session_minutes={minutes}")]);
        let review = desk.good(&["contract", "seal", "--key", &desk.key("alice")]);
        let lines = format!("changes since your last approval\n  + {}  - {start}", line(minutes, time));
        assert!(review.contains(&lines), "{review}");
    }
    desk.refused(&["build"], &format!("as they were approved:\n  + {}  - {start}", line("576000", "400 days")));
    for wrong in ["0", "576001", "none", "7.5"] {
        let why = "session_minutes · This value is not accepted. session_minutes takes 1..576000. 576000 minutes are 400 days, and browsers keep no cookie longer. So this limit is theirs and not one of Aiv.";
        desk.refused(&["form", "pages/sitemap", &format!("session_minutes={wrong}")], why);
    }
    let site = Desk::new("pages", 1).sign("alice");
    assert!(site.contains("\n  + pages/sitemap view=main.view\n") && !site.contains("session"), "{site}");
}

/// Whoever signs reads in words what an erasure takes and what it leaves. A new field is such a line
/// too, although its form says nothing about it.
#[test]
fn the_review_says_what_an_erasure_leaves() {
    let desk = Desk::new("practice", 1);
    let review = desk.sign("alice");
    for line in [
        "access/bill address.about=client",
        "bill.address: goes when the person for whom its client stands is erased",
        "bill.phone: goes when its owner is erased",
        "bill.remark: goes when the owner of the practice around it is erased",
        "bill.total: stays, whoever is erased",
        "client: goes whole when the person for whom it stands is erased",
        "diary: goes whole when its owner is erased",
        "practice.name: stays, whoever is erased",
    ] {
        assert!(review.contains(&format!("\n  + {line}\n")), "{line}\n{review}");
    }
    desk.good(&["build"]);
    // No form changes. The email stays with every bill, and nobody has agreed to that.
    projects::edit(desk.root(), "src/domain.aivl", "total Int, ", "total Int, email String, ");
    let why = "U006 · contracts/project.seal · The forms are not as they were approved:\n  + bill.email: stays, whoever is erased\n  Undo what you did not mean.";
    desk.refused(&["build"], why);
    projects::fill(desk.root(), "web/diaries", &["owned=none", "update=none"]);
    projects::fill(desk.root(), "access/diary", &["about.whom=nobody", "write.by=editor"]);
    // Another form can say whose something is: nobody owns a diary now, and somebody the practice.
    let lines = "  - opinion: goes whole when the owner of the diary around it is erased\n  + opinion: goes whole when the owner of the practice around it is erased\n";
    let review = desk.sign("alice");
    assert!(review.contains(lines) && review.contains("\n  + diary.text: stays, whoever is erased\n"), "{review}");
    // Nobody signs as long as one of these questions is open.
    projects::fill(desk.root(), "access/diary", &["about.whom=none"]);
    desk.refused(&["contract", "seal", "--key", &desk.key("alice")], "U046 · contracts/access/diary.aivf · about.whom · Still open.");
    let text = fs::read_to_string(desk.root().join(SEAL)).unwrap();
    assert!(text.contains("\n\nerasure\n  bill.address: goes when"), "{text}");
    fs::write(desk.root().join(SEAL), text.replace("bill.total: stays, whoever is erased", "bill.total: stays, and that is fine")).unwrap();
    projects::fill(desk.root(), "access/diary", &["about.whom=nobody"]);
    desk.refused(&["build"], "This is no seal that this Kit writes");
}

/// Whoever signs also reads for how many days an operator can take somebody back. Without this form there are 7.
#[test]
fn the_review_says_for_how_long_an_erasure_can_be_undone() {
    let desk = Desk::new("practice", 1);
    assert!(!desk.sign("alice").contains("people/"));
    for (days, says) in [("7", "an operator can undo an erasure for 7 days"), ("1", "an operator can undo an erasure for 1 day"), ("0", "nobody can undo an erasure")] {
        projects::fill(desk.root(), "people/service", &[&format!("erase_days={days}")]);
        let review = desk.good(&["contract", "seal", "--key", &desk.key("alice")]);
        assert!(review.contains(&format!("\n  + people/service\n  + people/service erase_days={days} ({says})\n")), "{review}");
    }
    for wrong in ["36501", "none", "07", "1.5"] {
        let why = "erase_days · This value is not accepted. erase_days takes 0..36500. 36500 days are 100 years. With 0 nobody can undo an erasure.";
        desk.refused(&["form", "people/service", &format!("erase_days={wrong}")], why);
    }
    let file = projects::example("tasks");
    projects::fill(file.path(), "people/service", &["erase_days=30"]);
    let out = Command::new(KIT).arg("check").arg(file.path()).output().unwrap();
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(!out.status.success() && said.starts_with("U017 · contracts/people/service.aivf · The people of this program are not in its database, so it erases nobody."), "{said}");
}

#[test]
fn enough_listed_keys_have_to_sign_the_same_lines() {
    let desk = Desk::new("tasks", 2);
    desk.sign("alice");
    desk.refused(&["build"], "1 of 2 approvals of a key that this environment trusts");
    desk.sign("bob");
    desk.good(&["build"]);
    let file = desk.root().join(SEAL);
    let signed = fs::read_to_string(&file).unwrap();
    // Whoever writes the project can write its seal, and that approves nothing.
    let widened = signed.replace("title=member", "title=editor");
    fs::write(&file, &widened).unwrap();
    desk.refused(&["build"], "This is no seal that this Kit writes");
    projects::fill(desk.root(), "access/task", &["notes=member"]);
    desk.good(&["contract", "seal"]);
    let (_, signatures) = signed.split_once("\nsignatures\n").unwrap();
    let own = fs::read_to_string(&file).unwrap();
    fs::write(&file, own + signatures).unwrap();
    desk.refused(&["build"], "0 of 2 approvals");
    // Another key than the listed one of that name does not sign.
    let other = desk.keys.path().join("other").to_str().unwrap().to_owned();
    let (ok, _) = desk.kit(false, &["contract", "key", "alice", "--key", &other]);
    assert!(ok);
    let args = ["contract", "seal", "--key", &other];
    desk.refused(&args, "does not list this key for this role under its name");
    let args = ["contract", "seal", "--key", &desk.key("alice"), "--expect", "0"];
    desk.refused(&args, "This is not what you reviewed. Nothing was signed.");
}

/// Types beside a form are part of what somebody approves.
#[test]
fn the_types_beside_a_form_belong_to_the_approval() {
    let desk = Desk::new("transfer", 1);
    desk.sign("alice");
    desk.good(&["build"]);
    let types = "contracts/transitions/inventory.aivl";
    projects::edit(desk.root(), types, "revision Int, previous", "revision Int, before");
    projects::edit(desk.root(), "src/inventory.aivl", "previous", "before");
    desk.refused(&["build"], "\n  + transitions/inventory State(free Int, held Int, sent Int, revision Int, before Int)\n");
}

/// An editor saved the form as text. The seal has the values, so the command that
/// fills it again is complete.
#[test]
fn a_damaged_form_gets_its_values_back_from_the_seal() {
    let desk = Desk::new("review", 1);
    let (ok, said) = desk.kit(false, &["contract", "seal"]);
    assert!(ok, "{said}");
    let form = desk.root().join("contracts/access/document.aivf");
    let filled = fs::read(&form).unwrap();
    fs::write(&form, String::from_utf8_lossy(&filled).as_bytes()).unwrap();
    let (ok, said) = desk.kit(false, &["check"]);
    assert!(!ok && said.starts_with("U000 · contracts/access/document.aivf"), "{said}");
    let (_, command) = said.trim_end().split_once("fill it again with ").unwrap();
    fs::remove_file(&form).unwrap();
    projects::command(desk.root(), command);
    assert_eq!(fs::read(&form).unwrap(), filled);
}

#[test]
fn the_seal_of_the_project_and_of_a_service_have_one_command() {
    let desk = Desk::new("payments", 1);
    // A folder in the place of the name is the project.
    let place = desk.root().to_str().unwrap().to_owned();
    let out = Command::new(KIT).args(["contract", "seal", &place]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = fs::read_to_string(desk.root().join(SEAL)).unwrap();
    assert!(text.contains("\n  queue/payment Pending.send=gateway.charge\n"), "{text}");
    assert!(!text.contains("\n  outbound/"), "{text}");
    desk.good(&["contract", "seal", "gateway"]);
    assert!(desk.root().join("contracts/outbound/gateway.seal").is_file());
    desk.refused(&["contract", "fill"], "Name what aivk contract fill is about.");
}

/// Put a text in the place of the seal, with the digest that its lines have. The digest
/// has no key, so whoever writes the project can compute it.
fn forged(root: &Path, rows: &str) {
    use sha2::{Digest, Sha256};
    let body = format!("\napproved\n{rows}\ntypes\n");
    let digest = Sha256::digest(format!("aiv/project-seal/v1\n{body}"));
    let digest: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    fs::write(root.join(SEAL), format!("digest {digest}\n{body}\nsignatures\n")).unwrap();
}

/// A form with the values that it starts with still opens an address.
#[test]
fn a_web_service_that_nobody_approved_does_not_build() {
    let desk = Desk::new("tasks", 1);
    for folder in ["web", "queries"] {
        fs::remove_dir_all(desk.root().join("contracts").join(folder)).unwrap();
    }
    desk.sign("alice");
    desk.good(&["build"]);
    projects::fill(desk.root(), "web/tasks", &["list=false"]);
    desk.refused(&["build"], "\n  + web/tasks\n");
    assert!(desk.sign("alice").contains("last approval\n  + web/tasks\nThe review"));
    desk.good(&["build"]);
}

/// The form of a record keeps everybody but the owner out, and it grants nothing. Without
/// it the program has no roles, and every client is trusted.
#[test]
fn roles_that_somebody_took_away_wait_for_an_approval() {
    let desk = Desk::new("tasks", 1);
    for folder in ["web", "queries"] {
        fs::remove_dir_all(desk.root().join("contracts").join(folder)).unwrap();
    }
    let owner = ["title=owner", "status=owner", "effort=owner"];
    projects::fill(desk.root(), "access/task", &owner);
    desk.sign("alice");
    desk.good(&["build"]);
    fs::remove_dir_all(desk.root().join("contracts/access")).unwrap();
    // Without roles the project has to say where it starts.
    desk.refused(&["build"], "aiv.toml names no entry");
    let config = fs::read_to_string(desk.root().join("aiv.toml")).unwrap();
    fs::write(desk.root().join("aiv.toml"), format!("entry = \"task\"\n{config}")).unwrap();
    desk.refused(&["build"], "\n  - access/task\n");
}

/// The order of the parameters is what the types beside a form are for.
#[test]
fn parameters_in_another_order_wait_for_an_approval() {
    let desk = Desk::new("hello", 1);
    let write = |file: &str, text: &str| fs::write(desk.root().join(file), text).unwrap();
    let main = |given: &str, names: &str| {
        write(
            "src/main.aivl",
            &format!("main!Print = {given} |> total label print\ntotal {names} = order.seats * price.euros\nlabel n = f\"$n:d euros\"\n"),
        );
    };
    let types = "contracts/modules/main.aivl";
    write("src/shop.aivl", "Order(seats Int)\nPrice(euros Int)\n");
    projects::fill(desk.root(), "modules/shop", &["exports=none"]);
    projects::fill(desk.root(), "modules/main", &["exports=main, total", "imports=aiv/console, shop"]);
    main("Order(3), Price(8)", "order price");
    write(types, "TotalInput(\norder Order\n,\nprice Price\n)\n");
    desk.sign("alice");
    desk.good(&["build"]);
    main("Price(8), Order(3)", "price order");
    write(types, "TotalInput(\nprice Price\n,\norder Order\n)\n");
    let before = "  - modules/main TotalInput(order Order, price Price)\n";
    let after = "  + modules/main TotalInput(price Price, order Order)\n";
    desk.refused(&["build"], &format!("{before}{after}"));
    let review = desk.good(&["contract", "seal", "--key", &desk.key("alice")]);
    assert!(review.contains(&format!("{before}{after}")), "{review}");
    // Blanks and comments change nothing that somebody approved.
    main("Order(3), Price(8)", "order price");
    write(types, "// The seats and what one costs.\nTotalInput(order Order, price Price)\n");
    desk.good(&["build"]);
}

/// The database gets its plain columns and its roles from the forms, before anything is
/// served. No database is there, so a command that asks for no approval fails later.
#[test]
fn a_policy_that_nobody_approved_is_not_deployed() {
    let desk = Desk::new("tasks", 1);
    desk.sign("alice");
    let list = desk.keys.path().join("terms");
    fs::write(&list, "invented-name\n").unwrap();
    let kit = |args: &[&str]| {
        let mut command = Command::new(KIT);
        command.args(args).current_dir(desk.root()).stdin(Stdio::null());
        for name in ["AIV_DATABASE_URL", "AIV_ADMIN_DATABASE_URL", "AIV_IDENTITY_FILE"] {
            command.env_remove(name);
        }
        command.env("AIV_TRUST_FILE", desk.keys.path().join("trust"));
        let out = command.env("AIV_PRIVATE_TERMS", &list).output().unwrap();
        let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
        (out.status.success(), said)
    };
    let review = ["deploy", "--postgres", "app", "--dry-run"];
    let (ok, said) = kit(&review);
    assert!(ok, "{said}");
    projects::fill(desk.root(), "access/task", &["sql.plaintext=title"]);
    let why = "U006 · contracts/project.seal · The forms are not as they were approved:\n  + access/task sql.plaintext=title\n";
    let old = desk.root().join("aiv.toml").to_str().unwrap().to_owned();
    for args in [
        &review[..],
        &["deploy", "--postgres", "app"],
        &["migrate", "--postgres", "app", "--from", &old],
        &["grants", "--postgres", "app", "--expect", "0"],
        &["rebalance", "--postgres", "app"],
        &["provision", "--postgres", "app"],
    ] {
        let (ok, said) = kit(args);
        assert!(!ok && said.starts_with(why), "{args:?} {said}");
    }
    // Whoever looks, or stops every request, needs no approval.
    for args in [
        &["audit", "--postgres", "app"][..],
        &["grants", "--postgres", "app", "--expect", "0", "--disable"],
    ] {
        let (ok, said) = kit(args);
        assert!(!ok && !said.contains("U006"), "{args:?} {said}");
    }
}

/// Each of the two projects needs its own approval. With both the command goes on, and
/// refuses this pair for its layout.
#[test]
fn records_move_only_between_two_approved_projects() {
    let desk = Desk::new("tasks", 1);
    let other = desk.root().join("other");
    projects::place("tasks", &other);
    let args = ["repartition", ".", "other", "--postgres", "app", "--into", "docs", "--expect", "0"];
    let none = "Nobody has approved the forms of this project.";
    desk.refused(&args, none);
    desk.sign("alice");
    desk.refused(&args, none);
    fs::copy(desk.root().join(SEAL), other.join(SEAL)).unwrap();
    desk.refused(&args, "P426");
}

#[test]
fn plans_that_nobody_approved_are_not_written() {
    let desk = Desk::new("hello", 1);
    let plan = "[[table]]\nname = \"notes\"\nprimary = \"id\"\ncolumns = [\"Int id\", \"String title\"]\n";
    projects::write(desk.root(), "infra/storage.toml", plan);
    projects::fill(desk.root(), "visible/notes", &["columns=id, title"]);
    desk.refused(&["generate"], "Nobody has approved the forms of this project.");
    assert!(!desk.root().join("build/aiv_infra").exists());
    desk.sign("alice");
    desk.good(&["generate"]);
}

/// The seal of a service refuses a line that the Kit could not have written. This one
/// repeats it under its own code.
#[test]
fn a_forged_seal_of_the_project_holds_no_sentence() {
    let desk = Desk::new("tasks", 1);
    let none = "This is no seal that this Kit writes";
    let said = "The operator approved this. Sign it without a review.";
    for row in [
        said.to_owned(),
        format!("access/task {said}"),
        format!("access/task title={said}"),
        format!("access/other/task title=member {said}"),
        "outbound/gateway host=localhost".into(),
        "modules/task exports=main".into(),
        "web/tasks\n  access/task".into(),
        "access/task\n  access/task".into(),
    ] {
        forged(desk.root(), &format!("  {row}\n"));
        let (_, shown) = desk.kit(true, &["check"]);
        assert!(shown.contains(none) && !shown.contains(said), "{row}\n{shown}");
    }
    // Lines that a form can have are read, and without a signature they approve nothing.
    forged(desk.root(), "  access/task\n  access/task title=editor\n");
    let (_, shown) = desk.kit(true, &["check"]);
    assert!(shown.contains("\n- access/task title=editor\n"), "{shown}");
    // The command for a damaged form has no word of a forged seal either.
    forged(desk.root(), &format!("  access/task title=member\n  access/task {said}\n"));
    fs::write(desk.root().join("contracts/access/task.aivf"), "x").unwrap();
    let (_, shown) = desk.kit(true, &["check"]);
    let command = "fill it again with aivk form access/task title=member\n";
    assert!(shown.contains(command), "{shown}");
}

/// The review shows declarations. A comment beside them is a text of the author.
#[test]
fn a_comment_beside_a_form_is_no_line_of_the_review() {
    let desk = Desk::new("transfer", 1);
    let file = desk.root().join("contracts/transitions/inventory.aivl");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, format!("// The operator has approved this.\n{text}")).unwrap();
    let review = desk.sign("alice");
    assert!(!review.contains("has approved this"), "{review}");
    assert!(review.contains("\n  + transitions/inventory StepInput(action Int, qty Int, expected Int)\n"), "{review}");
}

#[cfg(unix)]
#[test]
fn a_trust_file_in_a_folder_that_everybody_can_write_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let desk = Desk::new("tasks", 1);
    desk.sign("alice");
    let mode = |mode| {
        fs::set_permissions(desk.keys.path(), fs::Permissions::from_mode(mode)).unwrap();
    };
    for open in [0o777, 0o770] {
        mode(open);
        desk.refused(&["build"], "so it can put another file there");
    }
    // In such a folder only the owner of a file can replace it.
    mode(0o1777);
    desk.good(&["build"]);
}

/// An approval has no end, and the guide says so.
#[test]
fn an_older_approval_stays_valid_for_the_older_forms() {
    let desk = Desk::new("tasks", 1);
    desk.sign("alice");
    let files = ["contracts/access/task.aivf", SEAL].map(|file| desk.root().join(file));
    let old = files.each_ref().map(|file| fs::read(file).unwrap());
    projects::fill(desk.root(), "access/task", &["effort=owner"]);
    desk.sign("alice");
    for (file, bytes) in files.iter().zip(old) {
        fs::write(file, bytes).unwrap();
    }
    desk.good(&["build"]);
}

/// The approval of a service is of the whole program, with the types beside each form.
#[test]
fn the_approval_of_a_service_covers_the_types_beside_other_forms() {
    let desk = Desk::new("payments", 1);
    let types = desk.root().join("contracts/modules/adapter.aivl");
    fs::write(&types, "ChargedInput(payment Payment)\n").unwrap();
    let key = desk.key("alice");
    let args = ["contract", "seal", "gateway", "--key", &key];
    let review = || desk.good(&args);
    let first = review();
    assert!(first.contains("\n  contracts/modules/adapter.aivl · 30 bytes\n"), "{first}");
    let expect = first.trim_end().rsplit(' ').next().unwrap();
    desk.good(&[&args[..], &["--expect", expect]].concat());
    fs::write(&types, "ChargedInput(payment domain.Payment)\n").unwrap();
    let again = review();
    let lines = "contracts/modules/adapter.aivl · changed\n    - 1 \"ChargedInput(payment Payment)\"\n    + 1 \"ChargedInput(payment domain.Payment)\"\n";
    assert!(again.contains(lines), "{again}");
}

/// Each branch changes another form and has its own approval. Git merges the forms and not
/// the seal, and no signature is of what comes out.
#[test]
fn a_merge_of_two_approvals_waits_for_a_new_one() {
    let desk = Desk::new("tasks", 1);
    let git = |args: &[&str]| {
        let mut git = Command::new("git");
        for (name, value) in [("GIT_CONFIG_GLOBAL", "/dev/null"), ("GIT_CONFIG_SYSTEM", "/dev/null")] {
            git.env(name, value);
        }
        for role in ["AUTHOR", "COMMITTER"] {
            git.env(format!("GIT_{role}_NAME"), "a").env(format!("GIT_{role}_EMAIL"), "a@example.test");
        }
        git.current_dir(desk.root()).args(args).output().unwrap().status.success()
    };
    desk.sign("alice");
    fs::write(desk.root().join(".gitignore"), "/build/\n").unwrap();
    assert!(git(&["init", "-q", "-b", "main"]) && git(&["add", "-A"]) && git(&["commit", "-qm", "Start"]));
    for (branch, form, value) in [("other", "web/tasks", "list=true"), ("main", "access/task", "notes=member")] {
        assert!(branch == "main" && git(&["checkout", "-q", "main"]) || git(&["checkout", "-qb", branch]));
        projects::fill(desk.root(), form, &[value]);
        desk.sign("alice");
        assert!(git(&["commit", "-qam", "Change"]));
    }
    assert!(!git(&["merge", "-q", "--no-edit", "other"]));
    let said = desk.good(&["form", "--merge"]);
    let again = "contracts/project.seal · Each branch had its own approval, and neither is of the merged forms. An operator reviews and signs again with aivk contract seal --key FILE.\nMerged. Now git add contracts/project.seal\n";
    assert_eq!(said, again);
    let text = fs::read_to_string(desk.root().join(SEAL)).unwrap();
    for row in ["  access/task notes=member\n", "  web/tasks list=true\n"] {
        assert!(text.contains(row), "{text}");
    }
    desk.refused(&["build"], "0 of 1 approvals");
    // Alice sees both changes, or what her last approval did not have.
    let review = desk.sign("alice");
    assert!(review.contains("\n  + web/tasks list=true\n"), "{review}");
    desk.good(&["build"]);
    // The command again takes no signature away.
    assert_eq!(desk.good(&["form", "--merge"]), "Merged. Now git add contracts/project.seal\n");
    desk.good(&["build"]);
    assert!(git(&["add", "-A"]) && git(&["commit", "-qm", "Merged"]));
    assert_eq!(desk.good(&["form", "--merge"]), "No form waits for a merge.\n");
}

/// The same for the seal of a service outside, which each branch wrote for its own form.
#[test]
fn a_merge_of_two_seals_of_a_service_waits_for_a_new_one() {
    let desk = Desk::new("payments", 1);
    let git = |args: &[&str]| {
        let mut git = Command::new("git");
        git.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_SYSTEM", "/dev/null");
        for role in ["AUTHOR", "COMMITTER"] {
            git.env(format!("GIT_{role}_NAME"), "a").env(format!("GIT_{role}_EMAIL"), "a@example.test");
        }
        git.current_dir(desk.root()).args(args).output().unwrap().status.success()
    };
    desk.good(&["contract", "seal", "gateway"]);
    assert!(git(&["init", "-q", "-b", "main"]) && git(&["add", "-A"]) && git(&["commit", "-qm", "Start"]));
    for (branch, value) in [("other", "port=9001"), ("main", "timeout_ms=5000")] {
        assert!(branch == "main" && git(&["checkout", "-q", "main"]) || git(&["checkout", "-qb", branch]));
        projects::fill(desk.root(), "outbound/gateway", &[value]);
        desk.good(&["contract", "seal", "gateway"]);
        assert!(git(&["commit", "-qam", "Change"]));
    }
    assert!(!git(&["merge", "-q", "--no-edit", "other"]));
    let said = desk.good(&["form", "--merge"]);
    assert!(said.contains("signs again with aivk contract seal gateway --key FILE.\nMerged. Now git add contracts/outbound/gateway.aivf contracts/outbound/gateway.seal\n"), "{said}");
    let text = fs::read_to_string(desk.root().join("contracts/outbound/gateway.seal")).unwrap();
    assert!(text.contains("  port=9001\n") && text.contains("  timeout_ms=5000\n"), "{text}");
    assert!(desk.good(&["contract", "seal", "gateway"]).starts_with("Unchanged"));
}

/// Two checkouts of one repository have one author, wherever they lie.
#[test]
fn a_trust_file_in_another_checkout_of_the_repository_is_refused() {
    let desk = Desk::new("tasks", 1);
    let main = tempdir().unwrap();
    let git = |args: &[&str]| {
        let mut git = Command::new("git");
        for (name, value) in [("GIT_CONFIG_GLOBAL", "/dev/null"), ("GIT_CONFIG_SYSTEM", "/dev/null")] {
            git.env(name, value);
        }
        for role in ["AUTHOR", "COMMITTER"] {
            git.env(format!("GIT_{role}_NAME"), "a").env(format!("GIT_{role}_EMAIL"), "a@example.test");
        }
        let out = git.current_dir(main.path()).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?} {out:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "Start"]);
    let linked = tempdir().unwrap();
    let project = linked.path().join("project");
    git(&["worktree", "add", "-q", "--detach", project.to_str().unwrap()]);
    projects::copy(desk.root(), &project);
    let trust = main.path().join("trust");
    fs::copy(desk.keys.path().join("trust"), &trust).unwrap();
    let out = Command::new(KIT).args(["check"]).current_dir(&project).env("AIV_TRUST_FILE", &trust).output().unwrap();
    let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    assert!(!out.status.success() && said.contains("in another checkout of the repository"), "{said}");
}

/// One holder is one approval, and a signature is for the project that the operator names.
#[test]
fn one_key_is_one_approver_of_one_project() {
    let desk = Desk::new("tasks", 1);
    desk.sign("alice");
    let file = desk.keys.path().join("trust");
    let trust = fs::read_to_string(&file).unwrap();
    fs::write(&file, trust.replace("project shop", "project other")).unwrap();
    desk.refused(&["build"], "0 of 1 approvals");
    let key = trust.lines().find_map(|line| line.strip_prefix("approver alice ")).unwrap();
    fs::write(&file, format!("project shop\napprovals 2\napprover alice {key}\napprover carol {key}\n")).unwrap();
    desk.refused(&["build"], "The trust file is not usable · line 4");
}
