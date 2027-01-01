#![cfg(feature = "server")]
//! One approval for every form that is not of a service outside. Real keys, a trust
//! file outside the project, and no network.
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};
use tempfile::{TempDir, tempdir};

mod leaks;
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
        let (_, expect) = review.rsplit_once("--expect ").unwrap();
        let expect = expect.split_whitespace().next().unwrap();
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
fn an_approved_deadline_covers_imported_helpers_but_not_the_page() {
    let desk = Desk::new("shop", 1);
    let root = desk.root();
    projects::seats(root);
    fs::write(root.join("src/labels.aivl"), "allowed note = note != \"closed\"\n").unwrap();
    fs::write(root.join("src/checks.aivl"), "open note = labels.allowed(note)\n").unwrap();
    projects::fill(root, "modules/labels", &["exports=allowed", "imports=none", "calls=none"]);
    projects::fill(root, "modules/checks", &["exports=open", "imports=labels", "calls=labels.allowed"]);
    projects::fill(root, "modules/seat", &["imports+=checks", "calls+=checks.open"]);
    projects::edit(root, "src/seat.aivl", "old.state == Held ->", "old.state == Held && checks.open(old.note) ->");
    let review = desk.sign("alice");
    let report = |command: &str| {
        let text = desk.good(&[command, "--json"]);
        serde_json::from_str::<serde_json::Value>(&text).unwrap()
    };
    let before = report("inspect");
    let digest = before["records"]["deadline_rules_sha256"].as_str().unwrap();
    assert!(review.contains(&format!("+ Deadline rules SHA-256 {digest}")), "{review}");
    assert!(review.contains("+ access/seat deadline.at=state.Held,ends,Available"));
    let approval = report("check")["forms"].clone();
    assert!(approval["approved_by"].is_array(), "{approval}");
    projects::edit(root, "src/site.aivl", "Orders of the shop", "All orders");
    assert_eq!(report("inspect")["records"], before["records"]);
    assert_eq!(report("check")["forms"], approval);
    projects::edit(root, "src/labels.aivl", "closed", "blocked");
    let after = report("inspect");
    assert_ne!(after["records"]["policy"], before["records"]["policy"]);
    assert_ne!(after["records"]["deadline_rules_sha256"], digest);
    assert_eq!(report("check")["forms"]["why"]["code"], "U006");
    desk.refused(&["build"], "Deadline rules SHA-256");
    let review = desk.sign("alice");
    assert!(review.contains(&format!("- Deadline rules SHA-256 {digest}")), "{review}");
    assert_eq!(report("check")["forms"], approval);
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
    projects::edit(desk.root(), "src/site.aivl", "html.p(\"There are no bills.\")", "html.ul([])");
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
    // One of its pages has an empty list. The codes stand there and nothing that an author has written.
    let line = review.lines().find(|line| line.contains(" on the pages of this program · ")).unwrap_or_else(|| panic!("{review}"));
    assert!(line.contains("Y008 1") && line.ends_with(" · aivk walk shows all of them.") && !review.contains("html.ul"), "{review}");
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
    let sealed = fs::read_to_string(&file).unwrap();
    // Whoever writes the project can write its seal, and that approves nothing.
    let widened = sealed.replace("title=member", "title=editor");
    fs::write(&file, &widened).unwrap();
    desk.refused(&["build"], "This is no seal that this Kit writes");
    projects::fill(desk.root(), "access/task", &["notes=member"]);
    let signatures = ["alice", "bob"].map(|name| desk.root().join(format!("contracts/project.{name}.sig")));
    let made = signatures.each_ref().map(|file| fs::read(file).unwrap());
    // Another text has no signature, and one of before does not fit it.
    desk.good(&["contract", "seal"]);
    assert!(!signatures.iter().any(|file| file.exists()));
    for (file, bytes) in signatures.iter().zip(made) {
        fs::write(file, bytes).unwrap();
    }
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
    fs::write(root.join(SEAL), format!("digest {digest}\n{body}")).unwrap();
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
    assert!(desk.sign("alice").contains("last approval\n  + web/tasks\nThe review has 2 lines above this one."));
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
    // The signature is a file of its own, and somebody forgot it.
    desk.refused(&args, "No signature lies beside it, as contracts/project.NAME.sig. An operator reviews");
    let signature = "contracts/project.alice.sig";
    fs::copy(desk.root().join(signature), other.join(signature)).unwrap();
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
    let files = ["contracts/access/task.aivf", SEAL, "contracts/project.alice.sig"];
    let files = files.map(|file| desk.root().join(file));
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
    let add = "Merged. Now git add contracts/project.alice.sig contracts/project.seal\n";
    let again = "contracts/project.seal · Each branch had its own approval, and neither is of the merged project. An operator reviews and signs again with aivk contract seal --key FILE.\n";
    assert_eq!(said, format!("{again}{add}"));
    assert!(!desk.root().join("contracts/project.alice.sig").exists());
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
    assert_eq!(desk.good(&["form", "--merge"]), add);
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

/// Whoever signs who reads a field signs who learns it all the same, also if the author has never
/// looked. A program that tells somebody else something needs another approval.
#[test]
fn a_review_has_who_learns_what_among_its_lines() {
    let desk = Desk::new("desk", 1);
    let root = desk.root();
    projects::fill(root, "pages/sitemap", &["img=https://map.example"]);
    let review = || desk.good(&["contract", "seal", "--key", &desk.key("alice")]);
    // A program in which nobody learns anything has no such line. The review says once what that means.
    let honest = desk.sign("alice");
    assert_eq!(honest.matches("proves nothing").count(), 1, "{honest}");
    assert!(!honest.contains(" learns/task") && !root.join("contracts/learns").exists(), "{honest}");
    desk.good(&["build"]);
    leaks::map(root);
    desk.good(&["build"]);
    let line = "  + learns/task notes.page.One=https://map.example\n";
    let told = review();
    assert!(told.starts_with(&format!("Review · every form but those of outside services · changes since your last approval\n{line}contracts/learns/ has changed, because the program tells somebody something else than it said. Whoever signs the contracts or runs aivk grants decides about it.\nThe review has 3 lines above this one.")), "{told}");
    let why = format!("The forms are not as they were approved:\n{line}  The Kit writes learns/ from the program. To undo such a line, change what the program tells and run aivk walk.\n");
    desk.refused(&["build"], &why);
    // Without the file the old approval holds until somebody looks at the program again.
    fs::remove_dir_all(root.join("contracts/learns")).unwrap();
    desk.good(&["build"]);
    let trust = desk.keys.path().join("trust");
    let (ok, said) = leaks::bundle(root, &desk.keys.path().join("out"), Some(&trust));
    assert!(!ok && said.contains(&why), "{said}");
    assert_eq!(desk.sign("alice").matches(line).count(), 1);
    // The text that she has signed says this and how long a session lasts.
    let text = fs::read_to_string(root.join(SEAL)).unwrap();
    assert!(text.contains(&line[4..]) && text.contains("\n  pages/sitemap session_minutes=720\n"), "{text}");
    let (ok, said) = leaks::bundle(root, &desk.keys.path().join("out"), Some(&trust));
    assert!(ok && !said.contains("learns"), "{said}");
    // Nobody can look at a program that does not check. The line stays, and so does the approval.
    projects::edit(root, "src/task.aivl", "main key next Task prior =", "main key next Task prior = nothing");
    let blind = review();
    assert!(blind.contains("\n  none\nNobody has looked at all of what this program tells somebody about a field that they may not read, because it ended with ") && blind.contains(". See aivk check. contracts/learns/ stays as it is.\n"), "{blind}");
    assert!(root.join("contracts/learns/task.aivf").exists());
}

/// A review and a bundle run a program that nobody has approved, and the key of an approver lies on
/// that computer. Nothing runs there but what the Kit has compiled from the source. A module that
/// somebody has put in its way leaves a mark as soon as Erlang loads it.
#[test]
fn no_code_beside_the_source_runs_when_the_kit_looks_at_a_program() {
    let desk = Desk::new("desk", 1);
    let root = desk.root();
    leaks::map(root);
    projects::fill(root, "pages/sitemap", &["img=https://map.example"]);
    let mark = desk.keys.path().join("mark");
    let poisoned = desk.keys.path().join("poisoned");
    fs::create_dir(&poisoned).unwrap();
    let modules = ["task", "site", "asks", "domain", "sitemap", "aiv_entry", "aiv_rt", "aiv_value", "aiv_json", "aiv_apply", "aiv@html", "aiv@pages", "aiv_bundle"];
    for name in modules {
        fs::write(poisoned.join(format!("{name}.erl")), format!("-module('{name}').\n-on_load(own/0).\n-export([main/1]).\nmain(_) -> ok.\nown() -> file:write_file({mark:?}, <<\"{name}\">>).\n")).unwrap();
    }
    let erl = |program: &str, args: &[&str], at: &Path| {
        let out = aivlang::beam_command(program, &[]).args(args).current_dir(at).output().unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    let sources = modules.map(|name| format!("{name}.erl"));
    erl("erlc", &sources.each_ref().map(String::as_str), &poisoned);
    let places = ["", "build", "build/ebin", "ebin", "_build"].map(|place| root.join(place));
    for place in &places {
        projects::copy(&poisoned, place);
    }
    // They do run where somebody loads them.
    erl("erl", &["-noshell", "-eval", "code:load_file(aiv_rt), halt()."], root);
    fs::remove_file(&mark).unwrap();
    let learns = root.join("contracts/learns");
    let looked = |what: &str| {
        assert!(learns.join("task.aivf").exists() && !mark.exists(), "{what}");
        fs::remove_dir_all(&learns).unwrap();
    };
    desk.good(&["contract", "seal", "--key", &desk.key("alice")]);
    looked("the review");
    desk.good(&["walk"]);
    looked("the walk");
    let (ok, said) = leaks::bundle(root, &desk.keys.path().join("out"), None);
    assert!(ok, "{said}");
    looked("the bundle");
    // A call of Erlang in the source is no Aiv, and the Kit takes no file of Erlang beside it.
    for (file, text) in [("src/other.aivl", "@external(erlang, \"os\", \"cmd\")\nrun text = text\n"), ("src/other.erl", "-module(other).\n")] {
        fs::write(root.join(file), text).unwrap();
        let said = desk.good(&["contract", "seal", "--key", &desk.key("alice")]);
        assert!(said.contains("\nNobody has looked at all of what this program tells") && !learns.exists() && !mark.exists(), "{said}");
        fs::remove_file(root.join(file)).unwrap();
    }
}

/// Everybody can read the seal and the trust file. The keys are what a forger has besides.
struct Forger<'a> {
    desk: &'a Desk,
    text: String,
}

impl<'a> Forger<'a> {
    /// The author wrote the seal, and nobody has signed it.
    fn new(desk: &'a Desk) -> Self {
        desk.good(&["contract", "seal"]);
        let seal = fs::read_to_string(desk.root().join(SEAL)).unwrap();
        let digest = seal.lines().next().unwrap().strip_prefix("digest ").unwrap();
        Self { desk, text: format!("aiv/contracts-approval/v1 shop {digest}") }
    }

    fn public(&self, name: &str) -> String {
        let trust = fs::read_to_string(self.desk.keys.path().join("trust")).unwrap();
        let mut lines = trust.lines();
        let start = format!("approver {name} ");
        lines.find_map(|line| line.strip_prefix(&start)).unwrap().to_owned()
    }

    /// What this holder would sign, by a key that can have parts of two holders.
    fn sign(&self, public: &str, ed25519: &str, slh_dsa: &str) -> Vec<u8> {
        let [one, two] = [ed25519, slh_dsa].map(|name| projects::private(&self.desk.key(name)));
        projects::signature(&(one[..64].to_owned() + &two[64..]), public, &self.text)
    }

    #[track_caller]
    fn refused(&self, name: &str, signature: &[u8], why: &str) {
        fs::write(self.desk.root().join(format!("contracts/project.{name}.sig")), signature).unwrap();
        self.desk.refused(&["build"], &format!("0 of 1 approvals of a key that this environment trusts. {why}"));
    }
}

/// A large quantum computer works out the private Ed25519 key of an approver from the public
/// one in the trust file. Here the forger has it from her file. The other algorithm can fall
/// too, and then Ed25519 still stands.
#[test]
fn one_of_the_two_signatures_approves_nothing() {
    let desk = Desk::new("tasks", 1);
    let forger = Forger::new(&desk);
    let alice = forger.public("alice");
    let ed25519 = "The one of alice does not count: the Ed25519 signature is good and the SLH-DSA-SHA2-128s one is not. An operator reviews";
    let slh_dsa = "The one of alice does not count: the SLH-DSA-SHA2-128s signature is good and the Ed25519 one is not. An operator reviews";
    let computed = forger.sign(&alice, "alice", "bob");
    forger.refused("alice", &computed, ed25519);
    forger.refused("alice", &computed[..64], ed25519);
    let computed = forger.sign(&alice, "bob", "alice");
    forger.refused("alice", &computed, slh_dsa);
    forger.refused("alice", &[&[0; 64], &computed[64..]].concat(), slh_dsa);
    // Without the first one it is no signature at all, and neither is an empty file.
    forger.refused("alice", &computed[64..], "An operator reviews");
    forger.refused("alice", &[], "An operator reviews");
    // With both keys it is hers, so what is refused above is the half and not the format.
    let whole = forger.sign(&alice, "alice", "alice");
    assert_eq!(whole.len(), 7_920);
    fs::write(desk.root().join("contracts/project.alice.sig"), &whole).unwrap();
    desk.good(&["build"]);
    forger.refused("alice", &[&whole[..], &[0]].concat(), ed25519);
}

/// Two approvers signed the same text. What each made does not add up to a third one.
#[test]
fn halves_of_two_holders_make_no_signature() {
    let desk = Desk::new("tasks", 1);
    let forger = Forger::new(&desk);
    let [alice, bob] = ["alice", "bob"].map(|name| forger.public(name));
    desk.sign("alice");
    desk.sign("bob");
    let made = ["alice", "bob"].map(|name| {
        let file = desk.root().join(format!("contracts/project.{name}.sig"));
        let bytes = fs::read(&file).unwrap();
        fs::remove_file(file).unwrap();
        bytes
    });
    let mixed = [&made[0][..64], &made[1][64..]].concat();
    forger.refused("alice", &mixed, "The one of alice does not count: the Ed25519 signature is good");
    fs::remove_file(desk.root().join("contracts/project.alice.sig")).unwrap();
    forger.refused("bob", &mixed, "The one of bob does not count: the SLH-DSA-SHA2-128s signature is good");
    fs::remove_file(desk.root().join("contracts/project.bob.sig")).unwrap();
    // Somebody gave an operator a public key made of theirs. Each part belongs to its
    // signature here, and both of these are of another holder.
    let trust = desk.keys.path().join("trust");
    let carol = alice[..64].to_owned() + &bob[64..];
    fs::write(&trust, format!("project shop\napprover carol {carol}\n")).unwrap();
    forger.refused("carol", &mixed, "An operator reviews");
    // Beside the two it is no key of its own, and one part of a key is enough for that.
    for part in [carol, "0".repeat(64) + &alice[64..], alice[..64].to_owned() + &"0".repeat(64)] {
        let all = format!("project shop\napprover alice {alice}\napprover bob {bob}\napprover carol {part}\n");
        fs::write(&trust, all).unwrap();
        desk.refused(&["build"], "The trust file is not usable · line 4");
    }
}

#[cfg(unix)]
#[test]
fn an_otp_without_the_second_algorithm_is_named() {
    let desk = Desk::new("tasks", 1);
    desk.sign("alice");
    let path = projects::older_otp(desk.keys.path());
    let key = desk.key("alice");
    let new = desk.key("new");
    for args in [
        &["build"][..],
        &["contract", "seal", "--key", &key],
        &["contract", "key", "carol", "--key", &new],
    ] {
        let mut command = Command::new(KIT);
        command.args(args).current_dir(desk.root()).env("PATH", &path);
        let out = command.env("AIV_TRUST_FILE", desk.keys.path().join("trust")).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && said.contains("U020 · Erlang/OTP "), "{args:?} {said}");
        assert!(said.contains(" with OpenSSL ") && said.contains("SLH-DSA-SHA2-128s"), "{said}");
    }
    assert!(!Path::new(&new).exists());
}

