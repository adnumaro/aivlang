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
