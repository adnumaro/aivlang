//! What everybody sees follows the active forms, also if a command of the operator has worked the records
//! out with other ones, or if nobody knows any more which ones they follow. A visitor never sees a hidden
//! draft itself, so these tests also ask for the comment on it.
use super::kinds::Site;
use crate::projects;
use serde_json::json;
use std::{fs, path::PathBuf};

/// A blog with a draft and a comment on it. `when` says who sees a post.
fn blog(when: &str) -> (Site, PathBuf, String, String) {
    let site = Site::new("blog", json!({"name":"Notes"}), &[], |root| projects::fill(root, "access/post", &[when]));
    let root = site.app.project().to_owned();
    let value = json!({"blog":"main","slug":"one","title":"First","body":"Hello","status":"Draft"});
    let post = site.done("editor", "POST", "/posts", json!({"id":"one","value":value}));
    let said = site.done("member", "POST", "/comments", json!({"id":"say","value":{"post":post,"text":"Early"}}));
    (site, root, post, said)
}

/// What a visitor sees: the post and the comment on it.
fn sees(site: &Site, post: &str, said: &str) -> [bool; 2] {
    [format!("/posts/{post}"), format!("/comments/{said}")].map(|path| site.read("", &path).is_some())
}

/// `aivk migrate --about` works the records out with the forms of its project, which nobody has activated
/// yet. The operator can then activate other ones.
#[test]
fn forms_that_only_migrate_about_has_seen_open_nothing() {
    let (mut site, root, post, said) = blog("public.when=status.Published");
    assert_eq!(sees(&site, &post, &said), [false, false]);
    projects::fill(&root, "access/post", &["public.when=none", "about.whom=above"]);
    site.app.ok(site.app.kit("migrate").arg("--about"), None);
    // The rule that was active before.
    projects::fill(&root, "access/post", &["public.when=status.Published"]);
    site.app.activate(2);
    site.host = site.app.serve();
    assert_eq!(sees(&site, &post, &said), [false, false]);
    site.app.ok(site.app.kit("audit").args(["--json", "--deep", "--active"]), None);
}

/// A kind that `--leave` gave up comes back with a stricter rule. Its records are there again, and nothing
/// in the database says any more which forms they follow.
#[test]
fn a_kind_that_comes_back_follows_its_new_rule() {
    let (mut site, root, post, said) = blog("public.when=none");
    assert_eq!(sees(&site, &post, &said), [true, true]);
    let form = root.join("contracts/access/post.aivf");
    let loose = fs::read(&form).unwrap();
    projects::fill(&root, "access/post", &["public.when=status.Published"]);
    let strict = fs::read(&form).unwrap();
    fs::write(&form, loose).unwrap();
    // Another type for the posts, which the records that are there do not have.
    let wider = [
        ("domain", "status Status)", "status Status, size Int)"),
        ("asks", "body String, status Status) | Edit", "body String, status Status, size Int) | Edit"),
        ("site", "body: _, status: Draft)", "body: _, status: Draft, size: 1)"),
        ("site", "writing _ slug title body _ =", "writing _ slug title body _ _ ="),
    ];
    for (file, from, to) in wider {
        projects::edit(&root, &format!("src/{file}.aivl"), from, to);
    }
    projects::fill(&root, "access/post", &["size=public"]);
    site.app.ok(site.app.kit("grants").args(["--expect", "1", "--leave", "post"]), None);
    for (file, from, to) in wider {
        projects::edit(&root, &format!("src/{file}.aivl"), to, from);
    }
    fs::write(&form, strict).unwrap();
    // The operator hears first what nobody sees any more.
    let (ok, out, err) = site.app.told(&mut site.app.kit("grants"), None);
    assert!(ok, "{err}");
    for kind in ["post", "comment"] {
        assert!(out.contains(&format!("1 record of the kind {kind} is no longer visible to everybody.")), "{out}");
    }
    site.app.activate(2);
    site.host = site.app.serve();
    assert_eq!(sees(&site, &post, &said), [false, false]);
    site.app.ok(site.app.kit("audit").args(["--json", "--deep", "--active"]), None);
}
