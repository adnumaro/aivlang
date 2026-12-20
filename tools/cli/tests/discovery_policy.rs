//! A type-compatible signature must also denote a call available to this body.
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

fn project(policy: &str, modules: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("aiv.toml"), policy).unwrap();
    for (module, source) in modules {
        let file = dir.path().join("src").join(format!("{module}.aivl"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, source).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(dir.path())
        .arg("check")
        .output()
        .unwrap();
    assert!(out.status.success(), "invalid fixture: {out:?}");
    dir
}

#[track_caller]
fn expect(path: &Path, op: &str, filters: &[&str], signatures: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .args(["discover", op])
        .arg(path)
        .args(filters)
        .output()
        .unwrap();
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{op} {filters:?} {out:?}"
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let mut actual: Vec<_> = text.lines().collect();
    actual.sort_unstable();
    assert_eq!(actual, signatures, "{op} {filters:?}");
}

#[test]
fn equations_see_unused_authorized_calls_and_local_helpers_only() {
    let dir = project(
        "edition=3
entry='app'
[modules.app]
exports=['main']
imports=['tools/math']
calls=['tools/math.score']
[modules.'tools/math']
exports=['score','denied']
[modules.unrelated]
exports=['leak']",
        &[
            (
                "app",
                "main = 0
estimate n:Int = n
carry flag:Bool n:Int = n
local n:Int = n + 2
positive n:Int = n > 0",
            ),
            (
                "tools/math",
                "score n:Int = n + 1
denied n:Int = n - 1
secret n:Int = n * 2",
            ),
            ("unrelated", "leak n:Int = n"),
        ],
    );
    expect(
        dir.path(),
        "app.estimate",
        &["--from", "n", "--to", "Int"],
        &[
            "carry(Bool,Int)->Int",
            "local(Int)->Int",
            "math.score(Int)->Int",
        ],
    );
    expect(dir.path(), "app.estimate", &["--name", "denied"], &["none"]);
    assert!(!dir.path().join("build").exists());
}

#[test]
fn regular_modules_need_an_import_and_use_in_scope_aliases() {
    let dir = project(
        "edition=3
entry='app'
[modules.app]
exports=['main']
imports=['math','metrics','unused']
[modules.math]
exports=['inc','dec']
[modules.metrics]
exports=['size','width']
[modules.unused]
exports=['double']",
        &[
            (
                "app",
                "import math.{inc as bump} as _
import metrics as m
pub pure main() -> Int { m.size(bump(1)) }",
            ),
            ("math", "inc n:Int = n + 1\ndec n:Int = n - 1"),
            ("metrics", "size n:Int = n\nwidth n:Int = n + 3"),
            ("unused", "double n:Int = n * 2"),
        ],
    );
    expect(
        dir.path(),
        "app.main",
        &["--from", "Int"],
        &["bump(Int)->Int", "m.size(Int)->Int", "m.width(Int)->Int"],
    );
    expect(
        dir.path(),
        "app.main",
        &["--name", "bump"],
        &["bump(Int)->Int"],
    );
}

#[test]
fn direct_grants_and_caller_effects_are_independent() {
    for granted in [false, true] {
        let grants = if granted {
            "['Print','Trace','Clock']"
        } else {
            "['Trace']"
        };
        let dir = project(
            &format!(
                "edition=3
entry='app'
[modules.app]
exports=['main','silent']
imports=['output','aiv/observe','aiv/console','aiv/clock']
calls=['output.announce']
grants={grants}
[modules.output]
exports=['announce']"
            ),
            &[
                ("app", "main!Print,Trace,Clock = 0\nsilent = 0"),
                // Public effect budgets propagate even if today's implementation is pure.
                ("output", "announce message:String!Print = Nil"),
            ],
        );
        let root = dir.path();
        expect(root, "app.silent", &["--from", "String"], &["none"]);
        expect(root, "app.main", &["--name", "tap"], &["none"]);
        expect(root, "app.silent", &["--name", "now"], &["none"]);
        expect(
            root,
            "app.main",
            &["--name", "now"],
            if granted {
                &["clock.now()->Int!Clock"]
            } else {
                &["none"]
            },
        );
        expect(
            root,
            "app.main",
            &["--from", "String"],
            if granted {
                &[
                    "console.println(String)->Nil!Print",
                    "output.announce(String)->Nil!Print",
                ]
            } else {
                &["output.announce(String)->Nil!Print"]
            },
        );
    }
}

#[test]
fn implicit_imports_never_open_cycles_or_ambiguous_paths() {
    let dir = project(
        "edition=3
entry='app'
[modules.app]
exports=['main']
imports=['left/math','right/math','endpoint']
[modules.'left/math']
exports=['left']
[modules.'right/math']
exports=['right']
[modules.bridge]
imports=['app']
exports=['load']
[modules.endpoint]
imports=['bridge']
exports=['result']",
        &[
            ("app", "main = 0"),
            ("left/math", "left n:Int = n"),
            ("right/math", "right n:Int = n"),
            ("bridge", "load n:Int = n + app.main()"),
            ("endpoint", "result n:Int = bridge.load(n)"),
        ],
    );
    expect(dir.path(), "app.main", &["--from", "Int"], &["none"]);
}

#[test]
fn a_parameter_can_hide_a_local_helper() {
    let dir = project(
        "edition=3\nentry='app'\n[modules.app]\nexports=['main']",
        &[("app", "main = 0\ncompute inc:Int = inc\ninc n:Int = n + 1")],
    );
    expect(dir.path(), "app.compute", &["--from", "inc"], &["none"]);
}

#[test]
fn a_shadowed_import_requires_a_usable_qualified_fallback() {
    for (alias, expected) in [("m", "m.inc(Int)->Int"), ("_", "none")] {
        let dir = project(
            "edition=3
entry='app'
[modules.app]
exports=['main']
imports=['math']
[modules.math]
exports=['inc']",
            &[
                ("math", "inc n:Int = n + 1"),
                (
                    "app",
                    &format!(
                        "import math.{{inc as bump}} as {alias}
pub pure main() -> Int {{ bump(0) }}
pure compute(bump: Int) -> Int {{ bump }}"
                    ),
                ),
            ],
        );
        expect(dir.path(), "app.compute", &["--from", "bump"], &[expected]);
    }
}

#[test]
fn a_committer_cannot_discover_the_request_issuer() {
    let root = Path::new("../../examples/intent");
    let op = "narrative/publish.run";
    expect(root, op, &["--name", "request"], &["none"]);
    expect(
        root,
        op,
        &["--from", "request"],
        &[
            "chapters.commit(chapters.Request)->Result(chapters.Receipt,chapters.Failure)!Read<chapters>,Write<chapters>",
        ],
    );
}
