//! These tests need OTP. They ask a built program what each definition without
//! parameters is: a constant of its module, a value that the program computes once,
//! or a computation at each use.
mod projects;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};
const CLI: &str = env!("CARGO_BIN_EXE_aivk");

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            if entry.file_name() != "build" {
                copy(&entry.path(), &dest);
            }
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}

fn project(manifest: &str, source: &str) -> TempDir {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    projects::modules(&dir.path(), &manifest);
    fs::write(dir.path().join("src/main.aivl"), source).unwrap();
    dir
}

fn aivk(command: &str, project: &Path) -> Output {
    let out = Command::new(CLI).arg(command).arg(project).output();
    out.unwrap()
}

fn text(out: &Output) -> &str {
    assert!(out.status.success(), "{out:?}");
    std::str::from_utf8(&out.stdout).unwrap()
}

/// What the built program answers about its definitions, one line for each question.
fn ask(project: &Path, questions: &[&str]) -> String {
    let asked = Command::new("escript")
        .arg("tests/fixtures/definitions.escript")
        .arg(project.join("build/main.escript"))
        .args(questions)
        .output();
    text(&asked.unwrap()).to_owned()
}

fn program(project: &Path) -> String {
    let mut run = Command::new("escript");
    let run = run.arg("build/main.escript").current_dir(project).output();
    text(&run.unwrap()).to_owned()
}

#[test]
fn a_definition_is_a_constant_or_computed_once() {
    let dir = tempdir().unwrap();
    copy(Path::new("../../examples/values"), dir.path());
    let build = aivk("build", dir.path());
    let said = text(&build).to_owned() + &String::from_utf8_lossy(&build.stderr);
    assert!(
        !said.contains("Corrected") && !said.contains("E208"),
        "{said}"
    );
    assert_eq!(
        program(dir.path()),
        "Board / Board\n1001000 1001000 1001000\n1 2 full at 2 of 2\n"
    );
    let questions = [
        // Written out: no name of another definition and no call.
        "shop/catalog.title",
        "shop/catalog.tax",
        "shop/catalog.rate",
        "shop/catalog.open",
        "shop/catalog.pair",
        "shop/catalog.seat",
        "shop/visits.limit",
        // A name of another definition, a call or a case.
        "shop/catalog.label",
        "shop/catalog.greeting",
        "shop/catalog.level",
        "shop/catalog.seats",
        "shop/catalog.banner",
        "shop/catalog.size",
        "shop/catalog.letters",
        "shop/catalog.owners",
        "shop/catalog.ladder",
        "shop/catalog.load",
        "shop/prices.table",
        "main.cover",
        "main.cover=shop/catalog.title/0",
        // A thousand orders and a table of a thousand fares.
        "shop/prices.table=aiv/dict.insert/3",
        "shop/prices.inside=aiv/dict.insert/3",
        "shop/prices.named=aiv/dict.insert/3",
        "shop/prices.passed=aiv/dict.insert/3",
        // All of them hold the same table, and one process has computed it.
        "shop/prices.table*500",
        "shop/prices.table*500=aiv/dict.insert/3",
    ];
    assert_eq!(
        ask(dir.path(), &questions),
        "shop/catalog.title is a constant
shop/catalog.tax is a constant
shop/catalog.rate is a constant
shop/catalog.open is a constant
shop/catalog.pair is a constant
shop/catalog.seat is a constant
shop/visits.limit is a constant
shop/catalog.label is computed once
shop/catalog.greeting is computed once
shop/catalog.level is computed once
shop/catalog.seats is computed once
shop/catalog.banner is computed once
shop/catalog.size is computed once
shop/catalog.letters is computed once
shop/catalog.owners is computed once
shop/catalog.ladder is computed once
shop/catalog.load is computed once
shop/prices.table is computed once
main.cover is computed once
main.cover calls shop/catalog.title 2 times
shop/prices.table calls aiv/dict.insert 1000 times
shop/prices.inside calls aiv/dict.insert 1000 times
shop/prices.named calls aiv/dict.insert 1000 times
shop/prices.passed calls aiv/dict.insert 1000 times
shop/prices.table is one value in 500 of 500 processes
500 uses of shop/prices.table call aiv/dict.insert 1000 times
"
    );
}

