#![cfg(feature = "server")]
//! Exercise the generated listener and the contract/worker publication boundary.
mod projects;
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const CUSTOM: &str = r#"
mount = "/api"
schema = "books"
aliases = { "/files/*.jpg" = "/api/images" }
stateless = ["read"]
[plans.assets]
read = "size:Positive flag:Bool key:Relative hash:Digest headers:Pairs"
"#;

fn project() -> TempDir {
    let dir = tempdir().unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/notebook");
    for name in [
        "aiv.toml",
        "src/main.aivl",
        "infra/storage.toml",
        "infra/reads.toml",
        "infra/http.toml",
    ] {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(sample.join(name), path).unwrap();
    }
    projects::copy(&sample.join("contracts"), &dir.path().join("contracts"));
    dir
}

fn kit(root: &Path, args: &[&str], success: bool) -> String {
    let out = Command::new(KIT).args(args).arg(root).output().unwrap();
    assert_eq!(out.status.success(), success, "{out:?}");
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

mod infra_support;
use aivlang::Plans;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Stdio};
use std::time::Duration;

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn request(origin: &str, method: &str, path: &str) -> (u16, String) {
    let mut socket = TcpStream::connect(origin).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(12)))
        .unwrap();
    write!(
        socket,
        "{method} {path} HTTP/1.1\r\nHost: {origin}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut reply = String::new();
    socket.read_to_string(&mut reply).unwrap();
    let (headers, body) = reply.split_once("\r\n\r\n").expect("Malformed HTTP");
    let status = headers
        .split_ascii_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (status, body.to_string())
}

#[test]
fn standalone_http_from_only_aiv_and_typed_contracts() {
    let dir = project();
    let pg = infra_support::Database::fresh();
    let spec = dir.path().join("infra/http.toml");
    let config = fs::read_to_string(&spec)
        .unwrap()
        .replace("schema = \"books\"", &format!("schema = \"{}\"", pg.name));
    fs::write(&spec, config).unwrap();
    for run in 0..2 {
        let mut server = Server(
            Command::new(KIT)
                .current_dir(dir.path())
                .env("AIV_DATABASE_URL", &pg.url)
                .args(["serve", "--workers", "2"])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let log = server.0.stdout.take().unwrap();
        let (send, recv) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(BufReader::new(log).lines().next());
        });
        let origin = recv
            .recv_timeout(Duration::from_secs(25))
            .unwrap()
            .expect("No listener")
            .unwrap();
        let address = origin.strip_prefix("http://127.0.0.1:").unwrap();
        assert_ne!(address.parse::<u16>().unwrap(), 0);
        let host = &origin[7..];
        for (method, path, status) in [
            ("GET", "/api/books?limit=999", 200),
            ("HEAD", "/api/books", 200),
            ("POST", "/api/books", 405),
            ("GET", "/api/private", 404),
            ("GET", "/other", 404),
            ("GET", "/api/books?id=%00", 400),
            ("GET", "/api%ff", 400),
        ] {
            let (code, body) = request(host, method, path);
            assert_eq!(code, status, "{method} {path}: {body}");
            if method == "GET" && status == 200 {
                let books: Value = serde_json::from_str(&body).unwrap();
                assert_eq!(
                    books[0]["name"],
                    if run == 0 { "Field notes" } else { "Retained" }
                );
                assert_eq!(books[0]["pages"], json!([{"title":"Monday","body":""}]));
            }
            if method == "HEAD" {
                assert!(body.is_empty())
            }
        }
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| assert_eq!(request(host, "GET", "/api/books").0, 200));
            }
        });
        drop(server);
        let mut db = pg.connect();
        db.execute("UPDATE books SET title='Retained'", &[])
            .unwrap();
    }
}

