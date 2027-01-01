//! Verify the instructions an author receives from the installed compiler.
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

mod projects;

fn run(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

fn success(root: &Path, args: &[&str]) -> String {
    let out = run(root, args);
    assert!(out.status.success(), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn teaching(root: &Path, args: &[&str], operation: Option<&str>) -> String {
    let text = success(root, args);
    let result: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(result["ok"], true);
    assert_eq!(result["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        result.get("operation").unwrap(),
        &serde_json::json!(operation)
    );
    assert!(result.get("source").is_none());
    result["markdown"].as_str().unwrap().to_string()
}

fn rejected(root: &Path, args: &[&str], code: &str) -> Value {
    let out = run(root, args);
    assert!(!out.status.success(), "{out:?}");
    assert!(out.stdout.is_empty(), "{out:?}");
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["ok"], false);
    assert_eq!(error["code"], code, "{error}");
    error
}

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &"entry='app'\n[modules.app]\nexports=['main']\nimports=['aiv/dict','aiv/console']\ngrants=['Print']\n");
    fs::write(root.join("src/app.aivl"), source).unwrap();
    dir
}

#[test]
fn index_only_lists_selectors_without_loading_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let intro = success(dir.path(), &["teach"]);
    assert_eq!(teaching(dir.path(), &["teach", "--json"], None), intro);
    // Every author pays for these lines at every start.
    let size = tiktoken_rs::o200k_base_singleton().encode_ordinary(&intro).len();
    assert!(size <= 331, "{size} {intro}");
    // An author who has not read the rules meets them as refusals.
    assert!(intro.contains("aivk teach --syntax --library:\nevery program: syntax library · "));
    let rules = success(dir.path(), &["teach", "--syntax"]);
    let chain = "One call is f(x). If the first argument of a call is a call too, write a chain: ";
    assert!(rules.starts_with(chain), "{rules}");
    assert!(rules.contains("show!Print text = print(text)"), "{rules}");
    for required in [
        "function",
        "related",
        "documents",
        "repartition",
        "shards",
        "postgres",
        "rebalance",
        "collaborate",
        "matching",
        "conditions",
        "loops",
        "field",
        "MODULE.FUNCTION",
        "error CODE",
    ] {
        assert!(intro.contains(required), "{intro}");
    }
    // Each lesson has one place, and each name in the list has a lesson.
    let mut listed = Vec::new();
    for line in intro.lines().skip_while(|line| !line.starts_with("every program: ")) {
        let (_, names) = line.split_once(": ").unwrap();
        listed.extend(names.split_whitespace().filter(|name| *name != "·"));
    }
    listed.sort();
    let help = success(dir.path(), &["teach", "--help"]);
    let flags = help.lines().filter_map(|line| line.trim_start().strip_prefix("--"));
    let mut lessons: Vec<_> = flags
        .map(|flag| flag.split([' ', '[']).next().unwrap())
        .filter(|name| !["error", "reference", "bootstrap", "gleam", "json"].contains(name))
        .collect();
    lessons.sort();
    let names: Vec<_> = listed.iter().map(|name| name.split('[').next().unwrap()).collect();
    assert_eq!(names, lessons);
    let (_, parts) = intro.split_once("records[=").unwrap();
    let parts = format!("--records={}", parts.split_once(']').unwrap().0);
    assert_eq!(success(dir.path(), &["teach", &parts]), success(dir.path(), &["teach", "--records"]));
    let matching = success(dir.path(), &["teach", "--matching"]);
    assert_eq!(matching, "first xs = case xs\n  [] -> 0\n  [x, .._] -> x\n");
    assert!(success(dir.path(), &["teach", "--error", "P006"]).contains("align"));
    let style = success(dir.path(), &["teach", "--error", "P007"]);
    assert!(style.contains("f(x)") && !style.contains("dition"));
    let equation = success(dir.path(), &["teach", "--error", "P003"]);
    assert!(equation.contains("show!Print text = print(text)"));
    let effect = success(dir.path(), &["teach", "--error", "E201"]);
    assert!(effect.contains("attach it to its name, as in show!Print text = print(text)"));
    // Each path starts somewhere else, so each help says which call it means and why.
    assert!(effect.contains("remove the last call of the path in the message. The path starts at the exported function, and its last call is where the effect comes from."));
    assert!(effect.contains("the words \"public contract\" or \"conditional store\", that is the call to the function before them"));
    assert!(effect.contains("aivk fill changes only the body, so with it, use an operation without that effect"));
    let unknown = success(dir.path(), &["teach", "--error", "E204"]);
    assert!(unknown.contains("does not know the effects"));
    let notice = success(dir.path(), &["teach", "--error", "E208"]);
    assert!(notice.contains("The program is accepted"));
    assert!(notice.contains("The Kit asks once, and never about a new function or in aivk single."));
    assert!(notice.contains("Is the effect intended in all of them? If it is, do nothing: aivk build writes it in the headers. You can also write it there yourself."));
    assert!(notice.contains("The message shows the calls that lead to the effect, and the other functions that now have it. "));
    assert!(notice.contains("If not, remove the first of these calls, in which the private function gets the effect."));
    assert!(success(dir.path(), &["teach", "--error", "D002"]).contains("FitsInput(party Party, room Room)"));
    assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
}