/// The Kit decides which values are written out, and the Erlang compiler has to make a
/// literal of each. One definition for each form, however long it is.
#[test]
fn each_form_that_is_written_out_is_a_constant() {
    let forms = [
        "1 + 2 - 3 * 4",
        "7 / 2 + 7 % 2",
        "7 / 0 + 7 % 0",
        "7 / (2 - 2)",
        "-(3 + 4)",
        "1.5 +. 2.0 -. 0.5 *. 4.0",
        "7.0 /. 2.0",
        "7.0 /. 0.0",
        "99999999999999999999 * 99999999999999999999",
        "\"a\" <> \"b\" <> \"ñ\\n\"",
        "1 < 2 && 2 <= 2 || 3 > 4 && 4 >= 4",
        "1.0 <. 2.0 && 2.0 >=. 2.0",
        "!True || !(1 == 2)",
        "#(1, \"a\") == #(1, \"b\")",
        "[1, 2] != [1, 2, 3]",
        "Nil",
        "Error(Nil)",
        "Ok",
        "Ok(Seat([#(1.0, \"x\", Free), #(2.0, \"y\" <> \"z\", Free)]))",
        "[]",
        "[1, ..[2, 3]]",
        "(((4)))",
    ];
    let long = format!("[{}]", vec!["#(\"seat\", 1 + 1, [True])"; 2000].join(", "));
    let all = forms.iter().copied().chain([long.as_str()]);
    let all: Vec<_> = all.enumerate().collect();
    let source: String = all
        .iter()
        .map(|(i, form)| format!("v{i} = {form}\n"))
        .collect();
    let names: Vec<_> = all.iter().map(|(i, _)| format!("v{i}")).collect();
    let manifest = format!(
        "entry = 'main'\n[modules.main]\nexports = ['main', '{}']\nimports = ['aiv/console']\ngrants = ['Print']\n",
        names.join("', '")
    );
    let dir = project(
        &manifest,
        &format!(
            "Place = Free | Seat(List(#(Float, String, Place)))\nmain!Print = print(\"ok\")\n{source}"
        ),
    );
    text(&aivk("build", dir.path()));
    let names: Vec<_> = names.iter().map(|name| format!("main.{name}")).collect();
    let questions: Vec<_> = names.iter().map(String::as_str).collect();
    let answers = ask(dir.path(), &questions);
    for (answer, (_, form)) in answers.lines().zip(&all) {
        assert!(answer.ends_with(" is a constant"), "{answer} · {form}");
    }
    assert_eq!(answers.lines().count(), all.len());
}

const STORE: &str = "entry = 'main'
[modules.main]
exports = ['main']
imports = ['aiv/console', 'aiv/store']
grants = ['Print', 'Read', 'Write']
";

