//! These tests need OTP. They ask a built program what each definition without
//! parameters is: a constant of its module, or a computation at each use.
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;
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

#[test]
fn a_definition_is_a_constant_or_computed_at_each_use() {
    let dir = tempdir().unwrap();
    let project = dir.path();
    copy(Path::new("../../examples/values"), project);
    let build = Command::new(CLI).arg("build").arg(project).output().unwrap();
    assert!(build.status.success(), "{build:?}");
    let said = String::from_utf8(build.stdout).unwrap() + &String::from_utf8_lossy(&build.stderr);
    assert!(!said.contains("Corrected") && !said.contains("E208"), "{said}");
    let program = project.join("build/main.escript");
    let run = Command::new("escript")
        .arg(&program)
        .current_dir(project)
        .output()
        .unwrap();
    assert!(run.status.success(), "{run:?}");
    assert_eq!(
        String::from_utf8(run.stdout).unwrap(),
        "Board / Board\n1001000 1001000 1001000\n1 2 full at 2 of 2\n"
    );
    let asked = Command::new("escript")
        .arg("tests/fixtures/definitions.escript")
        .arg(&program)
        .args([
            // Written out, or worked out from what is written out.
            "shop/catalog.title",
            "shop/catalog.tax",
            "shop/catalog.rate",
            "shop/catalog.open",
            "shop/catalog.pair",
            "shop/catalog.label",
            "shop/catalog.greeting",
            "shop/catalog.level",
            "shop/catalog.seat",
            "shop/catalog.seats",
            "shop/visits.limit",
            // The Erlang compiler decides these two: `shout` is small and does not call
            // itself, and the length of a list that is written out is known.
            "shop/catalog.banner",
            "shop/catalog.size",
            // A function of another module, one that calls itself, or a long one.
            "shop/catalog.letters",
            "shop/catalog.owners",
            "shop/catalog.ladder",
            "shop/catalog.load",
            "shop/prices.table",
            "main.cover",
            // A name of the same module is worked out, and one of another module is called.
            "shop/catalog.label=shop/catalog.title/0",
            "main.cover=shop/catalog.title/0",
            // A thousand orders and a table of a thousand fares.
            "shop/prices.table=aiv/dict.insert/3",
            "shop/prices.inside=aiv/dict.insert/3",
            "shop/prices.named=aiv/dict.insert/3",
            "shop/prices.passed=aiv/dict.insert/3",
        ])
        .output()
        .unwrap();
    assert!(asked.status.success(), "{asked:?}");
    assert_eq!(
        String::from_utf8(asked.stdout).unwrap(),
        "shop/catalog.title is a constant
shop/catalog.tax is a constant
shop/catalog.rate is a constant
shop/catalog.open is a constant
shop/catalog.pair is a constant
shop/catalog.label is a constant
shop/catalog.greeting is a constant
shop/catalog.level is a constant
shop/catalog.seat is a constant
shop/catalog.seats is a constant
shop/visits.limit is a constant
shop/catalog.banner is a constant
shop/catalog.size is a constant
shop/catalog.letters is computed at each use
shop/catalog.owners is computed at each use
shop/catalog.ladder is computed at each use
shop/catalog.load is computed at each use
shop/prices.table is computed at each use
main.cover is computed at each use
shop/catalog.label calls shop/catalog.title 0 times
main.cover calls shop/catalog.title 2 times
shop/prices.table calls aiv/dict.insert 1000 times
shop/prices.inside calls aiv/dict.insert 1000000 times
shop/prices.named calls aiv/dict.insert 1000 times
shop/prices.passed calls aiv/dict.insert 1000 times
"
    );
}