/// The library is one lesson, asked by module.
#[test]
fn the_library_lists_its_modules_and_prints_the_functions_of_those_named() {
    let dir = tempfile::tempdir().unwrap();
    let ask = |args: &[&str]| success(dir.path(), args);
    let list = ask(&["teach", "--library"]);
    for line in ["dict · finds a value by its key", "store/name · ", "list · counts"] {
        assert!(list.contains(&format!("\n{line}")), "{list}");
    }
    let add = |entries: &str| {
        format!("If the contract should allow it: aivk form modules/MODULE {entries}\n")
    };
    let dict = ask(&["teach", "--library=dict"]);
    let (first, rest) = dict.split_once('\n').unwrap();
    assert!(first.starts_with("aiv/dict · ") && first.ends_with(" See --dict"), "{dict}");
    assert_eq!(
        rest,
        format!(
            "dict.delete(Dict(a,b),a)->Dict(a,b)\ndict.get(Dict(a,b),a)->Result(b,Nil)\ndict.insert(Dict(a,b),a,b)->Dict(a,b)\ndict.new->Dict(a,b)\ndict.size(Dict(a,b))->Int\n{}",
            add("imports+=aiv/dict")
        )
    );
    assert_eq!(ask(&["teach", "--library=aiv/dict"]), dict);
    let two = ask(&["teach", "--library=clock,outbound"]);
    assert!(two.contains("\nclock.now()->Int!Clock\naiv/outbound · "), "{two}");
    assert!(two.contains("\nReason = Denied | "), "{two}");
    assert!(two.ends_with(&add("imports+=aiv/clock imports+=aiv/outbound")), "{two}");
    // A store has the name that its project gives it.
    let store = ask(&["teach", "--library=store/pages"]);
    assert!(store.contains("\npages.get(") && store.contains("!Read<pages>\n"), "{store}");
    let loops = ask(&["teach", "--loops=list"]);
    assert_eq!(ask(&["teach", "--loops=list", "--library=dict"]), format!("{loops}{dict}"));
}

/// The rules of the syntax were left out beside another topic.
#[test]
fn the_syntax_combines_with_other_topics() {
    let dir = tempfile::tempdir().unwrap();
    let ask = |args: &[&str]| success(dir.path(), args);
    let (syntax, loops) = (ask(&["teach", "--syntax"]), ask(&["teach", "--loops"]));
    assert_eq!(ask(&["teach", "--syntax", "--loops"]), format!("{syntax}{loops}"));
    assert_eq!(ask(&["teach", "--loops", "--syntax"]), format!("{loops}{syntax}"));
}

