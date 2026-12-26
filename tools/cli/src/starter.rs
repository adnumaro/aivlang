//! A checked web service without local credentials or generated host code.
use crate::{Diagnostic, MANIFEST, contract, project, teach};
use aiv_transition::{
    form::lower::Forms,
    show::{self, Name},
    shown,
};
use std::{fs, io::Write, path::Path};

const WEB: &str = r#"entry = "task"

[encryption]
cipher = "aes-256-gcm"
key_id = "v1"
key_env = "AIV_TASKS_KEY"

[postgres]
role = "aiv_tasks"
"#;

/// The forms of each service by their names, with what somebody would fill in.
type Filled = &'static [(&'static str, &'static [&'static str])];

const HELLO_FORMS: Filled = &[(
    "modules/main",
    &["exports=main", "imports=aiv/console", "grants=Print"],
)];

const TASK_FORMS: Filled = &[
    ("modules/domain", &["exports=none"]),
    ("modules/task", &["exports=main, estimate", "imports=aiv/tx, domain"]),
    ("access/task", &["title=member", "status=member", "effort=member"]),
    ("web/tasks", &["list=false"]),
    ("queries/estimate", &["operation=task.estimate", "reads=effort, status"]),
];

const RECORD_FORMS: Filled = &[
    ("modules/domain", &["exports=none"]),
    ("modules/project", &["exports=main, create, edit, approve", "imports=domain"]),
    ("access/project", &["archived=editor", "quota=editor", "closes_at=editor"]),
    ("web/projects", &["list=false"]),
    (
        "records/tasks",
        &[
            "create=project.create",
            "write=editor",
            "update=approve project.approve, edit project.edit",
            "capacity=quota",
        ],
    ),
];

const EDITOR_FORMS: Filled = &[
    ("modules/domain", &["exports=none"]),
    ("modules/page", &["exports=main", "imports=aiv/text, aiv/tx, domain"]),
    ("modules/screen", &["exports=view, update", "imports=domain, aiv/ui"]),
    ("access/page", &["title=member", "body=member", "stage=member"]),
    ("web/pages", &["list=false"]),
    (
        "pages/pages",
        &["view=screen.view", "update=screen.update", "shared=true", "multiline=body"],
    ),
];

fn forms(filled: Filled) -> Forms {
    let form = |(whole, values): &(&str, &[&str])| {
        let values: Vec<_> = values.iter().map(|value| (*value).to_owned()).collect();
        contract::begun(whole, &values)
    };
    filled.iter().map(form).collect()
}

const DOMAIN: &str = "Status = Open | Done
Task(title String, status Status, effort Int, notes String)
Estimate(hours_per_day Int)
Plan(days Int, completed Bool)
InvalidCapacity(field String)
";

/// The contract of the program that aivk new writes.
pub(crate) fn hello(root: &Path) -> Result<(), Diagnostic> {
    contract::plant(root, &forms(HELLO_FORMS)).map(drop)
}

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
    let (files, own, kinds, message) = match profile {
        Profile::Tasks => (
            FILES,
            TASK_FORMS,
            &["a web service"][..],
            "Created a task service. Inside the project, run aivk prepare then aivk dev. Use aivk inspect --web for the API.",
        ),
        Profile::Records => (
            RECORDS,
            RECORD_FORMS,
            &["records with roles"][..],
            "Created a record service. Inside the project, run aivk prepare then aivk dev. Use aivk inspect --web for the API.",
        ),
        Profile::Ui => (
            EDITOR,
            EDITOR_FORMS,
            &["a web service", "a page that the server draws"][..],
            "Created a server-rendered Aiv UI editor. Inside the project, run aivk prepare --plan to confirm the server Kit needs no optional components. Review the routes with aivk inspect --web. Serving requires HTTPS, PostgreSQL and active grants.",
        ),
    };
    install(path, files, own)?;
    let lessons = teach::first(kinds);
    show::say(shown![message, " Its lessons: ", Name(&lessons)]);
    Ok(())
}

fn install(root: &Path, files: &[(&str, &str)], own: Filled) -> Result<(), Diagnostic> {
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
        installed.extend(contract::plant(root, &forms(own))?);
        project::check(root, &mut project::load(root)?)?;
        Ok(())
    })();
    if result.is_err() {
        // Never recursively remove a destination another process may have used.
        for path in installed.iter().rev() {
            let _ = fs::remove_file(path);
        }
        let contracts = root.join("contracts");
        for (whole, _) in own {
            let folder = whole.split('/').next().unwrap_or_default();
            let _ = fs::remove_dir(contracts.join(folder));
        }
        let _ = fs::remove_dir(contracts);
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
    assert_eq!(install(&root, &duplicate, TASK_FORMS).unwrap_err().code, "IO01");
    assert!(!root.exists());
    let mut invalid = FILES.to_vec();
    invalid[0].1 = "broken syntax";
    assert!(install(&root, &invalid, TASK_FORMS).is_err());
    assert!(!root.exists());
}