/// The header of `left` does not say that it reads the store, and neither does the one of
/// `line`. Keeping either would print the same number twice.
#[test]
fn a_private_definition_that_inherits_an_effect_acts_at_each_use() {
    let source = "main!Print,Read,Write =
  _ = store.put(\"seats\", \"3\")
  before = line
  _ = store.put(\"seats\", \"2\")
  print(before <> \", \" <> line)
line = left <> \" left\"
left = case store.get(\"seats\")
  Ok(text) -> text
  Error(_) -> \"none\"
";
    let dir = project(STORE, source);
    let file = dir.path().join("src/main.aivl");
    assert_eq!(text(&aivk("run", dir.path())), "3 left, 2 left\n");
    assert_eq!(fs::read_to_string(&file).unwrap(), source);
    text(&aivk("build", dir.path()));
    let written = fs::read_to_string(&file).unwrap();
    assert!(
        written.contains("\nline!Read = left() <>") && written.contains("\nleft!Read = case"),
        "{written}"
    );
    assert_eq!(program(dir.path()), "3 left, 2 left\n");
    assert_eq!(text(&aivk("run", dir.path())), "3 left, 2 left\n");
}

/// Nothing in Aiv reaches the module that keeps the values.
#[test]
fn a_program_cannot_name_the_module_that_keeps_values() {
    let manifest = STORE
        .replace("'aiv/store'", "'aiv_value'")
        .replace("grants", "calls = ['any']\ngrants");
    let source = "main!Print = print(aiv_value.kept(\"a\", \"b\"))\n";
    let refused = |dir: &TempDir| {
        let out = aivk("check", dir.path());
        assert!(!out.status.success(), "{out:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    let dir = project(&manifest, source);
    let said = refused(&dir);
    assert!(
        said.starts_with("A005 · The contract of main imports aiv_value, and the project has no module aiv_value."),
        "{said}"
    );
    fs::write(dir.path().join("src/aiv_value.aivl"), "kept a b = a <> b\n").unwrap();
    let said = refused(&dir);
    assert!(
        said.starts_with("A004 · Invalid or reserved module name"),
        "{said}"
    );
}

/// The module on its own: a failure keeps nothing, an equal value replaces nothing and no
/// key of another shape is read or written.
#[test]
fn only_a_finished_value_is_kept_and_only_under_its_own_key() {
    let dir = tempdir().unwrap();
    let kept = include_str!("../../../runtime/beam/aiv_value.erl");
    fs::write(dir.path().join("aiv_value.erl"), kept).unwrap();
    let probe = include_str!("fixtures/kept.escript");
    fs::write(dir.path().join("kept.escript"), probe).unwrap();
    let mut run = Command::new("escript");
    let run = run.arg("kept.escript").current_dir(dir.path()).output();
    assert_eq!(text(&run.unwrap()), "ok\n");
}

/// A condition on a parameter hides a circle from the check. The program then says it in the
/// names of the source, and Erlang adds nothing.
#[test]
fn a_program_says_which_values_need_each_other() {
    const PRINTS: &str = "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"aiv/console\", \"sea/moon\"]\ncalls = [\"any\"]\ngrants = [\"Print\"]\n[modules.\"sea/moon\"]\nexports = [\"pull\"]\n";
    let two = "tide needs moon, and moon needs tide, so neither can be computed. Remove one of these uses.\n";
    let pull = "pull = at(9)\nat n =\n  n > 5 -> ebb\n  _ -> \"x\"\nebb = pull <> \"!\"\n";
    for (source, said) in [
        (
            "tide = pick(9)\npick n =\n  n > 5 -> moon\n  _ -> \"x\"\nmoon = tide <> \"!\"",
            two,
        ),
        (
            "tide = pick(9)\npick n =\n  n > 5 -> tide <> \"!\"\n  _ -> \"x\"",
            "tide needs itself, so it cannot be computed. Remove this use.\n",
        ),
        (
            "tide = pick(3)\nmoon = pick(2)\nsun = pick(1)\npick n =\n  n == 3 -> moon\n  n == 2 -> sun\n  n == 1 -> tide\n  _ -> \"x\"",
            "tide needs moon, moon needs sun, and sun needs tide, so none of them can be computed. Remove one of these uses.\n",
        ),
        (
            "tide = moon.pull",
            "sea/moon.pull needs sea/moon.ebb, and sea/moon.ebb needs sea/moon.pull, so neither can be computed. Remove one of these uses.\n",
        ),
    ] {
        let main = format!("main!Print =\n  _ = print(\"first\")\n  print(tide)\n{source}\n");
        let dir = project(PRINTS, &main);
        fs::create_dir(dir.path().join("src/sea")).unwrap();
        fs::write(dir.path().join("src/sea/moon.aivl"), pull).unwrap();
        text(&aivk("build", dir.path()));
        let mut run = Command::new("escript");
        let run = run.arg("build/main.escript").current_dir(dir.path());
        ends(&run.output().unwrap(), "first\n", said);
        let kit = format!("{said}R001 · The program exited with exit status: 1.\n");
        ends(&aivk("run", dir.path()), "first\n", &kit);
    }
    // A worker answers with an empty line, as for any failure, and goes on.
    let dir = project(
        "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"aiv/json\"]\n",
        "main v Value = case v@n(0)\n  1 -> #{ok: True}\n  _ -> #{ok: tide == \"x\"}\ntide = pick(9)\npick n =\n  n > 5 -> moon\n  _ -> \"x\"\nmoon = tide <> \"!\"\n",
    );
    text(&aivk("build", dir.path()));
    fs::write(dir.path().join("lines"), "{\"n\":2}\n{\"n\":1}\n").unwrap();
    let mut run = Command::new("escript");
    let run = run.arg("build/main.escript").current_dir(dir.path());
    let run = run.stdin(fs::File::open(dir.path().join("lines")).unwrap());
    let out = run.output().unwrap();
    assert_eq!(text(&out), "\n{\"ok\":true}\n");
    assert_eq!(String::from_utf8_lossy(&out.stderr), two);
}

/// A program that failed with the status 1, what it printed and what it said.
fn ends(out: &Output, printed: &str, said: &str) {
    assert_eq!(String::from_utf8_lossy(&out.stderr), said);
    assert_eq!(String::from_utf8_lossy(&out.stdout), printed);
    assert_eq!(out.status.code(), Some(1));
}