#[test]
fn storage_lessons_stay_separate_and_predict_the_document_owner() {
    let dir = projects::example("documents");
    let root = dir.path();
    let placement = success(root, &["teach", "--shards"]);
    let pg = success(root, &["teach", "--postgres"]);
    assert!(pg.contains("AIV_PG_CA_FILE") && pg.contains("TLS"));
    assert!(!placement.contains("AIV_PG_CA_FILE") && !pg.contains("--shards"));
    let split = success(root, &["teach", "--repartition"]);
    assert_eq!(
        success(root, &["teach", "--shards", "--repartition"]),
        format!("{placement}{split}")
    );
    assert!(split.contains("--expect-documents") && !split.contains("AIV_DATABASE_URL_EAST"));
    assert!(placement.contains("AIV_DATABASE_URL_WEST") && !placement.contains("--rollback"));
    let line = placement.lines().nth(1).unwrap();
    projects::edit(root, "aiv.toml", "[postgres]", &format!("[postgres]\n{line}"));
    #[cfg(not(feature = "server"))]
    {
        let out = run(
            root,
            &["placement", "--postgres", "studio", "--key", "harbour"],
        );
        assert!(!out.status.success(), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("X107"));
    }
    #[cfg(feature = "server")]
    for (key, node) in [("harbour", "east"), ("coast", "west")] {
        let out = success(root, &["placement", "--postgres", "studio", "--key", key]);
        let report: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(report["shard"], node);
        assert!(!out.contains(key));
    }
    let lesson = success(root, &["teach", "--rebalance"]);
    assert!(lesson.contains("--watch-seconds") && !lesson.contains("rollback"));
    let flag = lesson.lines().nth(1).unwrap();
    let path = root.join("aiv.toml");
    let fixed = fs::read_to_string(&path).unwrap();
    let mobile = fixed.replace("[postgres]", &format!("[postgres]\n{flag}"));
    fs::write(&path, &mobile).unwrap();
    #[cfg(feature = "server")]
    {
        let placement = success(
            root,
            &["placement", "--postgres", "studio", "--key", "coast"],
        );
        assert_eq!(
            serde_json::from_str::<Value>(&placement).unwrap()["scope"],
            "initial"
        );
    }
    fs::write(&path, mobile.replace(line, "")).unwrap();
    let output = run(root, &["check"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("H001"));
}

#[test]
fn web_lifecycle_cards_are_separate_and_composable() {
    let dir = tempfile::tempdir().unwrap();
    let read = |args: &[&str]| success(dir.path(), args);
    let starter = read(&["teach", "--starter"]);
    assert!(starter.starts_with("aivk new app --web\naivk prepare app\naivk dev app\n"));
    assert!(!starter.contains("bundle") && !starter.contains("collection"));
    let pages = read(&["teach", "--collection"]);
    assert!(pages.contains("list=true") && !pages.contains("aivk dev"));
    assert!(pages.contains("--collaborate"));
    let related = read(&["teach", "--related"]);
    assert!(related.contains("refs='plan plans'"));
    assert!(!related.contains("presence") && !related.contains("document="));
    assert_eq!(
        read(&["teach", "--collection", "--related"]),
        format!("{pages}{related}")
    );
    let archive = read(&["teach", "--bundle"]);
    assert!(archive.starts_with("aivk bundle app --out dist\n"));
    let beam = read(&["teach", "--beam"]);
    assert!(beam.contains("@external") && !beam.contains("PostgreSQL"));
    assert_eq!(
        read(&[
            "teach",
            "--collection",
            "--starter",
            "--bundle",
            "--beam",
            "--starter"
        ]),
        format!("{pages}{starter}{archive}{beam}")
    );
}

#[test]
fn the_web_hint_stays_short() {
    let dir = tempfile::tempdir().unwrap();
    let current = success(dir.path(), &["teach", "--web"]);
    for (encoder, expected) in [
        (tiktoken_rs::o200k_base_singleton(), 76),
        (tiktoken_rs::cl100k_base_singleton(), 75),
    ] {
        assert_eq!(encoder.encode_ordinary(&current).len(), expected);
    }
}

/// The lesson about a service: its aiv.toml, and the rest after the line "The forms:".
fn service(root: &Path) -> (String, String) {
    let lesson = success(root, &["teach", "--service"]);
    let (config, rest) = lesson.split_once("The forms:\n").unwrap();
    let config = config.strip_prefix("aiv.toml, without an entry:\n").unwrap();
    (config.into(), rest.into())
}

/// The configuration of a program about the record Project, which `main` judges.
fn record_service(root: &Path) {
    let (config, _) = service(root);
    let modules = "[modules.project]\nexports=['main']\nimports=['domain']\ncalls=[]\n[modules.domain]\nexports=[]\n";
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &format!("{modules}{config}"));
}