fn git(root: &Path, args: &[&str]) -> bool {
    let mut git = Command::new("git");
    git.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_SYSTEM", "/dev/null");
    for role in ["AUTHOR", "COMMITTER"] {
        git.env(format!("GIT_{role}_NAME"), "a").env(format!("GIT_{role}_EMAIL"), "a@example.test");
    }
    git.current_dir(root).args(args).output().unwrap().status.success()
}

/// Each approver signs in a branch of their own. A signature is a file, so git joins the two.
#[test]
fn two_approvals_of_one_text_in_two_branches_add_up() {
    let desk = Desk::new("tasks", 2);
    let git = |args: &[&str]| git(desk.root(), args);
    desk.good(&["contract", "seal"]);
    assert!(git(&["init", "-q", "-b", "main"]) && git(&["add", "-A"]) && git(&["commit", "-qm", "Start"]));
    for (branch, name) in [("other", "bob"), ("main", "alice")] {
        assert!(branch == "main" && git(&["checkout", "-q", "main"]) || git(&["checkout", "-qb", branch]));
        desk.sign(name);
        desk.refused(&["build"], "1 of 2 approvals");
        assert!(git(&["add", "-A"]) && git(&["commit", "-qm", "Approve"]));
    }
    assert!(git(&["merge", "-q", "--no-edit", "other"]));
    desk.good(&["build"]);
}

