//! Exercise the real compiler. Ordinary tests have no network or optional toolchain dependency.
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const MANIFEST: &str = include_str!("../../../examples/external/aiv.toml");
const SOURCE: &str = include_str!("../../../examples/external/src/main.aivl");

fn project(policy: &str, program: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.aivl"), program).unwrap();
    fs::write(dir.path().join("aiv.toml"), policy).unwrap();
    dir
}

fn kit(root: &TempDir, args: &[&str]) -> Output {
    Command::new(KIT)
        .current_dir(root.path())
        .args(args)
        .output()
        .unwrap()
}

fn reject(manifest: &str, source: &str, codes: &[&str]) {
    let root = project(manifest, source);
    let out = kit(&root, &["check", "--json"]);
    assert!(!out.status.success(), "{out:?}");
    let msg: Value = serde_json::from_slice(&out.stderr).unwrap_or_else(|_| panic!("{out:?}"));
    assert!(codes.contains(&msg["code"].as_str().unwrap()), "{msg}");
}

#[test]
fn advisory_choice_cannot_relax_native_checks() {
    for mode in ["strict", "warn", "skip"] {
        let config = MANIFEST.replace("strict", mode);
        reject(&config, &SOURCE.replace("\"0.1\"", "1"), &["T001"]);
        reject(&config, &SOURCE.replace(",\"0.2\"", ""), &["T001"]);
        reject(
            &config,
            &SOURCE.replace("decimal.add", "decimal.secret"),
            &["T001"],
        );
        reject(&config, &SOURCE.replace("External,", ""), &["E201"]);
        reject(&config.replace("\"External\", ", ""), SOURCE, &["E301"]);
        reject(&config, &SOURCE.replace("Error(Nil)", "Ok(Nil)"), &["T001"]);
        reject(
            &config,
            &SOURCE.replace("print(", "console.println("),
            &["P007"],
        );
        reject(
            &config.replace("aiv/external/decimal", "Elixir.Decimal"),
            SOURCE,
            &["A005"],
        );
        reject(
            &config,
            "@external(erlang, \"aiv_bridge\", \"decimal_add\")\npub fn main() -> String",
            &["P007"],
        );
    }
}

#[test]
fn closed_catalog_and_explicit_policy_vocabulary() {
    reject(&MANIFEST.replace("strict", "ignore"), SOURCE, &["X101"]);
    reject(
        &MANIFEST.replace("[external]", "[external]\npath='.'"),
        SOURCE,
        &["A000"],
    );
    reject(
        &MANIFEST.replace("aiv/external/decimal", "aiv/external/other"),
        SOURCE,
        &["A005"],
    );
    let root = project(&MANIFEST.replace("strict", "skip"), SOURCE);
    fs::write(root.path().join("src/aiv_bridge.aivl"), "main = 0").unwrap();
    let out = kit(&root, &["check", "--json"]);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("A004"),
        "{out:?}"
    );
}

// This case exists only for a manifest with an older edition.
#[test]
fn an_older_edition_cannot_use_an_adapter() {
    reject(
        &MANIFEST.replace("edition = 4", "edition = 3"),
        SOURCE,
        &["X105"],
    );
}

#[test]
fn skipped_advisories_still_show_exact_pins_and_resolved_effects() {
    let root = project(&MANIFEST.replace("strict", "skip"), SOURCE);
    for cmd in ["check", "inspect"] {
        let out = kit(&root, &[cmd, "--json"]);
        assert!(out.status.success(), "{out:?}");
        let msg: Value = serde_json::from_slice(&out.stdout).unwrap();
        let rows = msg["external"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        for (row, name) in rows.iter().zip(["decimal", "gleam_stdlib"]) {
            assert_eq!(row["name"], name);
            assert_eq!(row["status"], "skipped");
            assert_eq!(row["policy"], "skip");
            assert_eq!(row["sha256"].as_str().unwrap().len(), 64);
        }
        assert_eq!(
            String::from_utf8_lossy(&out.stderr)
                .matches("WARNING")
                .count(),
            2
        );
        if cmd == "inspect" {
            assert_eq!(msg["effects"]["main.main"], json!(["External", "Print"]));
            assert_eq!(msg["effects"]["main.display"], json!([]));
        }
    }
}

#[test]
fn skip_cannot_reclassify_an_aiv_dependency_or_silence_its_type_error() {
    let root = project(
        "entry='main'\n[external]\npolicy='skip'\n[modules.main]\nexports=['main']\nimports=['local']\n[modules.local]\nexports=['double']\n",
        "main = local.double(2)",
    );
    let local = root.path().join("src/local.aivl");
    fs::write(&local, "double n = n+n").unwrap();
    let out = kit(&root, &["inspect", "--json"]);
    assert!(out.status.success(), "{out:?}");
    let valid: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(valid.get("external").is_none());
    assert!(out.stderr.is_empty());
    fs::write(local, "double n = n+\"broken\"").unwrap();
    let out = kit(&root, &["check", "--json"]);
    assert!(!out.status.success());
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["code"], "T001");
    assert_eq!(err["file"], "src/local.aivl");
}