/// Run each command of a lesson about forms, as an author would.
fn fill(root: &Path, forms: &str) {
    let commands = forms.lines().filter(|line| line.starts_with("aivk form "));
    assert!(commands.map(|line| projects::command(root, line)).count() > 0);
}

#[test]
fn collaboration_card_declares_rooms_and_edits_a_related_list() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let lesson = teaching(root, &["teach", "--collaborate", "--json"], None);
    let (forms, usage) = lesson.split_once("\n\n").unwrap();
    record_service(root);
    fs::write(
        root.join("src/domain.aivl"),
        "Plan(id String)
Team(id String)
Task(id String, plan String, text String)
Project(title String, plans List(Plan), teams List(Team), tasks List(Task))
",
    )
    .unwrap();
    fs::write(
        root.join("src/project.aivl"),
        "main next Project = next.title != \"\"\n",
    )
    .unwrap();
    fill(root, forms);
    let report: Value = serde_json::from_str(&success(root, &["inspect", "--json"])).unwrap();
    let rooms = &report["web"]["collaborate"];
    assert_eq!(rooms["rooms"], serde_json::json!(["plans", "teams"]));
    assert_eq!(rooms["ttl_seconds"], 15);
    assert_eq!(rooms["edit_window"], 16);
    let (_, body) = usage.split_once("POST /projects/{key}/changes\n").unwrap();
    let batch: Value = serde_json::from_str(body.lines().next().unwrap()).unwrap();
    let edit = &batch["changes"][0];
    let list = &report["web"]["collections"][edit["collection"].as_str().unwrap()];
    assert_eq!(list["write"], "editor");
    assert_eq!(list["refs"]["plan"], "plans");
    assert!(edit["edit"].is_string() && edit["set"]["text"].is_string());
    assert!(usage.contains("/plans/{item}/presence") && usage.contains("/plans/{item}/events"));
    assert!(usage.contains("409") && usage.contains("403"));
}

#[test]
fn the_service_card_builds_a_checked_two_module_project() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (config, card) = service(root);
    let (forms, sources) = card.split_once("src/domain.aivl\n").unwrap();
    let web = success(root, &["teach", "--web"]);
    assert!(web.contains("aivk form web/tasks") && web.contains("aivk form queries/estimate"));
    let (domain, service) = sources.split_once("src/item.aivl\n").unwrap();
    let header = "main key next Item prior =";
    assert!(service.starts_with(header));
    for args in [
        vec!["teach", "--transaction"],
        vec!["teach", "--error", "D004"],
    ] {
        assert!(success(root, &args).contains(header));
    }
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &config);
    fs::write(root.join("src/domain.aivl"), domain).unwrap();
    fs::write(root.join("src/item.aivl"), service).unwrap();
    fill(root, forms);
    let schema = success(root, &["inspect", "--web"]);
    let document: Value = serde_json::from_str(&schema).unwrap();
    let add = &document["paths"]["/items/{key}/add"]["post"];
    assert_eq!(add["x-aiv-operation"], "item.add");
    assert!(add["responses"]["422"].is_object());
    assert_eq!(
        success(root, &["discover", "item.add", "--name", "Issue"]),
        "Issue(String)->Issue\n"
    );
    assert!(success(root, &["teach", "--error", "H003"]).contains("--service"));
    assert!(success(root, &["teach", "--error", "H005"]).contains("approved fields"));
}