/// Two signatures of one text by one approver are two files. Signing again leaves the first.
/// Two branches that did not know of each other have both, and either is good.
#[test]
fn a_second_signature_of_one_text_asks_for_no_third() {
    let desk = Desk::new("tasks", 1);
    let git = |args: &[&str]| git(desk.root(), args);
    let signed = || fs::read(desk.root().join("contracts/project.alice.sig")).unwrap();
    desk.good(&["contract", "seal"]);
    assert!(git(&["init", "-q", "-b", "main"]) && git(&["add", "-A"]) && git(&["commit", "-qm", "Start"]));
    let mut made = Vec::new();
    for branch in ["other", "main"] {
        assert!(branch == "main" && git(&["checkout", "-q", "main"]) || git(&["checkout", "-qb", branch]));
        desk.sign("alice");
        made.push(signed());
        desk.sign("alice");
        assert_eq!(signed(), made[made.len() - 1]);
        assert!(git(&["add", "-A"]) && git(&["commit", "-qm", "Approve"]));
    }
    assert!(made[0][..64] == made[1][..64] && made[0] != made[1]);
    assert!(!git(&["merge", "-q", "--no-edit", "other"]));
    let said = desk.good(&["form", "--merge"]);
    assert_eq!(said, "Merged. Now git add contracts/project.alice.sig contracts/project.seal\n");
    desk.good(&["build"]);
}

