//! One program gives the same answers on the Erlang virtual machine, in JavaScript and on
//! Linux ARM64. Each Kit runs the targets that it has. The run on ARM64 needs Linux ARM64
//! or Docker, so bench/arm64/targets/check.sh asks for it.
mod projects;
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;

/// A module whose value `answers` is a text, and what that text has to be.
struct Program {
    source: &'static str,
    answers: &'static str,
}

fn project(source: &str, contract: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let head = "entry = \"main\"\n[modules.main]\nexports = [\"main\", \"answers\"]\n";
    projects::write(dir.path(), "aiv.toml", &format!("{head}{contract}"));
    fs::create_dir_all(dir.path().join("src")).unwrap();
    projects::write(dir.path(), "src/main.aivl", source);
    dir
}

fn printing(source: &str) -> TempDir {
    project(
        &format!("main!Print = print(answers)\n{source}"),
        "imports = [\"aiv/console\"]\ngrants = [\"Print\"]\n",
    )
}

fn build(root: &Path, flags: &[&str]) {
    let mut kit = Command::new(projects::KIT);
    let out = kit.arg("build").arg(root).args(flags).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn said(command: &mut Command) -> String {
    let out = command.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn on_erlang(program: &Program) {
    let dir = printing(program.source);
    build(dir.path(), &[]);
    let mut run = Command::new("escript");
    let run = run.arg("build/main.escript").current_dir(dir.path());
    assert_eq!(said(run).trim_end(), program.answers);
}

#[cfg(feature = "javascript")]
fn in_javascript(program: &Program) {
    let dir = project(&format!("main = Nil\n{}", program.source), "");
    build(dir.path(), &["--target", "javascript"]);
    let script =
        "import { answers } from \"./build/js/main.mjs\";\nprocess.stdout.write(answers());\n";
    fs::write(dir.path().join("run.mjs"), script).unwrap();
    let mut run = Command::new("node");
    let run = run.arg("run.mjs").current_dir(dir.path());
    assert_eq!(said(run), program.answers);
}

#[cfg(feature = "native")]
fn on_arm64(program: &Program) {
    let dir = printing(program.source);
    assert_eq!(said(&mut elf(dir.path())).trim_end(), program.answers);
}

/// Builds a project for ARM64, and the command that runs it.
#[cfg(feature = "native")]
fn elf(root: &Path) -> Command {
    build(root, &["--target", "aarch64-linux", "--freestanding"]);
    if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Command::new(root.join("build/main.elf"))
    } else {
        let folder = format!("{}:/work:ro", root.join("build").display());
        let mut docker = Command::new("docker");
        docker.args(["run", "--rm", "--pull=never", "--platform", "linux/arm64"]);
        docker.args(["--network", "none", "--volume", &folder]);
        docker.args(["--entrypoint", "/work/main.elf", "postgres:19-alpine"]);
        docker
    }
}

/// A division by zero gives zero in a row of a decision and in the condition of a `case`,
/// also under `!` and on the right of `||`. The other divisions keep their signs.
const DIVISIONS: Program = Program {
    source: r#"answers = whole <> " " <> rest <> " " <> part <> " " <> both <> " " <> nested(9, 0, 0) <> nested(9, 2, 0) <> nested(9, 2, 2)
Plan = Free | Paid(seats Int, tables Int)
whole = rows(9, 0) <> arms(Paid(seats: 9, tables: 0)) <> arms(Paid(seats: 9, tables: 1)) <> arms(Paid(seats: 9, tables: 2)) <> quotient(-7, 2) <> quotient(7, -2) <> quotient(-7, -2) <> quotient(0, -2) <> quotient(7, 0)
rows seats tables =
  seats / tables > 4 -> "r"
  !(seats / tables > 4) -> "a"
  _ -> "-"
arms plan = case plan
  Paid(seats, tables) if seats / tables > 4 -> "r"
  Paid(seats, tables) if !(seats / tables > 4) -> "a"
  _ -> "-"
quotient a b = case a
  n if n / b == -3 -> "n"
  n if n / b == 3 -> "p"
  n if n / b == 0 -> "0"
  _ -> "-"
rest = remainder(-7, 2) <> remainder(7, -2) <> remainder(-7, -2) <> remainder(7, 0) <> remainder(-7, 0)
remainder a b = case a
  n if n % b == -1 -> "n"
  n if n % b == 1 -> "p"
  n if n % b == 0 -> "0"
  _ -> "-"
part = ratio(1.0, 0.0) <> ratio(1.0, 4.0) <> ratio(-1.0, 4.0) <> ratio(1.0, 3.0) <> literal(-3.0) <> literal(1.0e308)
ratio a b = case a
  x if x /. b == 0.0 -> "0"
  x if x /. b == 0.25 -> "q"
  x if x /. b == a /. b && x <. 0.0 -> "n"
  x if x /. b == 0.3333333333333333 -> "t"
  _ -> "-"
literal a = case a
  x if x *. 2.0 /. 0.0 == 0.0 -> "0"
  _ -> "-"
both = right(1, 0) <> right(9, 0) <> right(1, 3)
right a b = case a
  n if n > 5 || n % b == 0 -> "y"
  _ -> "n"
nested a b c = case a
  n if n / (b / c) == 9 -> "9"
  n if n / b / c == 0 -> "0"
  _ -> "-"
"#,
    answers: "aarannp00 npn00 0qnt0- yyn 009",
};

/// A zero with a sign is another Float than one without, also in a pattern and inside a list
/// or a record. An Int has only one zero. A row does not apply if its condition makes a Float
/// too large.
const ZEROS: Program = Program {
    source: r#"answers = alone <> " " <> patterns <> " " <> inside <> " " <> whole <> " " <> large
Share(part Float, name String)
yes b = case b
  True -> "y"
  False -> "n"
zero n = case n
  0 -> 0.0
  _ -> -0.0
alone = yes(zero(1) == 0.0) <> yes(zero(0) == 0.0) <> yes(zero(1) != 0.0) <> yes(zero(1) == -0.0) <> yes(zero(0) *. -1.0 == zero(1)) <> yes(zero(1) >=. 0.0) <> yes(1.0 /. zero(1) == zero(1)) <> yes(1.0 /. zero(1) == 0.0)
patterns = sign(zero(0)) <> sign(zero(1)) <> sign(0.5) <> plain(zero(1)) <> plain(zero(0)) <> guarded(zero(1)) <> guarded(zero(0))
sign x = case x
  0.0 -> "0"
  -0.0 -> "-"
  _ -> "x"
plain x = case x
  0.0 -> "0"
  _ -> "x"
guarded x = case x
  y if y == 0.0 -> "0"
  y if y == -0.0 -> "-"
  _ -> "x"
inside = yes([zero(0)] == [zero(1)]) <> yes([zero(1)] == [zero(1)]) <> yes(Share(part: zero(1), name: "a") == Share(part: 0.0, name: "a")) <> yes(Share(part: 0.5, name: "a") == Share(part: 0.5, name: "a")) <> yes([1, 2] == [1, 2, 3])
whole = yes([times(0, -3)] == [0]) <> yes([over(-1, 2)] == [0]) <> yes([rest(-4, 2)] == [0]) <> yes([-times(0, 1)] == [0]) <> yes([times(-2, 3)] == [-6]) <> yes([-0] == [0])
times a b = a * b
over a b = a / b
rest a b = a % b
large = grown(1.0e200) <> grown(2.0) <> grown(0.5)
grown a = case a
  x if x *. x >. 1.0 -> "g"
  x if x >. 1.0 -> "l"
  _ -> "s"
"#,
    answers: "nyyyyyyn 0-xx0-0 nynyn yyyyyy lgs",
};

#[test]
fn a_zero_with_a_sign_is_another_float() {
    on_erlang(&ZEROS);
    #[cfg(feature = "javascript")]
    in_javascript(&ZEROS);
}

#[test]
fn a_division_by_zero_gives_zero_in_every_condition() {
    on_erlang(&DIVISIONS);
    #[cfg(feature = "javascript")]
    in_javascript(&DIVISIONS);
}

// Outside a guard the same overflow must stop the program. A pure call
// can fail too, even if the divisor turns out to be zero at run time.
const QUOTIENTS: [&str; 2] = ["x *. x /. 0.0", "square(x) /. y"];

fn overflowing_quotient(expression: &str) -> TempDir {
    printing(&format!(
        r#"answers = case quotient(1.0e200, 0.0)
  0.0 -> "zero"
  _ -> "other"
quotient x y Float = {expression}
square x = x *. x
"#
    ))
}

#[test]
fn division_by_zero_preserves_a_failure_in_the_numerator() {
    for expression in QUOTIENTS {
        let dir = overflowing_quotient(expression);
        build(dir.path(), &[]);
        let out = Command::new("escript")
            .arg(dir.path().join("build/main.escript"))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{expression} {out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("a Float got too large."));
    }
}

#[cfg(feature = "native")]
#[test]
#[ignore = "needs Linux ARM64 or Docker, run by bench/arm64/targets/check.sh"]
fn arm64_gives_the_same_answers() {
    for program in [&DIVISIONS, &ZEROS] {
        on_arm64(program);
    }
}

/// What `main` gives is no status, unless the program has the grant to talk to the machine.
#[cfg(feature = "native")]
#[test]
#[ignore = "needs Linux ARM64 or Docker, run by bench/arm64/targets/check.sh"]
fn arm64_ends_with_the_number_of_main_only_with_the_grant() {
    let machine = "imports = [\"aiv/machine\"]\ngrants = [\"Machine\"]\n";
    for (source, contract, status) in [
        ("main = 3", "", 0),
        ("main = #(3, \"a\")", "", 0),
        (
            "main!Machine = machine.sys(172, 0, 0, 0, 0, 0, 0) * 0 + 3",
            machine,
            3,
        ),
    ] {
        let dir = project(&format!("{source}\nanswers = 1\n"), contract);
        let out = elf(dir.path()).output().unwrap();
        assert_eq!(out.status.code(), Some(status), "{source} {out:?}");
    }
}

/// Erlang reads any whole number in a text. ARM64 stops for one of more than 64 bits, and only
/// text that is no number gets the fallback.
#[cfg(feature = "native")]
#[test]
#[ignore = "needs Linux ARM64 or Docker, run by bench/arm64/targets/check.sh"]
fn arm64_stops_for_a_number_in_a_text_that_does_not_fit() {
    for (text, printed) in [
        ("9223372036854775807", Some("9223372036854775807")),
        ("-9223372036854775808", Some("-9223372036854775808")),
        ("9223372036854775808", None),
        ("-9223372036854775809", None),
        ("+99999999999999999999", None),
        ("99999999999999999999x", Some("5")),
        ("-", Some("5")),
        ("", Some("5")),
    ] {
        let source = format!(
            "main!Print = json.int(json.str(\"{text}\"), 5) |> show print\nanswers = 1\nshow n = f\"$n:d\"\n"
        );
        let contract = "imports = [\"aiv/console\", \"aiv/json\"]\ngrants = [\"Print\"]\n";
        let dir = project(&source, contract);
        let out = elf(dir.path()).output().unwrap();
        let expected = printed.map(|text| format!("{text}\n")).unwrap_or_default();
        assert_eq!(String::from_utf8_lossy(&out.stdout), expected, "{text}");
        let status = if printed.is_some() { 0 } else { 123 };
        assert_eq!(out.status.code(), Some(status), "{text}");
        let why = if printed.is_some() { "" } else { TOO_LARGE };
        assert_eq!(String::from_utf8_lossy(&out.stderr), why, "{text}");
    }
}

#[cfg(feature = "native")]
const TOO_LARGE: &str = "A number got too large. An Int on ARM64 has 64 bits.\n";

/// A result that does not fit has a message, for each kind of number.
#[cfg(feature = "native")]
#[test]
#[ignore = "needs Linux ARM64 or Docker, run by bench/arm64/targets/check.sh"]
fn arm64_says_that_a_number_got_too_large() {
    for expression in QUOTIENTS {
        let dir = overflowing_quotient(expression);
        let out = elf(dir.path()).output().unwrap();
        assert_eq!(out.status.code(), Some(123), "{expression} {out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), TOO_LARGE);
    }
    for more in ["next 9_223_372_036_854_775_807", "grow 1.0e308"] {
        let (name, value) = more.split_once(' ').unwrap();
        let source = format!(
            "main!Print =\n  _ = print(\"first\")\n  {name}({value}) |> print\nanswers = 1\nnext n = case n + 1\n  0 -> \"\"\n  _ -> \"more\"\ngrow x = case x *. 10.0 >. 1.0\n  True -> \"more\"\n  False -> \"\"\n"
        );
        let dir = project(
            &source,
            "imports = [\"aiv/console\"]\ngrants = [\"Print\"]\n",
        );
        let out = elf(dir.path()).output().unwrap();
        assert_eq!(out.status.code(), Some(123), "{out:?}");
        assert_eq!(out.stdout, b"first\n");
        assert_eq!(String::from_utf8_lossy(&out.stderr), TOO_LARGE);
    }
}