#[test]
fn selectors_are_additive_in_request_order_and_examples_check_together() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let function = success(root, &["teach", "--function"]);
    assert_eq!(function, "add x y = x + y\n");
    let one = |flag| success(root, &["teach", flag]);
    let guard = one("--conditions=guard");
    let pattern = one("--conditions=case");
    let tail = one("--loops=tail");
    let list = one("--loops=list");
    assert_eq!(one("--conditions"), format!("{guard}{pattern}"));
    let each = one("--loops=each");
    assert_eq!(one("--loops"), format!("{each}{tail}{list}"));
    let card = success(root, &["teach", "--function", "--loops", "--conditions"]);
    assert_eq!(card, format!("{function}{each}{tail}{list}{guard}{pattern}"));
    assert_eq!(
        success(root, &["teach", "--conditions=guard,case", "--loops=tail"]),
        format!("{guard}{pattern}{tail}")
    );
    assert_eq!(
        teaching(
            root,
            &[
                "teach",
                "--loops=list",
                "--conditions=case,guard,case",
                "--function",
                "--loops",
                "--function",
                "--json"
            ],
            None
        ),
        format!("{list}{pattern}{guard}{function}{each}{tail}")
    );
    assert_eq!(
        success(root, &["teach", "--field=bool,raw", "--field=raw,int"]),
        "r@active(False)\nr@id\nr@qty(0)\n"
    );
    success(root, &["new", "sample"]);
    fs::write(
        root.join("sample/src/main.aivl"),
        format!("{}{}", one("--single"), card),
    )
    .unwrap();
    success(root, &["check", "sample", "--json"]);
}

#[test]
fn cards_compose_in_one_checked_module() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &"entry='main'\n[modules.main]\nexports=['main','run']\nimports=['aiv/console','aiv/observe']\ngrants=['Print','Trace']\n");
    let card = success(
        root,
        &[
            "teach",
            "--single",
            "--print",
            "--effect",
            "--trace",
            "--boolean",
            "--payload",
            "--failure",
        ],
    );
    assert!(!card.contains("console.println"));
    fs::write(root.join("src/main.aivl"), card).unwrap();
    success(root, &["check", "--json"]);
    for (op, call, hidden) in [
        ("main.main", "print(String)", "trace("),
        ("main.run", "trace(", "print(String)"),
    ] {
        for args in [&["teach", op][..], &["teach", "--reference", op]] {
            let card = success(root, args);
            assert!(card.contains(call) && !card.contains(hidden), "{card}");
            assert!(!card.contains("console.println") && !card.contains("observe.tap"));
        }
    }
}

/// One name that no lesson has does not take the others with it.
#[test]
fn an_unknown_topic_is_named_and_the_others_are_answered() {
    let dir = tempfile::tempdir().unwrap();
    let ask = |flags: &[&str]| success(dir.path(), &[&["teach"], flags].concat());
    let missing = |names: &str| format!("C001 · There is no lesson {names}. aivk teach lists them all.\n");
    // Authors in a trial asked for names such as imports, fields and case.
    for (asked, known, names) in [
        (
            &["--syntax", "--imports", "--bind", "--fields"][..],
            &["--syntax", "--bind"][..],
            "--imports, --fields",
        ),
        (&["--function", "--variant=named"], &["--function", "--variant"], "--variant=named"),
        (&["--presence", "--case"], &["--presence"], "--case"),
        (&["--conditions=guard,if"], &["--conditions=guard"], "--conditions=if"),
        (&["--loops=while"], &["--loops"], "--loops=while"),
        (&["--library=int,dict"], &["--library=dict"], "--library=int"),
        (&["--library=int"], &["--library"], "--library=int"),
        (&["--unknown"], &[], "--unknown"),
        (&["--ui"], &[], "--ui"),
    ] {
        let out = run(dir.path(), &[&["teach"], asked].concat());
        assert!(!out.status.success(), "{asked:?}");
        assert_eq!(String::from_utf8(out.stdout).unwrap(), ask(known), "{asked:?}");
        assert_eq!(String::from_utf8(out.stderr).unwrap(), missing(names), "{asked:?}");
    }
    // These two were refused together.
    for other in ["--conditions=guard", "--loops"] {
        assert_eq!(ask(&["--branch", other]), ask(&["--branch"]) + &ask(&[other]));
    }
    let out = run(dir.path(), &["teach", "--bind", "--imports", "--json"]);
    assert!(!out.status.success());
    let error: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(error["code"], "C001");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["ok"], false);
    assert_eq!(report["markdown"], ask(&["--bind"]));
    assert_eq!(report["unknown"], serde_json::json!(["--imports"]));
}

