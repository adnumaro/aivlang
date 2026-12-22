//! A checked web service without local credentials or generated host code.
use aiv_transition::show;
use crate::{Diagnostic, MANIFEST, project, teach};
use std::{fs, io::Write, path::Path};

const WEB: &str = r#"edition = 4

[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_TASKS_KEY"

[postgres]
role = "aiv_tasks"

[access]
member = ["title", "status", "effort"]
owner = ["notes"]

[web]
base = "/tasks"
service = "task"
queries.estimate = ["effort", "status"]
"#;

const DOMAIN: &str = r#"pub type Status { Open Done }
pub type Task { Task(title: String, status: Status, effort: Int, notes: String) }
pub type Estimate { Estimate(hours_per_day: Int) }
pub type Plan { Plan(days: Int, completed: Bool) }
pub type InvalidCapacity { InvalidCapacity(field: String) }
"#;

pub(crate) enum Profile {
    Tasks,
    Records,
    Ui,
}

const EDITOR: &[(&str, &str)] = &[
    (MANIFEST, include_str!("../../../examples/editor/aiv.toml")),
    (
        "src/domain.aivl",
        include_str!("../../../examples/editor/src/domain.aivl"),
    ),
    (
        "src/page.aivl",
        include_str!("../../../examples/editor/src/page.aivl"),
    ),
    (
        "src/screen.aivl",
        include_str!("../../../examples/editor/src/screen.aivl"),
    ),
];

const RECORDS: &[(&str, &str)] = &[
    (MANIFEST, include_str!("../../../examples/records/aiv.toml")),
    (
        "src/domain.aivl",
        include_str!("../../../examples/records/src/domain.aivl"),
    ),
    (
        "src/project.aivl",
        include_str!("../../../examples/records/src/project.aivl"),
    ),
];

const FILES: &[(&str, &str)] = &[
    ("src/domain.aivl", DOMAIN),
    (
        "src/task.aivl",
        include_str!("../../../examples/tasks/src/task.aivl"),
    ),
    (MANIFEST, WEB),
];

const COMMON: &[(&str, &str)] = &[
    (
        ".gitignore",
        "/build/\n.env\n.env.*\n*.curl\nidentity.json\nerl_crash.dump\n",
    ),
    ("AGENTS.md", teach::BOOTSTRAP),
    ("CLAUDE.md", "@AGENTS.md\n"),
    ("GEMINI.md", "@AGENTS.md\n"),
];

pub(crate) fn web(path: &Path, edition: u8, profile: Profile) -> Result<(), Diagnostic> {
    if !matches!(edition, 4 | 5) {
        return Err(Diagnostic::project(
            "A000",
            "The web starter requires edition 4 or 5. Omit --edition to use 4.",
        ));
    }
    let (files, domain, message) = match profile {
        Profile::Tasks => (
            FILES,
            include_str!("starter/edition5/domain/tasks.aivl"),
            "Created a task service. Inside the project, run aivk prepare then aivk dev. Use aivk inspect --web for the API.",
        ),
        Profile::Records => (
            RECORDS,
            include_str!("starter/edition5/domain/records.aivl"),
            "Created a record service. Inside the project, run aivk prepare then aivk dev. For the rules, use aivk teach --records=context or aivk inspect --web.",
        ),
        Profile::Ui => (
            EDITOR,
            include_str!("starter/edition5/domain/editor.aivl"),
            "Created a server-rendered Aiv UI editor. Inside the project, run aivk prepare --plan to confirm the server Kit needs no optional components. Review the routes with aivk inspect --web. Serving requires HTTPS, PostgreSQL and active grants.",
        ),
    };
    if edition == 5 {
        // Keep distinct, compilable source templates for each grammar.
        // Share the policy and the checked installation path.
        let manifest = files
            .iter()
            .find(|(name, _)| *name == MANIFEST)
            .expect("starter manifest")
            .1
            .replacen("edition = 4", "edition = 5", 1);
        let mut candidate = files.to_vec();
        for (name, source) in &mut candidate {
            *source = match *name {
                MANIFEST => &manifest,
                "src/domain.aivl" => domain,
                "src/task.aivl" => include_str!("starter/edition5/task.aivl"),
                "src/project.aivl" => include_str!("starter/edition5/project.aivl"),
                "src/page.aivl" => include_str!("starter/edition5/page.aivl"),
                "src/screen.aivl" => include_str!("starter/edition5/screen.aivl"),
                _ => *source,
            };
        }
        install(path, &candidate)?;
    } else {
        install(path, files)?;
    }
    show::say(message.into());
    Ok(())
}

fn install(root: &Path, files: &[(&str, &str)]) -> Result<(), Diagnostic> {
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut dir, 0o700);
    dir.create(root).map_err(|e| {
        Diagnostic::project("IO02", format!("Could not create {} · {e}", root.display()))
    })?;
    let src = root.join("src");
    if let Err(error) = fs::create_dir(&src) {
        let _ = fs::remove_dir(root);
        return Err(error.into());
    }
    let mut installed = Vec::new();
    let result = (|| {
        for (name, contents) in files.iter().chain(COMMON) {
            let path = root.join(name);
            let mut file = fs::File::create_new(&path)?;
            installed.push(path);
            file.write_all(contents.as_bytes())?;
        }
        project::check(root, &mut project::load(root)?)?;
        Ok(())
    })();
    if result.is_err() {
        // Never recursively remove a destination another process may have used.
        for path in installed.iter().rev() {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(src);
        let _ = fs::remove_dir(root);
    }
    result
}

#[test]
fn failed_writes_and_invalid_templates_leave_no_partial_project() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("app");
    let mut duplicate = FILES.to_vec();
    duplicate.push((MANIFEST, ""));
    assert_eq!(install(&root, &duplicate).unwrap_err().code, "IO01");
    assert!(!root.exists());
    let mut invalid = FILES.to_vec();
    invalid[0].1 = "broken syntax";
    assert!(install(&root, &invalid).is_err());
    assert!(!root.exists());
}