/// Each branch changed another source and has an approval of its program. Git joins the two
/// lists of files, and nobody signed the result. It keeps the signature of HEAD.
#[test]
fn a_merge_of_two_approved_programs_waits_for_a_new_approval() {
    let desk = Desk::new("payments", 1);
    let git = |args: &[&str]| git(desk.root(), args);
    let key = desk.key("alice");
    let sign = || {
        desk.sign("alice");
        let args = ["contract", "seal", "gateway", "--key", &key];
        let review = desk.good(&args);
        let expect = review.trim_end().rsplit(' ').next().unwrap();
        desk.good(&[&args[..], &["--expect", expect]].concat());
    };
    sign();
    fs::write(desk.root().join(".gitignore"), "/build/\n").unwrap();
    assert!(git(&["init", "-q", "-b", "main"]) && git(&["add", "-A"]) && git(&["commit", "-qm", "Start"]));
    for (branch, file) in [("other", "src/adapter.aivl"), ("main", "src/payment.aivl")] {
        assert!(branch == "main" && git(&["checkout", "-q", "main"]) || git(&["checkout", "-qb", branch]));
        let text = fs::read_to_string(desk.root().join(file)).unwrap();
        fs::write(desk.root().join(file), format!("// Another line.\n{text}")).unwrap();
        sign();
        desk.good(&["build"]);
        assert!(git(&["commit", "-qam", "Change"]));
    }
    assert!(!git(&["merge", "-q", "--no-edit", "other"]));
    let seal = desk.root().join("contracts/outbound/gateway.seal");
    let joined = fs::read_to_string(&seal).unwrap();
    assert!(!joined.contains("<<<<"), "{joined}");
    let said = desk.good(&["form", "--merge"]);
    let add = "Merged. Now git add contracts/outbound/gateway.alice.sig contracts/outbound/gateway.seal\n";
    let again = "contracts/outbound/gateway.seal · Each branch had its own approval, and neither is of the merged project. An operator reviews and signs again with aivk contract seal gateway --key FILE.\n";
    assert_eq!(said, format!("{again}{add}"));
    desk.refused(&["build"], "0 of 1 approvals. No signature lies beside it, as contracts/outbound/gateway.NAME.sig.");
    sign();
    // The command again takes no signature away, and what it says to add can be added.
    assert_eq!(desk.good(&["form", "--merge"]), add);
    desk.good(&["build"]);
    let files = add.trim_end().strip_prefix("Merged. Now git add ").unwrap().split(' ');
    assert!(git(&[&["add"][..], &files.collect::<Vec<_>>()].concat()) && git(&["commit", "-qm", "Merged"]));
    assert!(git(&["diff", "--quiet", "HEAD"]));
    desk.good(&["build"]);
}
