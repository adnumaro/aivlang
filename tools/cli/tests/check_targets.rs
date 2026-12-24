//! check-targets without a Linux ARM64 to run on. These cases end before any
//! program starts, so they need no Docker, socket or database. The runs on
//! both targets are replayed by bench/arm64/targets/check.sh.
mod projects;
use std::{fs, path::Path, process::Command};

/// How many files a build left. The Kit keeps its record of the last check there too.
fn left(root: &Path) -> usize {
    let Ok(files) = fs::read_dir(root.join("build")) else {
        return 0;
    };
    let names = files.map(|file| file.unwrap().file_name());
    names.filter(|name| name != ".checked").count()
}

fn check(project: &str, cases: &str) -> std::process::Output {
    let root = Path::new("../..");
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("check-targets")
        .arg(root.join(project))
        .arg("--cases")
        .arg(root.join(cases))
        .output()
        .unwrap();
    assert_eq!(left(&root.join(project)), 0);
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
    use super::{check, projects};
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

    const ORDERS: &str = "../../bench/escapes/orders";

    /// Generate and build every case with a program named docker that exits 1
    /// and never runs one. N007 then means that nothing before it failed. Linux
    /// ARM64 runs the programs itself and asks no runner.
    #[cfg(all(unix, not(all(target_os = "linux", target_arch = "aarch64"))))]
    fn without_a_runner(project: &Path, cases: &Path) -> Value {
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
            .arg("--cases")
            .arg(cases)
            .env("PATH", path)
            .output()
            .unwrap();
        serde_json::from_slice(&out.stderr).unwrap()
    }

    #[cfg(all(unix, not(all(target_os = "linux", target_arch = "aarch64"))))]
    #[test]
    fn a_runner_that_never_starts_the_program_is_not_the_rule_stopping() {
        let project = Path::new("../../bench/escapes/targets");
        let error = without_a_runner(project, &project.join("plain.json"));
        assert_eq!(error["code"], "N007", "{error}");
        let said = error["message"].as_str().unwrap();
        assert!(said.starts_with("No program ran. "), "{said}");
    }

    /// Guards the names that the check gives its own modules. The third one
    /// fails on c6eecb1, which had a fixed name. The last one fails when the
    /// check no longer looks for a free prefix. This test passes on c8bda64,
    /// where two names of the project clashed with each other. For that see
    /// modules_and_types_may_share_a_last_name.
    #[cfg(all(unix, not(all(target_os = "linux", target_arch = "aarch64"))))]
    #[test]
    fn a_project_module_may_have_any_name() {
        let root = Path::new("../../bench/escapes/targets");
        let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap();
        for name in [
            "text",
            "console",
            "lib/aiv_targets_writer",
            "lib/aiv_writer0",
            "aiv0_w0_0",
        ] {
            let project = tempfile::tempdir().unwrap();
            let write = |file: &str, text: String| {
                let path = project.path().join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            };
            let config = read("aiv.toml");
            let config = config.replace("[modules.domain]", &format!("[modules.{name:?}]"));
            write(
                "aiv.toml",
                config.replace("\"domain\"", &format!("{name:?}")),
            );
            write(&format!("src/{name}.aivl"), read("src/domain.aivl"));
            write("src/project.aivl", read("src/project.aivl"));
            projects::copy(&root.join("contracts"), &project.path().join("contracts"));
            let error = without_a_runner(project.path(), &root.join("plain.json"));
            assert_eq!(error["code"], "N007", "{name} · {error}");
        }
    }

    /// The rule and its types share a last name. In the second project so do
    /// two types, and one holds the other. P008 keeps them out of one module, so
    /// a part stands between them.
    #[cfg(all(unix, not(all(target_os = "linux", target_arch = "aarch64"))))]
    #[test]
    fn modules_and_types_may_share_a_last_name() {
        let shop = Path::new("../../bench/escapes/shop");
        let error = without_a_runner(shop, &shop.join("one.json"));
        assert_eq!(error["code"], "N007", "{error}");

        let twins = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &str| {
            let path = twins.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let config = std::fs::read_to_string(shop.join("aiv.toml")).unwrap();
        let config = config.replace(
            "[modules.\"lib/project\"]\nexports = []\n",
            "[modules.\"lib/project\"]\nexports = []\nimports = [\"part/project\"]\n[modules.\"part/project\"]\nexports = []\nimports = [\"base/project\"]\n[modules.\"base/project\"]\nexports = []\n",
        );
        write("aiv.toml", &config);
        write("src/app.aivl", "main!Print = print(\"never started\")\n");
        write("src/base/project.aivl", "Order(units Int)\n");
        write(
            "src/lib/project.aivl",
            "Order(buyer String, parts List(Part))\n",
        );
        write("src/part/project.aivl", "Part(order Order)\n");
        write(
            "src/shop/project.aivl",
            "fits order Order = order.buyer != \"\"\n",
        );
        write(
            "cases.json",
            r#"[{"operation":"shop/project.fits","actor":"order.buyer","cases":[{"name":"both","actor":"ana","given":{"order":{"parts":[{"order":{"units":1}}]}},"expect":true}]}]"#,
        );
        let error = without_a_runner(twins.path(), &twins.path().join("cases.json"));
        assert_eq!(error["code"], "N007", "{error}");
    }

    /// The rule takes a list of any length, so the check must too.
    #[cfg(all(unix, not(all(target_os = "linux", target_arch = "aarch64"))))]
    #[test]
    fn a_long_input_is_no_limit_of_the_check() {
        let error = without_a_runner(Path::new(ORDERS), &Path::new(ORDERS).join("many.json"));
        assert_eq!(error["code"], "N007", "{error}");
    }

    /// These shapes need every form that the check can write.
    #[cfg(all(unix, not(all(target_os = "linux", target_arch = "aarch64"))))]
    #[test]
    fn every_shape_gets_modules_that_check() {
        let root = Path::new("../../bench/arm64/targets");
        let error = without_a_runner(&root.join("shapes"), &root.join("shapes.json"));
        assert_eq!(error["code"], "N007", "{error}");

        let project = tempfile::tempdir().unwrap();
        let write = |file: &str, text: &str| std::fs::write(project.path().join(file), text);
        std::fs::create_dir(project.path().join("src")).unwrap();
        write(
            "aiv.toml",
            "entry = 'app'\n[modules.app]\nexports = ['main']\nimports = ['aiv/console']\ngrants = ['Print']\n[modules.rule]\nexports = ['fits']\nimports = ['domain']\n[modules.domain]\n",
        )
        .unwrap();
        write("src/app.aivl", "main!Print = print(\"never started\")\n").unwrap();
        write(
            "src/domain.aivl",
            "Order(buyer String, rows List(List(Int)))\n",
        )
        .unwrap();
        write(
            "src/rule.aivl",
            "fits order Order last = case last\n  Ok(n) -> n > 1 && order.buyer != \"\"\n  Error(Nil) -> False\n",
        )
        .unwrap();
        let long = serde_json::json!((0..130).collect::<Vec<_>>());
        let inputs = [
            serde_json::json!({"last":3,"order":{"rows":[long, [], [1]]}}),
            serde_json::json!({"last":null,"order":{"rows":[]}}),
        ];
        let cases: Vec<_> = inputs
            .iter()
            .enumerate()
            .map(|(i, given)| {
                serde_json::json!({"name":format!("{i}"),"actor":"ana","given":given,"expect":true})
            })
            .collect();
        let suite =
            serde_json::json!([{"operation":"rule.fits","actor":"order.buyer","cases":cases}]);
        write("cases.json", &suite.to_string()).unwrap();
        let error = without_a_runner(project.path(), &project.path().join("cases.json"));
        assert_eq!(error["code"], "N007", "{error}");
    }

    fn orders(units: &[&str]) -> tempfile::NamedTempFile {
        let cases = units.iter().enumerate().map(|(i, units)| {
            format!(
                r#"{{"name":"case {i}","actor":"ana","given":{{"order":{{"units":{units}}}}},"expect":true}}"#
            )
        });
        let cases = cases.collect::<Vec<_>>().join(",");
        let file = tempfile::NamedTempFile::new().unwrap();
        let text =
            format!(r#"[{{"operation":"rule.fits","actor":"order.buyer","cases":[{cases}]}}]"#);
        std::fs::write(file.path(), text).unwrap();
        file
    }

    /// One case has a value of the wrong type and one a number that ARM64 has
    /// no room for. The others are still generated, built and sent to a runner.
    #[cfg(all(unix, not(all(target_os = "linux", target_arch = "aarch64"))))]
    #[test]
    fn a_case_that_cannot_be_built_takes_no_other_with_it() {
        let cases = orders(&["[1]", "[\"x\"]", "[18446744073709551615]", "[2]"]);
        let error = without_a_runner(Path::new(ORDERS), cases.path());
        assert_eq!(error["code"], "N008", "{error}");
        assert_eq!(error["details"]["results"].as_array().unwrap().len(), 4);
        let rows = error["details"]["unfinished"].as_array().unwrap();
        let codes: Vec<_> = rows.iter().map(|row| &row["error"]["code"]).collect();
        assert_eq!(codes, ["N007", "K001", "N003", "N007"], "{error}");
    }

    #[test]
    fn a_case_value_of_the_wrong_type_never_reaches_a_compiler() {
        let cases = orders(&["[\"x\"]"]);
        let error = refused(
            "bench/escapes/orders",
            cases.path().to_str().unwrap(),
            "K001",
        );
        assert_eq!(
            error["message"],
            "rule.fits · case 0 · order does not match its Aiv type."
        );
    }
}
