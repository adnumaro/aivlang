//! Native builds require only the Kit, including on hosts without a cross toolchain.
#![cfg(feature = "native")]
mod projects;
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};
const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const FLAGS: &[&str] = &["--target", "aarch64-linux", "--freestanding"];

/// How many files a build left. The Kit keeps its record of the last check there too.
fn left(root: &Path) -> usize {
    let Ok(files) = fs::read_dir(root.join("build")) else {
        return 0;
    };
    let names = files.map(|file| file.unwrap().file_name());
    names.filter(|name| name != ".checked").count()
}

fn example(src: &str, grants: bool) -> TempDir {
    let dir = tempdir().unwrap();
    let mut manifest = include_str!("projects/arm64.toml").to_owned();
    if !grants {
        manifest = manifest.replace("\"Machine\",", "");
    }
    projects::modules(&dir.path(), &manifest);
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), src).unwrap();
    dir
}

fn rejects(project: &TempDir, flags: &[&str], why: &str) -> String {
    let out = Command::new(KIT)
        .arg("build")
        .arg(project.path())
        .args(flags)
        .env("PATH", "")
        .output()
        .unwrap();
    let message = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(message.contains(why), "{message}");
    assert!(!project.path().join("build/main.elf").exists());
    message.into_owned()
}

/// bench/arm64/check.sh runs this program and compares what it prints.
#[test]
fn a_decimal_slot_builds() {
    let project = example(include_str!("fixtures/arm64/decimal.aivl"), false);
    let out = Command::new(KIT)
        .arg("build")
        .arg(project.path())
        .args(FLAGS)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// A kept value would be lost if the program reset the memory under it.
/// bench/arm64/check.sh runs a program that keeps its values.
#[test]
fn a_program_keeps_its_values_unless_it_can_reset_the_memory() {
    let source = "main!Print = print(name)\nname = \"A\" <> more(3)\nmore n = case n\n  0 -> \"\"\n  _ -> more(n - 1) <> \"x\"\nplain = \"B\"\n";
    for grants in [false, true] {
        let project = example(source, grants);
        let out = Command::new(KIT)
            .arg("build")
            .arg(project.path())
            .args(FLAGS)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        let code = fs::read_to_string(project.path().join("build/main.s")).unwrap();
        assert_eq!(code.contains("\naiv_4_main_name.kept: .skip 8\n"), !grants);
        assert_eq!(code.contains("\nbl aiv_4_main_name.compute\n"), !grants);
        // A single string is ready, and a name of the runtime can read the machine.
        assert!(!code.contains("aiv_4_main_plain.kept") && !code.contains("rt_3_mem_mark.kept"));
    }
}

#[test]
fn raw_memory_is_effect_checked() {
    rejects(
        &example("main!Machine = machine.load(0)", false),
        FLAGS,
        "does not grant Machine",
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
fn kernel_and_vector_access_require_direct_grants_and_propagate_to_callers() {
    for call in [
        "sys(172,0,0,0,0,0,0)",
        "store(0,0)",
        "weighted_sum64(0,0,0,0,0)",
    ] {
        rejects(
            &example(&format!("main!Machine = machine.{call}"), false),
            FLAGS,
            "does not grant Machine",
        );
        let indirect = format!("danger!Machine = machine.{call}\nmain = danger()\n");
        rejects(&example(&indirect, true), FLAGS, "Machine exceeds");
        rejects(
            &example(&format!("main!Machine = machine.{call}"), true),
            &[],
            "N001",
        );
    }
}

#[test]
fn internal_primitives_are_unavailable() {
    let p = example("main = machine.load(0)", false);
    let own = ["imports-=aiv/machine", "imports+=aiv/internal/machine"];
    projects::fill(p.path(), "modules/main", &own);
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
fn only_a_program_with_the_machine_grant_keeps_binary32() {
    let src =
        "main = case half(3.0) >. 1.0\n  True -> 0\n  False -> 1\n\nhalf x = x *. 0.5\n";
    for (grant, multiply) in [(true, "fmul s0,s0,s1"), (false, "fmul d0,d0,d1")] {
        let p = example(src, grant);
        let build = Command::new(KIT)
            .arg("build")
            .arg(p.path())
            .args(FLAGS)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&build.stderr);
        assert!(build.status.success(), "{err}");
        let code = fs::read_to_string(p.path().join("build/main.s")).unwrap();
        let half = code.split("aiv_4_main_half:").nth(1).unwrap();
        let half = half.split("ret").next().unwrap();
        assert!(half.contains(multiply), "{half}");
    }
}

fn nested(depth: usize) -> String {
    "(".repeat(depth) + "sensitive" + &")".repeat(depth)
}

#[test]
fn literal_patterns_at_the_limits_build() {
    let most = "a{128}".repeat(15);
    let states = format!("{most}a{{127}}");
    let anchored = format!("^{most}a{{125}}\\\\z");
    let long = "[".repeat(1025);
    for pattern in ["a{128}", &nested(32), &states, &anchored, &long] {
        let src = format!("main =\n  json.matches(\"\",\"{pattern}\") -> 0\n  _ -> 1\n");
        let p = example(&src, false);
        let own = ["imports-=aiv/machine", "imports+=aiv/json"];
        projects::fill(p.path(), "modules/main", &own);
        let build = Command::new(KIT)
            .arg("build")
            .arg(p.path())
            .args(FLAGS)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
    }
}

#[test]
fn unsupported_patterns_point_to_the_literal_without_echoing_arguments() {
    let states = "a{128}".repeat(15) + "a{127}";
    for (module, pattern, reason) in [
        ("json", r"^sensitive\\w$", "pattern escape"),
        ("text", r"^sensitive[\u{5c}w]$", "pattern escape"),
        ("json", r"^sensitive[\\b]$", "pattern escape"),
        ("json", r"^sensitive[é-ë]$", "ASCII ranges"),
        ("text", r"^sensitive[a-\u{e9}]$", "ASCII ranges"),
        ("json", "^a(?=b)", "group prefix"),
        ("text", "^a(?!b)", "group prefix"),
        ("json", r"^sensitive\u{28}?<=a)b$", "group prefix"),
        ("text", "(?i)^a(?i:b)$", "group prefix"),
        ("json", "(*FAIL)", "group prefix"),
        ("json", "^sensitive+?$", "pattern form"),
        ("text", "^sensitive*+$", "pattern form"),
        ("json", "^sensitive{,2}$", "pattern form"),
        ("json", "^sensitive{2,}$", "pattern form"),
        ("json", "^sensitive{0,}$", "pattern form"),
        ("json", "^sensitive{2,1}$", "pattern form"),
        ("json", "^sensitive{2$", "pattern form"),
        ("text", "^(sensitive){2}$", "pattern form"),
        ("json", "^sensitive]$", "pattern form"),
        ("json", "^(sensitive$", "pattern form"),
        ("json", "^sensitive)$", "pattern form"),
        ("json", r"^sensitive\\", "pattern escape"),
        ("json", "^sensitive[[:digit:]]$", "pattern form"),
        ("json", "^sensitive[:digit:]$", "pattern form"),
        ("text", "^sensitive[A-[:digit:]$", "pattern form"),
        ("json", "^sensitive[]a]$", "pattern form"),
        ("json", "^sensitive[a", "pattern form"),
        ("json", "^sensitive[c-a]$", "pattern form"),
        ("json", r"^sensitive[\\d-a]$", "pattern form"),
        ("json", r"^sensitive[a-\\d]$", "pattern escape"),
        ("json", "^sensitive[a[]$", "pattern form"),
        ("json", "^sensitive[A-[]$", "pattern form"),
        ("json", "^sensitive[ac-b]$", "pattern form"),
        ("json", "^sensitive[]$", "pattern form"),
        ("json", "^sensitive{1x2}$", "pattern form"),
        ("json", "^sensitive{x}$", "pattern form"),
        ("json", "^sensitive{", "pattern form"),
        ("json", "^{sensitive$", "pattern form"),
        ("json", "^sensitive}$", "pattern form"),
        ("json", "+sensitive", "pattern form"),
        ("json", "*sensitive", "pattern form"),
        ("json", "^sensitive{129}$", "128 repetitions"),
        ("json", &nested(33), "32 nested groups"),
        ("json", &"a{128}".repeat(16), "2048 pattern states"),
        ("json", &format!("^{states}"), "2048 pattern states"),
        ("json", &format!("{states}\\\\z"), "2048 pattern states"),
    ] {
        let call = format!(r#"  ok = {module}.matches("subject","#);
        let column = call.len() + 1;
        let line = format!(r#"{call}"{pattern}")"#);
        let src = format!("main =\n{line}\n  ok -> 0\n  _ -> 1\n");
        let p = example(&src, false);
        let own = ["imports-=aiv/machine", &format!("imports+=aiv/{module}")];
        projects::fill(p.path(), "modules/main", &own);
        let msg = rejects(&p, FLAGS, "N005");
        assert!(msg.contains(reason), "{msg}");
        assert!(msg.contains(&format!("src/main.aivl:2:{column}")), "{msg}");
        assert!(
            !msg.contains("subject") && !msg.contains("sensitive") && !msg.contains(pattern),
            "{msg}"
        );
    }
}

#[test]
fn string_prefix_bindings_build_without_machine_grants() {
    let p = example(
        include_str!("../../../bench/arm64/strings/prefix.aivl"),
        false,
    );
    let status = Command::new(KIT)
        .arg("build")
        .arg(p.path())
        .args(FLAGS)
        .env("PATH", "")
        .status()
        .unwrap();
    assert!(status.success());
    assert!(p.path().join("build/main.elf").exists());
}

#[test]
fn byte_patterns_take_literals_and_refuse_the_rest() {
    let source = |arm: &str| {
        format!("main!Print = \"a\" |> name print\n\nname text = case <<text:utf8>>\n  {arm} -> \"yes\"\n  _ -> \"no\"\n")
    };
    let build = |arm: &str| {
        let p = example(&source(arm), false);
        Command::new(KIT).arg("build").arg(p.path()).args(FLAGS).env("PATH", "").output().unwrap()
    };
    for arm in ["<<243, 160, _, _, _:bytes>>", "<<97>>", "<<_:bytes>>"] {
        let out = build(arm);
        assert!(out.status.success(), "{arm} {}", String::from_utf8_lossy(&out.stderr));
    }
    for arm in ["<<97:16>>", "<<b, _:bytes>>", "<<_, rest:bytes>>"] {
        let out = build(arm);
        let text = [out.stdout, out.stderr].concat();
        assert!(!out.status.success(), "{arm}");
        assert!(String::from_utf8_lossy(&text).contains("ARM64 matches the bytes of a text"), "{arm}");
    }
}

#[test]
fn freestanding_binary_is_reproducible_without_beam_and_has_static_headers() {
    let p = example(include_str!("../../../examples/arm64/src/main.aivl"), true);
    let build = || {
        let status = Command::new(KIT)
            .arg("build")
            .arg(p.path())
            .args(FLAGS)
            .env("PATH", "")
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

#[test]
fn all_qwen_sources_build_without_external_programs() {
    use std::path::Path;
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    for file in [
        "aiv.toml",
        "src/bpe.aivl",
        "src/nfc.aivl",
        "src/nfc_data.aivl",
        "src/infer.aivl",
        "src/weights.aivl",
        "src/transformer.aivl",
    ] {
        fs::copy(
            Path::new("../../examples/qwen").join(file),
            dir.path().join(file),
        )
        .unwrap();
    }
    let forms = Path::new("../../examples/qwen/contracts");
    projects::copy(forms, &dir.path().join("contracts"));
    let status = Command::new(KIT)
        .arg("build")
        .arg(dir.path())
        .args(FLAGS)
        .env("PATH", "")
        .status()
        .unwrap();
    assert!(status.success());
    let bytes = fs::read(dir.path().join("build/infer.elf")).unwrap();
    assert_eq!(&bytes[16..20], &[2, 0, 183, 0]);
    let assembly = fs::read_to_string(dir.path().join("build/infer.s")).unwrap();
    for expected in [
        "fmla v",
        "shll2 v",
        "aiv_11_transformer_step",
        "aiv_3_bpe_encode",
    ] {
        assert!(assembly.contains(expected), "Missing {expected}");
    }
}

#[test]
fn a_private_term_that_only_the_output_holds_is_refused() {
    let list = tempdir().unwrap();
    let list = list.path().join("list.txt");
    fs::write(&list, "main.elf").unwrap();
    let project = example("main!Machine = machine.load(0)", true);
    let out = Command::new(KIT)
        .arg("build")
        .arg(project.path())
        .args(FLAGS)
        .env("AIV_PRIVATE_TERMS", &list)
        .output()
        .unwrap();
    let message = String::from_utf8_lossy(&out.stderr);
    assert!(message.starts_with("P428"), "{message}");
    assert_eq!(left(project.path()), 0);
}

/// Every function shares one place that stops the program, and a conditional branch of
/// this processor reaches 1 MiB.
#[test]
#[ignore = "audit: PROGRAM OVER 1 MIB ON ARM64"]
fn a_program_with_more_than_a_mebibyte_of_code_builds() {
    let mut source = String::from("main!Print = f0(1) |> show print\nshow n = f\"$n:d\"\n");
    for i in 0..7000 {
        let next = format!("f{}(n + {i})", i + 1);
        source += &format!("f{i} n Int =\n  n * 3 + n * 5 - n * 7 > {i} -> {next}\n  _ -> n + 1\n");
    }
    source += "f7000 n Int = n\n";
    let project = example(&source, false);
    let mut build = Command::new(KIT);
    let out = build.arg("build").arg(project.path()).args(FLAGS).output();
    let out = out.unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// Erlang reads the number, and the guide says that a program stops if a result does not
/// fit in 64 bits. Needs Docker with the image of bench/arm64/check.sh.
#[test]
#[ignore = "audit: LONG INTEGER TEXT ON ARM64"]
fn a_number_in_a_text_that_does_not_fit_is_not_replaced_by_the_fallback() {
    let source = "main!Print = print(show(json.int(json.str(\"9223372036854775808\"), 5)))\nshow n = f\"$n:d\"\n";
    let project = example(source, false);
    projects::fill(project.path(), "modules/main", &["imports+=aiv/json"]);
    let mut build = Command::new(KIT);
    let out = build.arg("build").arg(project.path()).args(FLAGS).output();
    let out = out.unwrap();
    assert!(out.status.success(), "{out:?}");
    let folder = format!("{}:/work:ro", project.path().join("build").display());
    let mut run = Command::new("docker");
    run.args(["run", "--rm", "--pull=never", "--platform", "linux/arm64"]);
    run.args(["--network", "none", "--volume", &folder]);
    run.args(["--entrypoint", "/work/main.elf", "postgres:19-alpine"]);
    let out = run.output().unwrap();
    assert_eq!(out.status.code(), Some(123), "{out:?}");
}