/// Each command that takes a module or a function says the same about one that is not there.
#[test]
fn a_missing_module_or_function_has_one_code() {
    let dir = project("main = 1\n");
    for command in ["ticket", "focus", "describe", "teach", "skeleton", "discover"] {
        let args = match command {
            "discover" => &["--from", "x"][..],
            _ => &[],
        };
        let said = |target: &str| {
            let out = run(dir.path(), &[&[command, target, "."], args].concat());
            assert!(!out.status.success(), "{command} {target}");
            let text = String::from_utf8(out.stderr).unwrap();
            assert!(text.contains("C002"), "{command} {target} {text}");
            text
        };
        assert!(said("nowhere.total").contains("The project has no module nowhere."));
        // A skeleton is for a function that is not there yet.
        if command != "skeleton" {
            assert!(said("app.total").contains("app has no function total."));
        }
    }
    let out = run(dir.path(), &["context", "nowhere", "."]);
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.starts_with("C002 · The project has no module nowhere."), "{text}");
}

#[test]
fn mixed_modes_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    for flags in [
        &["--function", "--error", "P003"][..],
        &["--function", "--bootstrap"],
        &["--reference", "--function"],
        &["--worker", "main.main"],
    ] {
        let mut args = vec!["teach"];
        args.extend_from_slice(flags);
        let output = run(dir.path(), &args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            output.stdout.is_empty() && !output.stderr.is_empty(),
            "{args:?}"
        );
    }
}

#[test]
fn one_diagnostic_can_be_explained_without_reading_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let help = teaching(dir.path(), &["teach", "--error", "C003", "--json"], None);
    assert!(
        help.contains("C003") && help.contains("return type"),
        "{help}"
    );
    rejected(dir.path(), &["teach", "--error", "X999", "--json"], "C001");
}

#[test]
fn new_installs_one_bootstrap_and_leaves_existing_instructions_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let bootstrap = success(root, &["teach", "--bootstrap"]);
    assert!(bootstrap.starts_with("Learn Aiv from `aivk teach` before you open its documentation."));
    // Every call of every author in this project carries the text.
    let size = tiktoken_rs::o200k_base_singleton().encode_ordinary(&bootstrap).len();
    assert!(size <= 130, "{size}");
    assert!(bootstrap.contains("aivk fill"));
    // Nobody looks at a page unless its author asks for it.
    assert!(bootstrap.contains("for pages `aivk judge` and `aivk walk`"));
    assert!(bootstrap.contains("aivk discover MODULE.FUNCTION --from arg"));
    assert!(fs::read_dir(root).unwrap().next().is_none());
    let created = success(root, &["new", "sample"]);
    assert_eq!(
        created,
        "Created project in sample. aivk teach names the lessons for each kind of program.\n"
    );
    let app = root.join("sample");
    let agents = app.join("AGENTS.md");
    assert_eq!(fs::read_to_string(&agents).unwrap(), bootstrap);
    for name in ["CLAUDE.md", "GEMINI.md"] {
        assert_eq!(fs::read_to_string(app.join(name)).unwrap(), "@AGENTS.md\n");
    }
    success(&app, &["teach", "main.main"]);
    let reference = success(&app, &["teach", "--reference", "main.main"]);
    assert!(reference.starts_with("# Aiv · Kit"));
    assert!(reference.contains("print(String)") && !reference.contains("console.println"));
    let discover = success(&app, &["discover", "main.main", "--name", "print"]);
    assert_eq!(discover, "print(String)->String!Print\n");
    let typed = &[
        "discover",
        "main.main",
        "--args",
        "String",
        "--to",
        "String",
    ];
    assert!(success(&app, typed).ends_with(&discover));
    for query in ["println", "console.println"] {
        assert_eq!(
            success(&app, &["discover", "main.main", "--name", query]),
            "none\n"
        );
    }
    for command in [
        &["context", "main", "--json"][..],
        &["discover", "main.main", "--all", "--json"],
        &["describe", "main.main", "--json"],
    ] {
        let report = success(&app, command);
        assert!(
            report.contains("print") && !report.contains("console.println"),
            "{report}"
        );
    }
    fs::write(&agents, "Owner instructions").unwrap();
    let out = run(root, &["new", "sample"]);
    assert!(!out.status.success(), "{out:?}");
    assert_eq!(fs::read_to_string(agents).unwrap(), "Owner instructions");
}