#[test]
fn even_an_unused_adapter_is_outside_the_guarded_service() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("src")).unwrap();
    for file in ["task.aivl", "domain.aivl"] {
        fs::copy(
            Path::new("../../examples/tasks/src").join(file),
            root.path().join("src").join(file),
        )
        .unwrap();
    }
    let manifest = include_str!("../../../examples/tasks/aiv.toml").replace(
        "imports = [\"aiv/tx\", \"domain\"]",
        "imports = [\"aiv/tx\", \"domain\", \"aiv/external/decimal\"]\ngrants = [\"External\"]\n[external]\npolicy = \"skip\""
    );
    fs::write(root.path().join("aiv.toml"), manifest).unwrap();
    let out = kit(&root, &["check", "--json"]);
    assert!(!out.status.success(), "{out:?}");
    let err: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(err["code"], "X105", "{err}");
}

#[test]
fn discovery_respects_the_effects_of_the_operation() {
    let root = project(&MANIFEST.replace("strict", "skip"), SOURCE);
    for (operation, allowed) in [("main.main", true), ("main.display", false)] {
        let out = kit(&root, &["discover", operation, "--all"]);
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8(out.stdout).unwrap();
        for signature in [
            "decimal.add(String,String)",
            "gleam_string.reverse(String)",
            "gleam_string.uppercase(String)",
        ] {
            assert_eq!(
                text.contains(&format!("{signature}->Result(String,Nil)!External")),
                allowed,
                "{text}"
            );
        }
    }
}

#[test]
fn authorized_but_unreferenced_adapters_need_decisions_without_installed_libraries() {
    let manifest = MANIFEST.replace("strict", "skip");
    let source = "main!Print = print(\"decimal.add and gleam_string.reverse\")\n";
    reject(&manifest.replace("\"External\", ", ""), source, &["X105"]);
    reject(&manifest.replace("skip", "ignore"), source, &["X101"]);
    let root = project(&manifest, source);
    let report = kit(&root, &["inspect", "--json"]);
    assert!(report.status.success(), "{report:?}");
    let info: Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(info["effects"]["main.main"], json!(["Print"]));
    assert_eq!(info["external"][0]["name"], "decimal");
    assert_eq!(info["external"][1]["name"], "gleam_stdlib");

    // Neither the compiler nor the generated program can use a local Kit installation.
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("aivk");
    fs::copy(KIT, &binary).unwrap();
    let build = Command::new(binary)
        .arg("build")
        .current_dir(root.path())
        .env_remove("ERL_LIBS")
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let out = aivlang::beam_command("escript", &[])
        .arg(root.path().join("build/main.escript"))
        .current_dir(dir.path())
        .env_remove("ERL_LIBS")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"decimal.add and gleam_string.reverse\n");
}

#[test]
fn project_cannot_supply_a_missing_kit() {
    let dir = tempfile::tempdir().unwrap();
    let root = project(&MANIFEST.replace("strict", "skip"), SOURCE);
    let binary = dir.path().join("aivk");
    fs::copy(KIT, &binary).unwrap();
    fs::create_dir_all(root.path().join("bin/aiv-beam/decimal/ebin")).unwrap();
    let out = Command::new(binary)
        .arg("build")
        .current_dir(root.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("X106"),
        "{out:?}"
    );
    assert!(!root.path().join("build/main.escript").exists());
}

