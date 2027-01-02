#![cfg(feature = "server")]
//! What keeps the forms and the types of several kinds of record together. Each case changes one
//! thing in the shop of the examples, and `aivk check` says what is wrong. No database runs.
mod projects;
use std::{fs, path::Path, process::Command};

fn check(root: &Path) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk")).arg("check").arg(root).output().unwrap();
    (out.status.success(), String::from_utf8([out.stdout, out.stderr].concat()).unwrap())
}

/// Change a source, with the text before and after, or fill a form.
enum Edit {
    Text(&'static str, &'static str, &'static str),
    Form(&'static str, &'static [&'static str]),
}
use Edit::{Form, Text};

#[track_caller]
fn refused(example: &str, edits: &[Edit], code: &str, says: &str) {
    let dir = projects::example(example);
    for edit in edits {
        match edit {
            Text(file, from, to) => projects::edit(dir.path(), &format!("src/{file}.aivl"), from, to),
            Form(form, values) => projects::fill(dir.path(), form, values),
        }
    }
    let (good, told) = check(dir.path());
    assert!(!good && told.starts_with(code) && told.contains(says), "wanted {code} {says}\n{told}");
}

#[test]
fn the_examples_are_right() {
    for (example, modules) in [("shop", 8), ("blog", 7), ("wiki", 6)] {
        let (good, told) = check(projects::example(example).path());
        assert!(good && told.starts_with(&format!("OK · {modules} modules")), "{told}");
    }
}

#[test]
fn a_deadline_belongs_to_one_state_and_one_optional_time() {
    let dir = projects::example("shop");
    let root = dir.path();
    projects::seats(root);
    let inspect = || {
        let out = Command::new(projects::KIT).args(["inspect", "--json"]).arg(root).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let timed = inspect();
    let kinds = timed["records"]["kinds"].as_array().unwrap();
    let seat = kinds.iter().find(|item| item["kind"] == "seat").unwrap();
    assert_eq!(seat["deadline"], serde_json::json!({"field":"state","from":"Held","ends":"ends","to":"Available"}));
    assert_eq!(timed["records"]["deadline_rules_sha256"].as_str().unwrap().len(), 64);
    assert_eq!(timed["required_storage_format"], 1);
    let form = "access/seat";
    let original = fs::read(root.join("contracts/access/seat.aivf")).unwrap();
    for malformed in ["state.Held,ends", "state.Held,ends,available", "state.Held,ends,Available,Confirmed"] {
        let out = Command::new(projects::KIT).args(["form", form, &format!("deadline.at={malformed}")])
            .current_dir(root).output().unwrap();
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("U003"), "{out:?}");
        assert_eq!(fs::read(root.join("contracts/access/seat.aivf")).unwrap(), original);
    }
    for (name, value, why) in [
        (form, "deadline.at=state.Held,ends,Held", "two different states"),
        (form, "deadline.at=state.Held,ends,Expired", "two different states"),
        (form, "deadline.at=note.Held,ends,Available", "two different states"),
        (form, "deadline.at=state.Held,note,Available", "Result(Int, Nil)"),
        (form, "ends=public", "same readers"),
        (form, "public.when=state.Available", "public.when"),
        (form, "about.whom=above", "about.whom=nobody"),
        (form, "ends.about=above", "about.whom=nobody"),
        (form, "share.by=editor", "share.by"),
        ("web/seats", "owned=1", "owned"),
    ] {
        let copy = projects::example(root.to_str().unwrap());
        projects::fill(copy.path(), name, &[value]);
        let (good, told) = check(copy.path());
        assert!(!good && told.starts_with("H014 · contracts/access/seat.aivf · deadline.at") && told.contains(why), "{value} · {told}");
    }
    projects::fill(root, form, &["deadline.at=none"]);
    let plain = inspect();
    assert!(plain["records"].get("deadline_rules_sha256").is_none());
    assert_ne!(timed["records"]["policy"], plain["records"]["policy"]);
    projects::edit(root, "src/seat.aivl", "not_held", "already_free");
    assert_eq!(inspect()["records"], plain["records"]);
    projects::fill(root, form, &["deadline.at=state.Held,ends,Available"]);
    assert_eq!(fs::read(root.join("contracts/access/seat.aivf")).unwrap(), original);
    assert_ne!(inspect()["records"]["policy"], timed["records"]["policy"]);
}

/// A key belongs to one kind, also where the record stands that names it.
#[test]
fn a_key_of_another_kind_does_not_compile() {
    refused("shop", &[Text("cart", "Line(product: input.product,", "Line(product: old.shop,")], "T001", "Expected product.Key and found shop.Key");
}

/// Change the shop once and check it.
#[track_caller]
fn each(cases: &[(Edit, &str)]) {
    for (edit, says) in cases {
        refused("shop", std::slice::from_ref(edit), "H014 · ", says);
    }
}

#[test]
fn a_form_of_access_says_where_a_record_lies_and_who_writes_it() {
    let access = |values| Form("access/product", values);
    each(&[
        (access(&["within.field=name"]), "within.field · name says in which record a Product lies, so its type is the key of another kind, as name cart.Key. There is cart, order, shop."),
        (access(&["write.by=owner"]), "write.by · A Product belongs to no person"),
        (access(&["share.by=owner"]), "share.by · Nobody owns a Product, so nobody could share one."),
        (access(&["cost=owner"]), "so nobody could ever read cost. Whoever owns the record above is an editor here. Give cost=editor"),
        (access(&["public.when=status.Published"]), "The record Product has no field status. It has cost, name, price, sale, shop."),
        (access(&["public.when=sale.Gone"]), "public.when · sale never says Gone. It says Selling, SoldOut."),
        (access(&["name.field=price"]), "name.field · price is no String, and a name is a text for people."),
        (Form("access/order", &["public.when=stage.Sent"]), "Give a field the reader public, or write public.when=none."),
    ]);
    // Whoever has the address of a blog has its name.
    let code = [
        Text("domain", "Blog(name String)", "Blog(name String, code String)"),
        Form("access/blog", &["code=member", "name.field=code"]),
    ];
    refused("blog", &code, "H014 · ", "Everybody reads a part of a Blog, and code is for a smaller circle. Give code=public.");
    // A page and its comments cannot lie in each other.
    let around = [
        Text("domain", "Blog(name String)", "Blog(name String, first post.Key)"),
        Form("access/blog", &["within.field=first", "write.by=editor", "share.by=none", "first=editor"]),
    ];
    refused("blog", &around, "H014 · ", "A record lies in at most 4 others, and never in itself.");
}

#[test]
fn a_form_of_an_address_names_its_kind_and_its_operations() {
    each(&[
        (Form("web/products", &["create=order.place"]), "create · order.place gives a Product, or a Result(Product, Nil) if it can refuse"),
        (Form("web/orders", &["create=order.nothing"]), "create · order exports no nothing."),
        (Form("web/orders", &["update=send order.place"]), "update · send · order.place changes the record Order, so it takes the one that is there"),
        (Text("domain", "Place(cart cart.Key)", "Place(cart cart.Key, now Int)"), "Place is what a person sends, and only the host says now."),
    ]);
    refused("shop", &[Form("web/shops", &["record=none"])], "U015 · ", "Name the record that it is about, as aivk form web/shops record=cart. There is cart, order, product, shop.");
    refused("shop", &[Form("web/shops", &["record=product"])], "U017 · ", "product has the address of web/products already. One kind has one.");
    // The name of a parameter says which record it is.
    refused("shop", &[
        Text("order", "place input Place cart Cart shop Shop", "place input Place basket Cart shop Shop"),
        Text("order", "map(cart.lines", "map(basket.lines"),
        Text("order", "Order(shop: cart.shop", "Order(shop: basket.shop"),
    ], "H014 · ", "order.place takes basket Cart, and nothing before it has a field basket cart.Key.");
}

/// What only a service with its people in a file has.
#[test]
fn the_forms_of_the_two_places_for_people_do_not_go_together() {
    for (form, values, says) in [
        ("access/product", &["sql.plaintext=name"][..], "has no columns for reports yet. Write none."),
        ("access/product", &["publish.field=sale", "publish.minimum=1"], "has no approvals yet. Write none, and public.when for a draft"),
        ("collections/lines", &["limit=8"], "has no lists that people edit item by item yet."),
        ("queue/order", &["on=stage", "deadline_seconds=60"], "has no queue yet."),
    ] {
        let dir = projects::example("shop");
        projects::command(dir.path(), &format!("aivk form {form} {}", values.join(" ")));
        let (good, told) = check(dir.path());
        assert!(!good && told.contains("U017 · ") && told.contains(says), "{says}\n{told}");
    }
}

/// Whom each record is about. No answer is right for every kind, and a wrong one never shows. So
/// nothing builds without one, and the Kit gives it only where nobody but the owner reads.
#[test]
fn somebody_says_whom_a_record_is_about() {
    let dir = projects::example("practice");
    let root = dir.path();
    let form = |values: &str| {
        let out = Command::new(projects::KIT).args(["form"]).args(values.split(' ')).current_dir(root).output().unwrap();
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    // Its pages have findings of their own, and its forms have none.
    let told = check(root).1;
    assert!(told.starts_with("Y0") && !told.contains("U0"), "{told}");
    // The word for no answer takes the line out, and then the Kit lists what this kind can say.
    let told = form("access/note about.whom=none");
    let question = "about.whom=? owner | nobody | itself | above | field
Whom is a record of the kind note about? It has client, text. When somebody is erased:
  about.whom=nobody · Nothing goes, and every field stays.
  about.whom=itself · The record goes whole when the person for whom it stands is erased, and nothing stays.
  about.whom=above · The record goes whole when the owner of the practice around it is erased, and nothing stays.
  about.whom=client · The record goes whole when the person for whom its client stands is erased, and nothing stays.
  about.whom=nobody FIELD.about=ANSWER · That field goes, and the others stay. Its type is Result(T, Nil), which no field has here.
";
    assert_eq!(told, format!("access/note · 10 of 11 filled · left: about.whom\n{question}"));
    let (good, told) = check(root);
    assert!(!good && told.starts_with("U001 · contracts/access/note.aivf · about.whom · Still open. When somebody is erased, what goes and what stays? aivk form access/note about.whom lists"), "{told}");
    let (line, answers) = question.split_once('\n').unwrap();
    let (asked, listed) = (form("access/note about.whom"), form("access/note"));
    assert!(asked.contains(answers) && listed.contains(&format!("\n{line}\n")) && listed.contains(answers), "{asked}\n{listed}");
    assert!(form("access/note about.whom=client").ends_with("filled.\nnote: goes whole when the person for whom its client stands is erased\n"));

    // A field that says what the record says has no line, so there is one spelling.
    projects::fill(root, "access/bill", &["total.about=nobody", "address.about=nobody"]);
    let listed = projects::listing(root, "access/bill");
    assert!(listed.contains("\nabout.whom=nobody\n") && !listed.contains("total.about") && !listed.contains("address.about"), "{listed}");
    let bill = form("access/bill");
    for line in ["bill.address: stays, whoever is erased", "bill.phone: goes when its owner is erased", "bill.remark: goes when the owner of the practice around it is erased"] {
        assert!(bill.contains(&format!("\n{line}\n")), "{line}\n{bill}");
    }

    // Nobody else reads a cart, so the Kit says it. When others read it, somebody has to say it.
    let dir = projects::example("shop");
    let root = dir.path();
    let form = |values: &[&str]| {
        let out = Command::new(projects::KIT).args(["form", "access/cart"]).args(values).current_dir(root).output().unwrap();
        String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
    };
    let told = form(&["about.whom=none"]);
    assert!(told.ends_with("access/cart · about.whom=owner, because nobody but the owner reads such a record.\ncart: goes whole when its owner is erased\n"), "{told}");
    assert!(form(&["about.whom=nobody"]).contains("cart.lines: stays, whoever is erased"));
    assert!(!form(&["lines=editor"]).contains("left:"), "somebody has answered");
    form(&["lines=owner", "about.whom=owner"]);
    assert!(form(&["lines=editor"]).contains("left: about.whom"));
    assert!(check(root).1.starts_with("U001 · contracts/access/cart.aivf · about.whom"));
    assert!(!form(&["lines=owner"]).contains("left:") && check(root).0);
    assert!(!form(&["lines=editor", "about.whom=owner"]).contains("left:") && check(root).0);
}

#[test]
fn a_form_has_only_answers_that_an_erasure_can_follow() {
    let form = |form, values| refused_in(form, values);
    // A field that can go alone has room for nothing, and the Kit names the change.
    form("access/bill", (&["total.about=owner"], "U045 · ", "total can go while the record stays, and its type has no room for that. In src/domain.aivl write total Result(Int, Nil), with Ok(..) around each value."));
    form("access/opinion", (&["about.whom=owner"], "U046 · ", "about.whom · Nobody owns a record of the kind opinion"));
    form("access/practice", (&["about.whom=above"], "U046 · ", "about.whom · A record of the kind practice lies in no other one."));
    form("access/bill", (&["phone.about=practice"], "U046 · ", "phone.about · The field practice names a record of the kind practice, and that stands for no person. If it does, say so there first: aivk form access/practice about.whom=itself"));
    form("access/bill", (&["phone.about=total"], "U046 · ", "phone.about · The field total holds no key of another record."));
    form("access/bill", (&["client.about=owner"], "U046 · ", "client.about · client says where the record lies or whom other fields are about"));
    // Without a person behind the client, nobody says whom the notes are about.
    form("access/client", (&["about.whom=nobody"], "U046 · contracts/access/bill.aivf · address.about", "stands for no person"));
    // A record goes whole or stays, and only one that stays has fields that go.
    let dir = projects::example("practice");
    let out = Command::new(projects::KIT).args(["form", "access/diary", "text.about=nobody"]).current_dir(dir.path()).output().unwrap();
    let told = String::from_utf8(out.stderr).unwrap();
    assert!(told.starts_with("U018 · contracts/access/diary.aivf · text.about · The record goes with somebody, and then nothing of it stays."), "{told}");
    // The people of this service stand in a file, so the Kit takes such a line out again. If a branch
    // brings one along, a check names the command.
    let dir = projects::example("tasks");
    let (form, web) = (dir.path().join("contracts/access/task.aivf"), dir.path().join("contracts/web/tasks.aivf"));
    let before = [&form, &web].map(|file| fs::read(file).unwrap());
    projects::fill(dir.path(), "access/task", &["about.whom=owner"]);
    assert_eq!(fs::read(&form).unwrap(), before[0]);
    projects::fill(dir.path(), "web/tasks", &["list=true", "owned=2"]);
    assert!(check(dir.path()).0 && projects::listing(dir.path(), "access/task").contains("about.whom=owner"));
    fs::write(&web, &before[1]).unwrap();
    let (good, told) = check(dir.path());
    assert!(!good && told.starts_with("U017 · contracts/access/task.aivf · about.whom · The people of this service stand in a file, and it erases nobody."), "{told}");
    projects::command(dir.path(), told.trim_end().split_once("Take the line out: ").unwrap().1);
    assert!(check(dir.path()).0 && fs::read(&form).unwrap() == before[0]);
}

#[track_caller]
fn refused_in(form: &'static str, (values, code, says): (&'static [&'static str], &str, &str)) {
    refused("practice", &[Form(form, values)], code, says);
}