#[test]
fn intent_card_respects_the_operation_allowlist() {
    let op = "narrative/publish.run";
    let root = Path::new("../../examples/intent");
    let card = teaching(root, &["teach", "--reference", op, "--json"], Some(op));
    assert!(
        card.contains("run request Request -> Result(Receipt, Failure)"),
        "{card}"
    );
    assert!(card.contains("aiv/once/chapters.commit fn("), "{card}");
    assert!(card.contains("Write<chapters>"), "{card}");
    for hidden in [
        ".stage",
        ".confirm",
        ".request",
        "chapters.commit(request)",
        "The Threshold",
    ] {
        assert!(!card.contains(hidden), "{card}");
    }
}

#[test]
fn a_card_excludes_the_body_and_private_helpers() {
    let source = "main = secret + 1\nsecret = 97931\n";
    let dir = project(source);
    let root = dir.path();
    let card = teaching(
        root,
        &["teach", "--reference", "app.main", "--json"],
        Some("app.main"),
    );
    assert!(card.contains("main -> Int"), "{card}");
    for hidden in ["secret", "97931"] {
        assert!(!card.contains(hidden), "{card}");
    }
    assert_eq!(
        fs::read_to_string(root.join("src/app.aivl")).unwrap(),
        source
    );
}

#[test]
fn body_card_omits_unused_permissions_and_filters_calls_by_effects() {
    let dir = project("main = 0");
    let card = success(dir.path(), &["teach", "app.main"]);
    assert!(!card.contains("aiv/dict."), "{card}");
    assert!(!card.contains("aiv/console."), "{card}");
}

#[test]
fn command_card_distinguishes_declared_effects_from_reachable_effects() {
    let dir = project("main!Print = 0");
    let card = success(dir.path(), &["teach", "--reference", "app.main"]);
    assert!(card.contains("Effects: Print"), "{card}");
    assert!(card.contains("Reachable: (none)"), "{card}");

    let active = project("main!Print = print(\"7\")");
    let card = success(active.path(), &["teach", "--reference", "app.main"]);
    assert!(card.contains("Effects: Print"), "{card}");
    assert!(!card.contains("Reachable: (none)"), "{card}");
}

#[test]
fn worker_lesson_uses_the_checked_json_surface() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let card = success(root, &["teach", "--worker"]);
    assert_eq!(card, "main r Value = r\n");
    assert_eq!(teaching(root, &["teach", "--worker", "--json"], None), card);
    let code = card;
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join("src/main.aivl"), code).unwrap();
    projects::modules(&root, &"entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n");
    success(root, &["check", "--json"]);
    let local = success(root, &["teach", "main.main"]);
    assert!(!local.contains("json.has"));
    assert!(!local.contains("aiv/clock"));
    let decode = success(root, &["teach", "--decode"]);
    let (helpers, notes) = decode.trim_end().rsplit_once('\n').unwrap();
    assert!(notes.contains("dynamic keys") && notes.contains("v@key"));
    fs::write(
        root.join("src/main.aivl"),
        format!("main r = #{{name:text(r,\"name\"),n:number(r,\"n\")}}\n{helpers}\n"),
    )
    .unwrap();
    success(root, &["check", "--json"]);
}

#[test]
fn missing_fallback_includes_a_local_repair_in_the_diagnostic() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    success(root, &["new", "sample"]);
    fs::write(
        root.join("sample/src/main.aivl"),
        "main = cost(4)\ncost n =\n  n > 0 -> 1\n",
    )
    .unwrap();
    let out = run(root, &["check", "--json", "sample"]);
    assert!(!out.status.success());
    let report: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(report["code"], "P003");
    assert!(report["message"].as_str().unwrap().contains("_ -> result"));
}

#[test]
fn json_hints_distinguish_field_types_from_container_types() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &"entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n");
    for (body, expected) in [
        (
            "main v = json.obj([#(\"ok\",json.bool(True))])",
            "json.flag",
        ),
        ("main v = v |> json.items json.size json.num", "xs == []"),
    ] {
        fs::write(root.join("src/main.aivl"), body).unwrap();
        let out = run(root, &["check", "--json"]);
        assert!(!out.status.success());
        let report: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(report["code"], "T001");
        assert!(
            report["hint"].as_str().unwrap_or("").contains(expected),
            "{report}"
        );
    }
}

