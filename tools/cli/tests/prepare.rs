//! A standalone Kit must select its own installers outside the application.
//! Only the explicitly ignored integration test downloads packages.
#![cfg(unix)]
use serde_json::{Value, json};
#[cfg(feature = "server")]
use std::os::unix::fs::symlink;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn kit(dir: &Path) -> PathBuf {
    let binary = dir.join("aivk");
    fs::copy(env!("CARGO_BIN_EXE_aivk"), &binary).unwrap();
    binary
}

fn prepare(binary: &Path, app: &Path, plan: bool) -> Output {
    let mut command = Command::new(binary);
    command.arg("prepare").arg(app).env_remove("ERL_LIBS");
    if plan {
        command.arg("--plan");
    }
    command.output().unwrap()
}

fn report(out: Output) -> Value {
    assert!(out.status.success(), "{out:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn adapter(dir: &Path, body: &str) {
    fs::create_dir_all(dir.join("src")).unwrap();
    // Authorize both, even when the program uses just one of them.
    fs::write(
        dir.join("aiv.toml"),
        include_str!("../../../examples/external/aiv.toml").replace("strict", "skip"),
    )
    .unwrap();
    fs::write(dir.join("src/main.aivl"), body).unwrap();
}

const DECIMAL: &str = "main!External = decimal.add(\"0.1\",\"0.2\")\n";
const GLEAM: &str = "main!External = gleam_string.reverse(\"abc\")\n";

#[test]
fn plans_come_from_checked_types_and_storage_without_installing() {
    let dir = tempfile::tempdir().unwrap();
    let binary = kit(dir.path());
    for name in ["tasks", "records", "booking", "privacy", "documents"] {
        let project = PathBuf::from("../../examples").join(name);
        let info = report(prepare(&binary, &project, true));
        assert_eq!(
            info,
            json!({"ok":true,"plan":true,"kit":"server","required":["postgres"],"installed":[]})
        );
    }
    // Visible storage and infrastructure use the native PostgreSQL client.
    for name in ["notebook", "entities"] {
        let project = PathBuf::from("../../examples").join(name);
        assert_eq!(
            report(prepare(&binary, &project, true)),
            json!({"ok":true,"plan":true,"kit":"server","required":[],"installed":[]})
        );
    }
    for name in ["approval", "worker", "hello", "intent"] {
        let project = PathBuf::from("../../examples").join(name);
        assert_eq!(
            report(prepare(&binary, &project, true)),
            json!({"ok":true,"plan":true,"kit":"console","required":[],"installed":[]})
        );
        let info = report(prepare(&binary, &project, false));
        assert_eq!(
            info,
            json!({"ok":true,"plan":false,"required":[],"installed":[]})
        );
    }
    let project = tempfile::tempdir().unwrap();
    for (body, expected) in [
        ("main = 0\n", json!([])),
        (DECIMAL, json!(["decimal"])),
        (GLEAM, json!(["gleam_stdlib"])),
        (
            include_str!("../../../examples/external/src/main.aivl"),
            json!(["decimal", "gleam_stdlib"]),
        ),
    ] {
        adapter(project.path(), body);
        let info = report(prepare(&binary, project.path(), true));
        assert_eq!(
            info,
            json!({"ok":true,"plan":true,"kit":"console","required":expected,"installed":[]})
        );
    }
    adapter(project.path(), "main = decimal.add(\"0.1\",\"0.2\")\n");
    let bad = prepare(&binary, project.path(), false);
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("E201"));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(not(feature = "server"))]
#[test]
fn console_kit_reports_server_requirements_before_installing_or_bundling() {
    let dir = tempfile::tempdir().unwrap();
    let binary = kit(dir.path());
    let hello = Path::new("../../examples/hello");
    let plan = report(prepare(&binary, hello, true));
    assert_eq!(plan["kit"], "console");
    assert_eq!(plan["required"], json!([]));
    assert_eq!(
        report(prepare(&binary, hello, false))["installed"],
        json!([])
    );

    for name in ["tasks", "notebook", "entities"] {
        let project = Path::new("../../examples").join(name);
        assert_eq!(report(prepare(&binary, &project, true))["kit"], "server");
        let out = Command::new(&binary)
            .arg("prepare")
            .arg(&project)
            .env_remove("ERL_LIBS")
            .env("PATH", dir.path())
            .output()
            .unwrap();
        assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
        let issue: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(issue["code"], "X107");
        assert!(issue["message"].as_str().unwrap().contains("server"));
    }

    let dest = dir.path().join("service");
    let out = Command::new(&binary)
        .args(["bundle", "../../examples/tasks", "--out"])
        .arg(&dest)
        .env_remove("ERL_LIBS")
        .env("PATH", dir.path())
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    assert!(out.stderr.starts_with(b"X107"), "{out:?}");
    assert!(!dest.exists());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(feature = "native")]
