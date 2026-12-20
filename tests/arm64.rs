//! These rejection tests run before either assembler or linker is invoked.
use std::{fs, process::Command};
use tempfile::{TempDir, tempdir};
const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const FLAGS: &[&str] = &["--target", "aarch64-linux", "--freestanding"];

fn example(src: &str, grants: bool) -> TempDir {
    let dir = tempdir().unwrap();
    let mut manifest = fs::read_to_string("examples/arm64/aiv.toml").unwrap();
    if !grants {
        manifest = manifest.replace("\"Machine\",", "");
    }
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), src).unwrap();
    dir
}

fn rejects(project: &TempDir, flags: &[&str], why: &str) {
    let out = Command::new(KIT)
        .arg("build")
        .arg(project.path())
        .args(flags)
        .env("AIV_CLANG", "/missing/assembler")
        .output()
        .unwrap();
    let message = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(message.contains(why), "{message}");
    assert!(!project.path().join("build/main.elf").exists());
}

#[test]
fn raw_memory_is_effect_checked() {
    rejects(
        &example("main!Machine = machine.load(0)", false),
        FLAGS,
        "Machine capability",
    );
    rejects(
        &example("main = machine.load(0)", true),
        FLAGS,
        "Machine exceeds",
    );
    rejects(
        &example("main!Machine = machine.load(0)", true),
        &[],
        "N001",
    );
}

#[test]
fn internal_primitives_are_unavailable() {
    let p = example("main = machine.load(0)", false);
    let path = p.path().join("aiv.toml");
    let source = fs::read_to_string(&path)
        .unwrap()
        .replace("aiv/machine", "aiv/internal/machine");
    fs::write(path, source).unwrap();
    rejects(&p, FLAGS, "aiv/internal/machine");
}

#[test]
fn rejects_unsupported_values_and_partial_options() {
    rejects(&example("main = 1.5", true), FLAGS, "N003");
    rejects(&example("main = 9223372036854775808", true), FLAGS, "N003");
    rejects(&example("main = 0", true), &FLAGS[..2], "--freestanding");
    rejects(&example("main = 0", true), &FLAGS[2..], "--target");
}

#[test]
#[ignore = "Requires an AArch64-capable Clang assembler and LLD on the build host"]
fn freestanding_binary_is_reproducible_without_beam_and_has_static_headers() {
    let p = example(include_str!("../examples/arm64/src/main.aivl"), true);
    let build = || {
        let status = Command::new(KIT)
            .arg("build")
            .arg(p.path())
            .args(FLAGS)
            .status()
            .unwrap();
        assert!(status.success());
        fs::read(p.path().join("build/main.elf")).unwrap()
    };
    let bytes = build();
    assert_eq!(bytes, build());
    assert_eq!(&bytes[..6], b"\x7fELF\x02\x01");
    assert_eq!(&bytes[16..20], &[2, 0, 183, 0]);
    let offset = u64::from_le_bytes(bytes[32..40].try_into().unwrap()) as usize;
    let size = u16::from_le_bytes(bytes[54..56].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(bytes[56..58].try_into().unwrap()) as usize;
    assert!(count > 0);
    for header in bytes[offset..].chunks_exact(size).take(count) {
        let kind = u32::from_le_bytes(header[..4].try_into().unwrap());
        assert!(
            !matches!(kind, 2 | 3),
            "Unexpected dynamic loader or dynamic segment"
        );
        assert_ne!(header[4] & 3, 3, "Writable executable mapping");
    }
    assert!(!p.path().join("build/main.escript").exists());
}
