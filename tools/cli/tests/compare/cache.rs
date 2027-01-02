use super::{Command, Output, Path, Value, chromium, fs, plain, projects};
use std::os::unix::fs::MetadataExt;

fn check(root: &Path, cache: &Path, browser: &Path, args: &[&str]) -> Output {
    Command::new(projects::KIT)
        .arg("check")
        .arg(root)
        .args(args)
        .env("XDG_CACHE_HOME", cache)
        .env("AIV_CHROMIUM", browser)
        .output()
        .unwrap()
}

fn judged(out: Output) -> Value {
    assert!(out.status.success(), "{out:?}");
    let mut report: Value = serde_json::from_slice(&out.stdout).unwrap();
    report["judged"].take()
}

// A write replaces the file, even if its contents did not change.
fn saved(cache: &Path) -> Vec<u64> {
    let mut files: Vec<_> = fs::read_dir(cache.join("aivk"))
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().ino())
        .collect();
    files.sort_unstable();
    files
}

#[test]
fn styled_checks_reuse_the_judgment_without_chromium() {
    let dir = plain();
    let cache = dir.path();
    let root = cache.join("site");
    let run = |args: &[&str]| check(&root, cache, &cache.join("missing"), args);
    let first = judged(run(&["--json"]));
    assert!(
        first["browser"]["reason"]
            .as_str()
            .unwrap()
            .contains("AIV_CHROMIUM")
    );
    let files = saved(cache);
    assert_eq!(files.len(), 1);
    let skipped = judged(run(&["--no-browser", "--json"]));
    assert!(skipped.get("browser").is_none());
    assert_eq!(skipped["pages"], first["pages"]);
    assert_eq!(judged(run(&["--json"])), first);
    assert_eq!(saved(cache), files);
    let conflict = run(&["--browser", "--no-browser"]);
    assert!(!conflict.status.success());
    let said = String::from_utf8_lossy(&conflict.stderr);
    assert!(
        said.contains("--browser") && said.contains("--no-browser"),
        "{said}"
    );
}

#[test]
fn service_css_keeps_the_exclusion_on_a_cache_hit() {
    let dir = projects::example("desk");
    let root = dir.path();
    let cache = tempfile::tempdir().unwrap();
    projects::write(root, "static/site.css", "body { margin: 0 }");
    let run = || {
        judged(check(
            root,
            cache.path(),
            &root.join("missing"),
            &["--json"],
        ))
    };
    let first = run();
    assert!(first["walked"].as_u64().unwrap() > 0);
    assert_eq!(first["browser"]["walked_excluded"], first["walked"]);
    assert_eq!(first["browser"]["reason"], "no styled sample page");
    let files = saved(cache.path());
    assert_eq!(files.len(), 1);
    assert_eq!(run(), first);
    assert_eq!(saved(cache.path()), files);
}

#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn automatic_measurements_follow_the_browser_and_static_files() {
    let dir = plain();
    let cache = dir.path();
    let root = cache.join("site");
    projects::edit(
        &root,
        "src/site.aivl",
        r#"html.p("Kept.")"#,
        r#"html.p(html.img("/sail.svg", Alt("Sail"), []))"#,
    );
    projects::write(
        &root,
        "static/site.css",
        "body { margin: 0 } h1 { color: #767676; background: white; line-height: 2 }",
    );
    let sail = |width: usize| {
        projects::write(
            &root,
            "static/sail.svg",
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="40"/>"#),
        )
    };
    sail(100);
    let browser = chromium::chromium().unwrap();
    let run = |args: &[&str]| check(&root, cache, &browser, args);
    let first = judged(run(&["--json"]));
    assert_eq!(first["browser"]["checked"], 1, "{first:#}");
    let files = saved(cache);
    // Installed launch scripts can point at a different version without changing.
    use std::io::Read;
    let mut magic = [0; 2];
    fs::File::open(&browser)
        .unwrap()
        .read_exact(&mut magic)
        .unwrap();
    assert_eq!(files.len(), if &magic == b"#!" { 1 } else { 2 });
    assert_eq!(judged(run(&["--json"])), first);
    let text = run(&[]);
    assert_eq!(saved(cache), files);
    // Keep the old inodes alive so a new drawing cannot reuse their numbers.
    let originals: Vec<_> = fs::read_dir(cache.join("aivk"))
        .unwrap()
        .map(|entry| fs::File::open(entry.unwrap().path()).unwrap())
        .collect();
    let fresh = run(&["--browser"]);
    assert!(
        text.status.success() && fresh.status.success(),
        "{text:?} {fresh:?}"
    );
    assert_eq!(text.stdout, fresh.stdout);
    assert!(String::from_utf8_lossy(&text.stdout).contains("4.54:1"));
    let refreshed = saved(cache);
    assert_eq!(refreshed.len(), files.len());
    if files.len() == 2 {
        assert_ne!(refreshed, files, "--browser must replace the saved drawing");
    }
    drop(originals);
    assert_eq!(judged(run(&["--json"])), first);
    assert_eq!(saved(cache), refreshed);

    let absent = judged(check(&root, cache, &cache.join("missing"), &["--json"]));
    assert!(
        absent["browser"]["reason"]
            .as_str()
            .unwrap()
            .contains("AIV_CHROMIUM")
    );
    assert!(
        judged(run(&["--json", "--no-browser"]))
            .get("browser")
            .is_none()
    );
    // Change the contents of an image without changing its name or its length.
    sail(900);
    let wide = run(&["--json"]);
    let report: Value = serde_json::from_slice(&wide.stdout).unwrap();
    assert!(
        !wide.status.success() && report["judged"]["findings"][0]["code"] == "Y026",
        "{report:#}"
    );
    assert_eq!(saved(cache), refreshed);
}