#[test]
fn custom_adapters_fail_closed_before_dispatch() {
    let dir = project();
    fs::write(dir.path().join("infra/http.toml"), CUSTOM).unwrap();
    kit(dir.path(), &["generate"], true);
    let plans = Plans::load(dir.path()).unwrap();
    assert!(plans.check_adapters(&["typo"]).is_err());
    plans.check_adapters(&["assets"]).unwrap();
    let digest = "a".repeat(64);
    let good = json!({"action":"read","size":5,"flag":true,"key":"images/title.json","hash":digest,"headers":[["a","b"]]});
    let mut attempts = vec![Value::Null, json!([]), json!({}), json!({"action":"read"})];
    for (field, val) in [
        ("action", json!("unknown")),
        ("size", json!(true)),
        ("size", json!(0)),
        ("key", json!("../data")),
        ("key", json!("/data")),
        ("hash", json!("short")),
        ("headers", json!([["a"]])),
        ("flag", json!(1)),
        ("extra", json!("payload")),
    ] {
        let mut plan = good.clone();
        plan[field] = val;
        attempts.push(plan);
    }
    let mut seen = vec![];
    for plan in attempts.into_iter().chain([good.clone()]) {
        if let Ok(adapter) = plans.resolve(&plan) {
            assert_eq!(adapter, "assets");
            seen.push(plan);
        }
    }
    assert_eq!(seen, vec![good]);
    let alias = |ext: &str| {
        plans
            .normalize("GET", &format!("/files/{digest}.{ext}"), "", "", "")
            .unwrap()
    };
    assert!(alias("png").is_none());
    assert_eq!(
        alias("jpg").unwrap()["path"],
        format!("images/{digest}.jpg")
    );
    assert!(kit(dir.path(), &["serve"], false).contains("I004"));
}

#[test]
fn contracts_bind_tickets_and_block_stale_or_damaged_imports() {
    let dir = project();
    let root = dir.path();
    let contract = root.join("infra/http.toml");
    let ticket = || {
        let parsed: serde_json::Value =
            serde_json::from_str(&kit(root, &["ticket", "main.main"], true)).unwrap();
        parsed["base"].as_str().unwrap().to_owned()
    };
    let original = ticket();
    assert!(kit(root, &["inspect", "--json"], true).contains("routes.json"));
    assert!(!root.join("build").exists());
    kit(root, &["generate"], true);
    let valid = fs::read_to_string(&contract).unwrap();
    fs::write(&contract, valid.replace("limit = 20", "limit = 19")).unwrap();
    assert_ne!(original, ticket());
    assert!(
        Plans::load(root)
            .err()
            .unwrap()
            .to_string()
            .contains("Rebuild with aivk")
    );
    kit(root, &["generate"], true);
    fs::write(root.join("build/aiv_infra/reads.json"), "[]").unwrap();
    assert!(
        Plans::load(root)
            .err()
            .unwrap()
            .to_string()
            .contains("Rebuild with aivk")
    );
    kit(root, &["generate"], true);
    Plans::load(root).unwrap();
    for entry in fs::read_dir(root.join("build/aiv_infra")).unwrap() {
        let path = entry.unwrap().path();
        assert!(matches!(
            path.extension().and_then(|ext| ext.to_str()),
            Some("json" | "sql")
        ));
    }
    for invalid in [
        valid.replace("20", "2000"),
        valid.replace("view = \"books\"", "view = \"unknown\""),
        CUSTOM.replace("Positive", "Unsized"),
        CUSTOM.replace("books", "../books"),
        CUSTOM.replace("flag:Bool", "size:Bool"),
        CUSTOM.replace("/api/images", "/elsewhere"),
        CUSTOM.replace("stateless = [\"read\"]", "absent = [\"phantom\"]"),
        CUSTOM.replace("stateless = [\"read\"]", "absent = [\"read\"]"),
        format!("{CUSTOM}\n[plans.other]\nread = ''\n"),
    ] {
        fs::write(&contract, invalid).unwrap();
        assert!(kit(root, &["check", "--json"], false).contains("I004"));
    }
    fs::write(root.join("infra/typo.toml"), "").unwrap();
    assert!(kit(root, &["generate"], false).contains("I000"));
}

#[test]
fn refused_destination_preserves_worker_and_user_files() {
    let dir = project();
    let root = dir.path();
    kit(root, &["generate"], true);
    let other = root.join("build/aiv_infra/private.txt");
    let old = root.join("build/main.escript");
    fs::write(&other, "mine").unwrap();
    fs::write(&old, "original").unwrap();
    assert!(kit(root, &["build"], false).contains("B003"));
    assert_eq!(fs::read_to_string(&other).unwrap(), "mine");
    assert_eq!(fs::read_to_string(&old).unwrap(), "original");
    #[cfg(unix)]
    {
        fs::remove_file(&other).unwrap();
        std::os::unix::fs::symlink(&old, root.join("infra/maps.toml")).unwrap();
        assert!(kit(root, &["generate"], false).contains("I000"));
    }
}