#[test]
fn profiles_and_value_fragments_are_checked_in_their_actual_context() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    projects::modules(&root, &"entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/json']\n");
    for flags in [
        &["--worker", "--object", "--string", "--parameter"][..],
        &["--array"],
        &["--batch"],
    ] {
        let mut args = vec!["teach"];
        args.extend_from_slice(flags);
        let source = success(root, &args);
        fs::write(root.join("src/main.aivl"), source).unwrap();
        success(root, &["check", "--json"]);
    }
    projects::fill(root, "modules/main", &["imports=aiv/console", "grants=Print"]);
    fs::write(
        root.join("src/main.aivl"),
        success(root, &["teach", "--bind"]),
    )
    .unwrap();
    success(root, &["check", "--json"]);
    projects::fill(root, "modules/main", &["imports=aiv/json", "grants=none"]);
    let expressions = success(
        root,
        &[
            "teach",
            "--field",
            "--kind",
            "--matches",
            "--size",
            "--logic",
            "--call",
        ],
    );
    let mut source = String::from("main r Value = r\nadd x y = x + y\n");
    for (i, expression) in expressions.lines().enumerate() {
        let argument = match expression {
            "add(2,3)" => "",
            s if s.starts_with("json.matches") => " s",
            s if s.starts_with("json.kind") => " v",
            s if s.starts_with("x ") => " x",
            _ => " r",
        };
        source.push_str(&format!("value_{i}{argument} = {expression}\n"));
    }
    fs::write(root.join("src/main.aivl"), source).unwrap();
    success(root, &["check", "--json"]);
}

#[test]
fn document_card_infers_the_root_and_routes_the_create_to_its_own_revision() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let lesson = teaching(root, &["teach", "--documents", "--json"], None);
    let (forms, usage) = lesson.split_once("\n\n").unwrap();
    record_service(root);
    fs::write(
        root.join("src/domain.aivl"),
        "Plan(id String, name String)
Team(id String, name String)
Task(id String, plan String, text String, team Result(String, Nil))
Project(plans List(Plan), tasks List(Task), teams List(Team))
",
    )
    .unwrap();
    fs::write(root.join("src/project.aivl"), "main next Project = True\n").unwrap();
    fill(root, forms);
    let report: Value = serde_json::from_str(&success(root, &["inspect", "--json"])).unwrap();
    assert_eq!(report["web"]["collections"]["tasks"]["within"], "plan");
    let body = usage
        .split_once("POST /projects/demo/plans/main/changes\n")
        .unwrap()
        .1;
    let batch: Value = serde_json::from_str(body.lines().next().unwrap()).unwrap();
    assert_eq!(batch["version"], 0);
    assert_eq!(batch["changes"][0]["put"]["id"], "main");
    assert_eq!(batch["changes"][1]["put"]["plan"], "main");
}

/// Every text of the Kit that sends a reader to a lesson.
fn named_lessons(dir: &Path, found: &mut std::collections::BTreeSet<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            named_lessons(&path, found);
        } else if path.extension().is_some_and(|end| end == "rs") {
            let source = fs::read_to_string(path).unwrap();
            for rest in source.split("aivk teach --").skip(1) {
                let end = |c: char| !c.is_ascii_lowercase();
                found.insert(rest.split(end).next().unwrap().to_owned());
            }
        }
    }
}

#[test]
fn every_lesson_that_a_text_of_the_kit_names_exists() {
    let mut names = std::collections::BTreeSet::new();
    named_lessons(Path::new("src"), &mut names);
    named_lessons(Path::new("../../compiler/transition/src"), &mut names);
    assert!(names.len() > 20 && names.contains("syntax"), "{names:?}");
    let temp = tempfile::tempdir().unwrap();
    let missing = names.iter().filter(|name| !name.is_empty() && *name != "error").filter(|name| {
        let out = run(temp.path(), &["teach", &format!("--{name}")]);
        let said = [out.stdout, out.stderr].concat();
        String::from_utf8(said).unwrap().contains("There is no lesson")
    });
    assert_eq!(missing.collect::<Vec<_>>(), Vec::<&String>::new());
}