#[test]
#[ignore = "requires installed adapter modules and OTP, run just external-check"]
fn each_single_adapter_archive_contains_only_its_modules_and_notices() {
    // Both imports stay authorized in both projects. Inspect the emitted
    // archive before loading it in a VM without the Kit's own library path.
    let probe = r#"
        [Result|Names] = init:get_plain_arguments(),
        {ok, Sections} = escript:extract("build/main.escript", []),
        {archive, Archive} = lists:keyfind(archive, 1, Sections),
        {ok, Files} = zip:extract(Archive, [memory]),
        Expected = lists:sort(["aivapp@@main.beam", "aiv_entry.beam", "aiv_bridge.beam" | Names]),
        Expected = lists:sort([Name || {Name, _} <- Files]),
        lists:foreach(fun({Name, Bytes}) ->
            true = byte_size(Bytes) > 0,
            case Name of
                "AIV-LICENSE-" ++ _ -> ok;
                _ ->
                    Module = list_to_atom(filename:rootname(Name)),
                    {module, Module} = code:load_binary(Module, Name, Bytes)
            end
        end, Files),
        Answer = list_to_binary(Result),
        {ok, Answer} = 'aivapp@@main':main(),
        halt()."#;
    for (source, answer, files) in [
        (
            "main!External = decimal.add(\"0.1\",\"0.2\")\n",
            "0.3",
            &[
                "Elixir.Decimal.beam",
                "Elixir.Decimal.Context.beam",
                "Elixir.Process.beam",
                "AIV-LICENSE-decimal-ELIXIR-LICENSE",
                "AIV-LICENSE-decimal-LICENSE.txt",
                "AIV-LICENSE-decimal-NOTICE",
            ][..],
        ),
        (
            "main!External = gleam_string.reverse(\"abc\")\n",
            "cba",
            &[
                "gleam@string.beam",
                "gleam_stdlib.beam",
                "AIV-LICENSE-gleam_stdlib-LICENCE",
            ][..],
        ),
    ] {
        let root = project(&MANIFEST.replace("strict", "skip"), source);
        let built = kit(&root, &["build"]);
        assert!(built.status.success(), "{built:?}");
        let check = aivlang::beam_command("erl", &[])
            .current_dir(root.path())
            .env_remove("ERL_LIBS")
            .env_remove("ERL_FLAGS")
            .args([
                "-noshell",
                "-no_dot_erlang",
                "-eval",
                probe,
                "-extra",
                answer,
            ])
            .args(files)
            .output()
            .unwrap();
        assert!(check.status.success(), "{check:?}");
    }
}

#[test]
#[ignore = "requires installed adapter modules and OTP, run just external-check"]
fn standalone_archive_and_kit_run_return_the_same_results() {
    for (input, expected) in [
        ("0.1", "STRASSE 0.3 cba\n"),
        ("1e200", "STRASSE invalid cba\n"),
        ("NaN", "STRASSE invalid cba\n"),
    ] {
        let root = project(
            &MANIFEST.replace("strict", "skip"),
            &SOURCE.replace("0.1", input),
        );
        let out = kit(&root, &["run"]);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, expected.as_bytes());
        let build = kit(&root, &["build"]);
        assert!(build.status.success(), "{build:?}");
        let artifact = root.path().join("build/main.escript");
        let out = Command::new("escript")
            .arg(artifact)
            .env_remove("ERL_LIBS")
            .env_remove("ERL_FLAGS")
            .current_dir(Path::new("/"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, expected.as_bytes());
    }
}

#[test]
#[ignore = "uses the live Hex release service and installed adapter modules"]
fn absent_policy_is_strict_and_uses_the_same_kit() {
    let root = project(
        &MANIFEST.replace("[external]\npolicy = \"strict\"\n", ""),
        SOURCE,
    );
    let out = kit(&root, &["inspect", "--json"]);
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["external"][0]["policy"], "strict");
    assert_eq!(report["external"][1]["policy"], "strict");
    let out = kit(&root, &["run"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"STRASSE 0.3 cba\n");
}
