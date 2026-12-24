//! A checked web service without local credentials or generated host code.
use crate::{Diagnostic, MANIFEST, project, teach};
use aiv_transition::{show::{self, Name}, shown};
use std::{fs, io::Write, path::Path};

const WEB: &str = r#"[encryption]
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

const DOMAIN: &str = "Status = Open | Done
Task(title String, status Status, effort Int, notes String)
Estimate(hours_per_day Int)
Plan(days Int, completed Bool)
InvalidCapacity(field String)
";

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

/// What lets git ask the Kit about a form, once a clone names the commands.
pub(crate) const ATTRIBUTES: &str = "*.aivf diff=aiv merge=aiv\n";

const COMMON: &[(&str, &str)] = &[
    (
        ".gitignore",
        "/build/\n.env\n.env.*\n*.curl\nidentity.json\nerl_crash.dump\n",
    ),
    (".gitattributes", ATTRIBUTES),
    ("AGENTS.md", teach::BOOTSTRAP),
    ("CLAUDE.md", "@AGENTS.md\n"),
    ("GEMINI.md", "@AGENTS.md\n"),
];

pub(crate) fn web(path: &Path, profile: Profile) -> Result<(), Diagnostic> {
    let (files, kinds, message) = match profile {
        Profile::Tasks => (
            FILES,
            &["a web service"][..],
            "Created a task service. Inside the project, run aivk prepare then aivk dev. Use aivk inspect --web for the API.",
        ),
        Profile::Records => (
            RECORDS,
            &["records with roles"][..],
            "Created a record service. Inside the project, run aivk prepare then aivk dev. Use aivk inspect --web for the API.",
        ),
        Profile::Ui => (
            EDITOR,
            &["a web service", "a page that the server draws"][..],
            "Created a server-rendered Aiv UI editor. Inside the project, run aivk prepare --plan to confirm the server Kit needs no optional components. Review the routes with aivk inspect --web. Serving requires HTTPS, PostgreSQL and active grants.",
        ),
    };
    install(path, files)?;
    let lessons = teach::first(kinds);
    show::say(shown![message, " Its lessons: ", Name(&lessons)]);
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