#[test]
fn native_programs_need_no_installed_components() {
    let dir = tempfile::tempdir().unwrap();
    let binary = kit(dir.path());
    for name in ["arm64", "qwen"] {
        let project = PathBuf::from("../../examples").join(name);
        assert_eq!(
            report(prepare(&binary, &project, true)),
            json!({"ok":true,"plan":true,"kit":"native","required":[],"installed":[]})
        );
        assert_eq!(
            report(prepare(&binary, &project, false)),
            json!({"ok":true,"plan":false,"required":[],"installed":[]})
        );
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(feature = "native")]
#[test]
fn unused_machine_grants_still_require_a_standalone_native_target() {
    let dir = tempfile::tempdir().unwrap();
    let binary = kit(dir.path());
    let project = tempfile::tempdir().unwrap();
    let app = project.path();
    adapter(app, "main = 0\n");
    let manifest = app.join("aiv.toml");
    let mixed = fs::read_to_string(&manifest)
        .unwrap()
        .replace("\"External\"", "\"External\", \"Machine\"");
    fs::write(&manifest, mixed).unwrap();
    for plan in [true, false] {
        let out = prepare(&binary, app, plan);
        assert!(!out.status.success(), "{out:?}");
        let err: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(err["code"], "N001", "{err}");
        assert!(err["message"].as_str().unwrap().contains("adapters"));
    }

    let pure = include_str!("../../../examples/arm64/aiv.toml")
        .replace("\"aiv/console\",\"aiv/machine\"", "");
    fs::write(manifest, pure).unwrap();
    assert_eq!(report(prepare(&binary, app, true))["kit"], "native");
    let out = Command::new(&binary)
        .arg("build")
        .arg(app)
        .output()
        .unwrap();
    assert!(!out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("N001"));
    assert!(!app.join("build/main.escript").exists());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
#[cfg(not(feature = "native"))]
fn minimal_kit_rejects_machine_and_never_falls_back_to_an_escript() {
    let dir = tempfile::tempdir().unwrap();
    let binary = kit(dir.path());
    let project = tempfile::tempdir().unwrap();
    let app = project.path();
    fs::create_dir(app.join("src")).unwrap();
    fs::write(app.join("src/main.aivl"), "main = 0\n").unwrap();
    let manifest = "edition = 4\nentry = \"main\"\n[modules.main]\nexports = [\"main\"]\n";
    fs::write(app.join("aiv.toml"), manifest).unwrap();
    let out = Command::new(&binary)
        .arg("build")
        .arg(app)
        .args(["--target", "aarch64-linux", "--freestanding"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--target"));
    assert!(!app.join("build").exists());
    for declaration in ["imports = [\"aiv/machine\"]", "grants = [\"Machine\"]"] {
        fs::write(app.join("aiv.toml"), format!("{manifest}{declaration}\n")).unwrap();
        let out = prepare(&binary, app, true);
        assert!(!out.status.success(), "{out:?}");
        let err: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(err["code"], "N001");
        assert!(err["message"].as_str().unwrap().contains("native feature"));
    }
}

#[test]
fn service_checks_reject_even_unused_machine_declarations_before_prepare() {
    let dir = tempfile::tempdir().unwrap();
    let binary = kit(dir.path());
    let app = tempfile::tempdir().unwrap();
    let src = app.path().join("src");
    fs::create_dir(&src).unwrap();
    for name in ["domain.aivl", "task.aivl"] {
        fs::copy(
            Path::new("../../examples/tasks/src").join(name),
            src.join(name),
        )
        .unwrap();
    }
    let manifest = include_str!("../../../examples/tasks/aiv.toml");
    for changed in [
        manifest.replace("[modules.task]", "[modules.task]\ngrants = [\"Machine\"]"),
        manifest.replace("\"aiv/tx\"", "\"aiv/tx\", \"aiv/machine\""),
    ] {
        fs::write(app.path().join("aiv.toml"), changed).unwrap();
        for out in [
            Command::new(&binary)
                .arg("check")
                .arg(app.path())
                .arg("--json")
                .output()
                .unwrap(),
            prepare(&binary, app.path(), true),
        ] {
            assert!(!out.status.success(), "{out:?}");
            let err: Value = serde_json::from_slice(&out.stderr).unwrap();
            assert_eq!(err["code"], "N001", "{err}");
            assert!(
                err["message"].as_str().unwrap().contains("Machine"),
                "{err}"
            );
        }
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(feature = "server")]
#[test]
fn refuse_links_incomplete_caches_and_project_substitutions() {
    let dir = tempfile::tempdir().unwrap();
    let app = tempfile::tempdir().unwrap();
    adapter(app.path(), DECIMAL);
    let binary = kit(dir.path());
    let adapters = dir.path().join("aiv-beam");
    let driver = dir.path().join("aiv-libs");
    symlink(app.path(), &adapters).unwrap();
    symlink(app.path(), &driver).unwrap();
    for project in [app.path(), Path::new("../../examples/tasks")] {
        let bad = prepare(&binary, project, false);
        assert!(!bad.status.success());
        assert!(String::from_utf8_lossy(&bad.stderr).contains("X107"));
    }
    fs::remove_file(&adapters).unwrap();
    fs::remove_file(&driver).unwrap();
    fs::create_dir_all(adapters.join("decimal")).unwrap();
    fs::create_dir_all(driver.join("postgrex/ebin")).unwrap();
    fs::write(driver.join("postgrex/ebin/postgrex.app"), "incomplete").unwrap();
    let out = prepare(&binary, app.path(), false);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("X106"));
    let out = prepare(&binary, Path::new("../../examples/tasks"), false);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("X107"));
    assert!(!app.path().join("decimal").exists());
    assert_eq!(fs::read_dir(adapters.join("decimal")).unwrap().count(), 0);
    assert_eq!(
        fs::read_to_string(driver.join("postgrex/ebin/postgrex.app")).unwrap(),
        "incomplete"
    );
}

#[cfg(feature = "server")]
#[test]
fn operator_paths_must_be_unambiguous_and_are_never_install_destinations() {
    let dir = tempfile::tempdir().unwrap();
    let binary = kit(dir.path());
    let other = tempfile::tempdir().unwrap();
    let search = std::env::join_paths([other.path(), dir.path()]).unwrap();
    for path in [Path::new("local"), Path::new(&search), other.path()] {
        let out = Command::new(&binary)
            .args(["prepare", "../../examples/tasks"])
            .env("ERL_LIBS", path)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains("X107"));
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    assert_eq!(fs::read_dir(other.path()).unwrap().count(), 0);
}

#[cfg(feature = "server")]
#[test]
#[ignore = "requires Hex downloads, OTP, Mix, Elixir, Gleam and curl"]
fn standalone_kit_fetches_individual_components_and_reuses_them() {
    let dir = tempfile::tempdir().unwrap();
    let binary = kit(dir.path());
    let project = tempfile::tempdir().unwrap();
    let adapters = dir.path().join("aiv-beam");
    let driver = dir.path().join("aiv-libs");
    for (body, name) in [(DECIMAL, "decimal"), (GLEAM, "gleam_stdlib")] {
        adapter(project.path(), body);
        std::thread::scope(|scope| {
            let run = || report(prepare(&binary, project.path(), false));
            let other = scope.spawn(run);
            let reports = [run(), other.join().unwrap()];
            let mut installed = Vec::new();
            for result in &reports {
                assert_eq!(result["required"], json!([name]));
                installed.extend(result["installed"].as_array().unwrap().iter());
            }
            assert_eq!(installed, vec![&json!(name)]);
        });
        assert!(adapters.join(name).join("ebin").is_dir());
        if name == "decimal" {
            assert!(!adapters.join("gleam_stdlib").exists());
        }
        assert!(!driver.exists());
        let build = Command::new(&binary)
            .arg("build")
            .current_dir(project.path())
            .output()
            .unwrap();
        assert!(build.status.success(), "{build:?}");
    }
    adapter(
        project.path(),
        include_str!("../../../examples/external/src/main.aivl"),
    );
    assert_eq!(
        report(prepare(&binary, project.path(), false))["installed"],
        json!([])
    );
    let out = Command::new(&binary)
        .arg("run")
        .current_dir(project.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"STRASSE 0.3 cba\n");
    let task = Path::new("../../examples/tasks");
    assert_eq!(
        report(prepare(&binary, task, false))["installed"],
        json!(["postgres"])
    );
    assert_eq!(
        report(prepare(&binary, task, false))["installed"],
        json!([])
    );
    let other = tempfile::tempdir().unwrap();
    let reused = Command::new(kit(other.path()))
        .arg("prepare")
        .arg(task)
        .env("ERL_LIBS", &driver)
        .output()
        .unwrap();
    assert_eq!(report(reused)["installed"], json!([]));
    assert!(!other.path().join("aiv-libs").exists());
    let bundle = Command::new(&binary)
        .arg("bundle")
        .arg(task)
        .arg("--out")
        .arg(project.path().join("service"))
        .env_remove("ERL_LIBS")
        .output()
        .unwrap();
    assert!(bundle.status.success(), "{bundle:?}");
    fs::write(driver.join("unlisted"), "unexpected").unwrap();
    assert!(!prepare(&binary, task, false).status.success());
    fs::write(adapters.join("decimal/NOTICE"), "changed").unwrap();
    assert!(!prepare(&binary, project.path(), false).status.success());
}
