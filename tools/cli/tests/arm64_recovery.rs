//! Exercise the native pattern admission rule on the existing OTP worker pipe.
mod projects;
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[test]
fn rejected_text_does_not_end_the_worker() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    let fixture = std::path::Path::new("../../bench/arm64/pattern/recovery");
    for name in ["aiv.toml", "src/gate.aivl"] {
        fs::copy(fixture.join(name), root.join(name)).unwrap();
    }
    projects::copy(&fixture.join("contracts"), &root.join("contracts"));
    let build = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("build")
        .arg(root)
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");

    let mut child = Command::new("escript")
        .arg(root.join("build/gate.escript"))
        .env("ERL_FLAGS", "+S 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let alphabet: String = ('\0'..='\u{7ff}').collect();
    assert_eq!(alphabet.len(), 3968);
    let cases = [
        (json!({"text": "a".repeat(4095)}), "hit"),
        (json!({"text": "a".repeat(4096)}), "hit"),
        (
            json!({"text": "a".repeat(4097), "bytes": 1, "length": 1}),
            "too_long",
        ),
        // Equal scalar and UTF-16 counts, but 4096 and 4097 UTF-8 bytes.
        (json!({"text": "é".repeat(2048)}), "miss"),
        (json!({"text": "é".repeat(2047) + "中"}), "too_long"),
        (json!({"text": "中".repeat(1365) + "a"}), "hit"),
        (json!({"text": "中".repeat(1365) + "aa"}), "too_long"),
        (json!({"text": "💻".repeat(1024)}), "miss"),
        (json!({"text": "💻".repeat(1024) + "a"}), "too_long"),
        (json!({"text": "ø".repeat(2047) + "aa"}), "hit"),
        (json!({"text": "ø".repeat(2047) + "aaa"}), "too_long"),
        (json!({"text": "a".repeat(4094) + "\0a"}), "hit"),
        (json!({"text": "a".repeat(4095) + "\0a"}), "too_long"),
        // Every one- and two-byte scalar, including the control characters.
        (json!({"text": alphabet.clone() + &"a".repeat(128)}), "hit"),
        (json!({"text": alphabet + &"a".repeat(129)}), "too_long"),
        (json!({"text": "a".repeat(4093) + "e\u{301}"}), "miss"),
        (json!({"text": "a".repeat(4094) + "e\u{301}"}), "too_long"),
        (json!({"text": "a".repeat(4094) + "é"}), "miss"),
        (json!({"text": 12}), "invalid"),
        (json!({"text": "a", "bytes": 8192, "length": 8192}), "hit"),
        (json!({"text": "b"}), "miss"),
    ];
    for (index, (mut request, status)) in cases.into_iter().enumerate() {
        let id = index + 1;
        request["id"] = json!(id);
        // These frames are over 12 KiB on the wire. The gate sees decoded text.
        let wire = request.to_string().replace('ø', r"\u00f8");
        writeln!(input, "{wire}").unwrap();
        input.flush().unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        assert!(line.ends_with('\n'), "missing reply for request {id}");
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply, json!({"id": id, "status": status}));
        assert!(
            child.try_wait().unwrap().is_none(),
            "worker exited after {id}"
        );
    }
    drop(input);
    assert!(
        output.fill_buf().unwrap().is_empty(),
        "unexpected extra reply"
    );
    assert!(child.wait().unwrap().success());
}
