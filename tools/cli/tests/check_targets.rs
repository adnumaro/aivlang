//! check-targets without a Linux ARM64 to run on. These cases end before any
//! program starts, so they need no Docker, socket or database. The runs on
//! both targets are replayed by bench/arm64/targets/check.sh.
use std::{path::Path, process::Command};

fn check(project: &str, cases: &str) -> std::process::Output {
    let root = Path::new("../..");
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("check-targets")
        .arg(root.join(project))
        .arg("--cases")
        .arg(root.join(cases))
        .output()
        .unwrap();
    assert!(!root.join(project).join("build").exists());
    out
}

#[cfg(not(feature = "native"))]
#[test]
fn the_console_and_server_kits_have_no_such_command() {
    let out = check(
        "bench/arm64/targets/edges",
        "bench/arm64/targets/edges.json",
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("check-targets"));
}

#[cfg(feature = "native")]
mod native {
    use super::check;
    use serde_json::Value;
    use std::{path::Path, process::Command};

    fn refused(project: &str, cases: &str, code: &str) -> Value {
        let out = check(project, cases);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        let error: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(error["code"], code, "{error}");
        error
    }

    #[test]
    fn a_pattern_escape_in_a_literal_is_refused_where_it_is_written() {
        let error = refused(
            "bench/arm64/targets/refused",
            "bench/arm64/targets/refused.json",
            "N005",
        );
        assert_eq!(error["file"], "src/rule.aivl");
        assert_eq!(error["line"], 1);
    }

    #[test]
    fn equality_inside_a_generic_helper_is_refused_by_the_native_emitter() {
        let error = refused(
            "bench/escapes/rule/wanted_listed",
            "bench/escapes/rule/own_urgent.json",
            "N003",
        );
        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .starts_with("project.member")
        );
    }

    /// Build for both targets with a program named docker that exits 1 and never
    /// runs the entry. Linux ARM64 runs the entry itself and asks no runner.
    #[cfg(all(unix, not(all(target_os = "linux", target_arch = "aarch64"))))]
    fn without_a_runner(project: &Path) -> Value {
        let dir = tempfile::tempdir().unwrap();
        let fails = ["/usr/bin/false", "/bin/false"];
        let fails = fails.iter().find(|p| Path::new(p).exists()).unwrap();
        std::os::unix::fs::symlink(fails, dir.path().join("docker")).unwrap();
        let path = format!(
            "{}:{}",
            dir.path().display(),
            std::env::var("PATH").unwrap()
        );
        let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
            .arg("check-targets")
            .arg(project)
            .args(["--cases", "../../bench/escapes/targets/plain.json"])
            .env("PATH", path)
            .output()
            .unwrap();
        serde_json::from_slice(&out.stderr).unwrap()
    }

    #[cfg(all(unix, not(all(target_os = "linux", target_arch = "aarch64"))))]
    #[test]
    fn a_runner_that_never_starts_the_program_is_not_the_rule_stopping() {
        let error = without_a_runner(Path::new("../../bench/escapes/targets"));
        assert_eq!(error["code"], "N007", "{error}");
    }

    /// The generated modules must not take a name from the project. N007 means
    /// that the program was built.
    #[cfg(all(unix, not(all(target_os = "linux", target_arch = "aarch64"))))]
    #[test]
    fn a_project_module_may_have_any_name() {
        let root = Path::new("../../bench/escapes/targets");
        let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap();
        for name in ["text", "console", "aiv_targets0", "lib/aiv_writer0"] {
            let last = name.rsplit('/').next().unwrap();
            let project = tempfile::tempdir().unwrap();
            let write = |file: &str, text: String| {
                let path = project.path().join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            };
            let config =
                read("aiv.toml").replace("[modules.domain]", &format!("[modules.{name:?}]"));
            write(
                "aiv.toml",
                config.replace("\"domain\"", &format!("{name:?}")),
            );
            write(&format!("src/{name}.aivl"), read("src/domain.aivl"));
            let rule = read("src/project.aivl").replace("domain.", &format!("{last}."));
            write("src/project.aivl", rule);
            let error = without_a_runner(project.path());
            assert_eq!(error["code"], "N007", "{name} · {error}");
        }
    }

    #[test]
    fn a_case_value_of_the_wrong_type_never_reaches_a_compiler() {
        let cases = tempfile::NamedTempFile::new().unwrap();
        let text = include_str!("../../../bench/arm64/targets/edges.json");
        let wrong = text.replacen("\"units\": 2,", "\"units\": \"two\",", 1);
        assert_ne!(text, wrong);
        std::fs::write(cases.path(), wrong).unwrap();
        let error = refused(
            "bench/arm64/targets/edges",
            cases.path().to_str().unwrap(),
            "K001",
        );
        assert_eq!(
            error["message"],
            "rule.affordable · a small order · order does not match its Aiv type."
        );
    }
}
