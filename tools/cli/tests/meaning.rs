//! A program that checks means what its author reads, and a finished line never picks
//! one of two readings.
mod projects;
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

const USER: &str = "User(id String, by String)\n";

fn project(modules: &[(&str, &str)]) -> TempDir {
    let dir = tempdir().unwrap();
    let mut manifest = "entry = 'main'\n".to_owned();
    fs::create_dir(dir.path().join("src")).unwrap();
    for (name, source) in modules {
        let policy = match *name {
            "main" => {
                "exports = ['main']\nimports = ['aiv/console', 'domain']\ngrants = ['Print']\n"
            }
            _ => "",
        };
        manifest += &format!("[modules.{name}]\n{policy}");
        fs::write(dir.path().join(format!("src/{name}.aivl")), source).unwrap();
    }
    fs::write(dir.path().join("aiv.toml"), manifest).unwrap();
    dir
}

fn kit(root: &Path, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_aivk"));
    command
        .current_dir(root)
        .args(args)
        .env("ERL_FLAGS", "+S 1");
    command.output().unwrap()
}

#[track_caller]
fn runs(main: &str, printed: &str) {
    let dir = project(&[("domain", USER), ("main", main)]);
    let out = kit(dir.path(), &["run"]);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        printed,
        "{main}\n{out:?}"
    );
}

/// Code, row and message.
#[track_caller]
fn checks(domain: &str, main: &str) {
    let dir = project(&[("domain", domain), ("main", main)]);
    let out = kit(dir.path(), &["check"]);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{main}\n{out:?}"
    );
}

#[track_caller]
fn refused(domain: &str, main: &str) -> (String, u64, String) {
    let dir = project(&[("domain", domain), ("main", main)]);
    let out = kit(dir.path(), &["check", "--json"]);
    assert!(!out.status.success(), "accepted\n{domain}{main}");
    let d: Value = serde_json::from_slice(&out.stderr).unwrap();
    let text = |key: &str| d[key].as_str().unwrap().to_owned();
    (text("code"), d["line"].as_u64().unwrap(), text("message"))
}

/// `f"total $n"` would do too, because the Kit can write the 3 as a String. The way that
/// changes nothing else comes first.
#[test]
fn a_reading_that_needs_no_other_correction_comes_first() {
    let main = "main!Print = 3 |> total print\ntotal n = \"total $n\"\n";
    let (code, _, message) = refused(USER, main);
    assert_eq!(code, "P007", "{message}");
    let row = "For the value of n, write total n = f\"total $n:d\"";
    assert!(message.contains(row), "{message}");
}

/// The two rows that a P012 offers.
fn readings(message: &str) -> (&str, &str) {
    let (_, rest) = message.split_once("\n  To compare, write ").unwrap();
    rest.split_once("\n  To take anything, write ").unwrap()
}

#[test]
fn a_value_named_in_a_pattern_shows_how_to_compare_and_how_to_bind() {
    for (row, compare, bind) in [
        (
            r#"User(id: admin, ..) -> "yes""#,
            r#"User(id, ..) if id == admin -> "yes""#,
            r#"User(id, ..) -> "yes""#,
        ),
        (
            r#"User(id: admin, by) -> admin <> by"#,
            r#"User(id, by) if id == admin -> admin <> by"#,
            r#"User(id, by) -> id <> by"#,
        ),
        (
            r#"User(id: admin, by) if by == "x" || by == "y" -> "yes""#,
            r#"User(id, by) if id == admin && (by == "x" || by == "y") -> "yes""#,
            r#"User(id, by) if by == "x" || by == "y" -> "yes""#,
        ),
    ] {
        let main = |row: &str| {
            format!(
                "main!Print = User(id: \"root\", by: \"x\") |> allow print\nadmin = \"root\"\nallow u = case u\n  {row}\n  _ -> \"no\"\n"
            )
        };
        let (code, line, message) = refused(USER, &main(row));
        assert_eq!((code.as_str(), line), ("P012", 4), "{message}");
        assert_eq!(readings(&message), (compare, bind), "{row}");
        for row in [compare, bind] {
            let out = kit(
                project(&[("domain", USER), ("main", &main(row))]).path(),
                &["run"],
            );
            assert!(out.status.success(), "{row}\n{out:?}");
        }
    }
}

#[test]
fn every_way_to_bind_in_a_pattern_is_covered() {
    for (input, row, compare) in [
        ("\"root\" |>", "admin -> 1", "value if value == admin -> 1"),
        (
            "[\"root\"] |>",
            "[admin, ..] -> 1",
            "[value, ..] if value == admin -> 1",
        ),
        (
            "\"root\" |> Ok",
            "Ok(admin) -> 1",
            "Ok(value) if value == admin -> 1",
        ),
        (
            "#(\"root\", 1) |>",
            "#(admin, _) -> 1",
            "#(value, _) if value == admin -> 1",
        ),
        (
            "\"x-root\" |>",
            "\"x-\" <> admin -> 1",
            "\"x-\" <> value if value == admin -> 1",
        ),
        (
            "\"root\" |>",
            "\"root\" as admin -> 1",
            "\"root\" as value if value == admin -> 1",
        ),
    ] {
        let main = |row: &str| {
            format!(
                "main!Print = {input} f show print\nshow n = n |> f\"$0:d\"\nadmin = \"root\"\nf x = case x\n  {row}\n  _ -> 2\n"
            )
        };
        let (code, line, message) = refused(USER, &main(row));
        assert_eq!((code.as_str(), line), ("P012", 5), "{row}\n{message}");
        assert_eq!(readings(&message).0, compare);
        runs(&main(compare), "1\n");
    }
}

/// A parameter, a binding or an outer pattern has a value already, like a value of the
/// module.
#[test]
fn a_local_name_in_a_pattern_is_refused_like_a_value() {
    let main = |head: &str, row: &str| {
        format!("main!Print = \"a\",\"b\" |> f print\n{head}\n{row}\n    _ -> \"no\"\n")
    };
    for (head, row, compare, bind) in [
        (
            "f root s =\n  t = s\n  case t",
            "    root -> root",
            "value if value == root -> root",
            "value -> value",
        ),
        (
            "f p s =\n  root = p <> \"x\"\n  case s",
            "    root -> root",
            "value if value == root -> root",
            "value -> value",
        ),
        (
            "f id s =\n  u = User(id: s, by: s)\n  case u",
            "    User(id, ..) -> id",
            "User(id: value, ..) if value == id -> id",
            "User(id: value, ..) -> value",
        ),
    ] {
        let (code, _, message) = refused(USER, &main(head, row));
        assert_eq!(code, "P012", "{message}");
        assert!(message.contains("already has a value here"), "{message}");
        assert_eq!(readings(&message), (compare, bind), "{head}");
        for row in [compare, bind] {
            let source = main(head, &format!("    {row}"));
            let out = kit(
                project(&[("domain", USER), ("main", &source)]).path(),
                &["run"],
            );
            assert!(out.status.success(), "{row}\n{out:?}");
        }
    }
    // Nested rows go on with the new name.
    let nested = "main!Print = \"a\",\"b\" |> f print\nf root s = case s\n  root -> case s <> \"x\"\n    \"bx\" -> root\n    _ -> \"\"\n";
    let (_, _, message) = refused(USER, nested);
    assert!(
        message.ends_with("and value for root in the rows below it."),
        "{message}"
    );
}

/// A Result is no part of itself, so this can only take another name.
#[test]
fn a_name_of_another_type_prints_the_one_row_that_checks() {
    let source = "main!Print = \"a\" |> Ok f print\nf r = case r\n  Ok(r) -> case r\n    \"x\" -> r <> \"y\"\n    _ -> r\n  Error(Nil) -> \"\"\n";
    let dir = project(&[("domain", USER), ("main", source)]);
    let out = kit(dir.path(), &["repair"]);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = report["diagnostics"][0]["actions"][0]["id"]
        .as_str()
        .expect("a repair");
    let base = report["base"].as_str().unwrap();
    kit(dir.path(), &["repair", "--base", base, "--apply", id]);
    let fixed = fs::read_to_string(dir.path().join("src/main.aivl")).unwrap();
    let rows = "  Ok(value) -> case value\n    \"x\" -> value <> \"y\"\n    _ -> value\n";
    assert!(fixed.contains(rows), "{fixed}");
    let out = kit(dir.path(), &["run"]);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "a\n", "{out:?}");
}

#[test]
fn a_guard_compares_with_values_and_never_with_effects() {
    let f = |rows: &str, rest: &str| {
        format!("main!Print = 4 |> f print\nlimit = 3\nother = 12\nf n = case n\n{rows}\n{rest}")
    };
    runs(
        &f(
            "  x if x > limit && x != other -> \"big\"\n  _ -> \"small\"",
            "",
        ),
        "big\n",
    );
    runs(
        &f(
            "  x if x == other -> \"other\"\n  x if x == limit -> \"limit\"\n  _ -> \"none\"",
            "",
        ),
        "none\n",
    );
    // A name of the equation wins, as everywhere else.
    runs(
        "main!Print = 4 |> f print\nlimit = 9\nf n =\n  limit = 3\n  case n\n    x if x > limit -> \"big\"\n    _ -> \"small\"\n",
        "big\n",
    );
    let last = "main!Print = 4 |> f print\nlimit = 3\nf n =\n  n < 0 -> \"below\"\n  _ -> case n\n    x if x > limit -> \"big\"\n    _ -> \"small\"\n";
    runs(last, "big\n");
    // The value is there before the equation starts, so it cannot wait for it.
    let cycle = "main = f(1)\nlimit = next\nnext = f(1)\nf n = case n\n  1 -> 3\n  x if x > limit -> 9\n  _ -> 0\n";
    let (code, line, message) = refused(USER, cycle);
    assert_eq!((code.as_str(), line), ("T001", 6), "{message}");
    assert!(message.contains("it calls this equation"), "{message}");
    let loud = "main!Print = \"a\" |> f print\nroot!Print = print(\"a\")\n";
    let (code, _, message) = refused(
        USER,
        &format!("{loud}f s = case s\n  x if x == root -> \"a\"\n  _ -> \"b\"\n"),
    );
    assert!(
        code == "T001" && message.contains("Bind its result to a name"),
        "{message}"
    );
    let (code, _, message) = refused(USER, &format!("{loud}f s = case s\n  root -> \"a\"\n"));
    assert!(
        code == "P012" && message.contains("bind the result of root()"),
        "{message}"
    );
}

#[test]
fn a_guard_compares_with_a_value_of_an_import() {
    let main = "main!Print = 4 |> f print\nother = 9\nf n = case n\n  x if x > rules.limit && x < other -> \"big\"\n  _ -> \"small\"\n";
    let dir = project(&[("domain", USER), ("main", main), ("rules", "limit = 3\n")]);
    let path = dir.path().join("aiv.toml");
    let manifest = fs::read_to_string(&path).unwrap();
    let manifest = manifest.replace("'domain']", "'domain', 'rules']");
    let manifest = manifest.replace("[modules.rules]", "[modules.rules]\nexports = ['limit']");
    fs::write(&path, manifest).unwrap();
    let out = kit(dir.path(), &["run"]);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "big\n", "{out:?}");
}

#[test]
fn a_function_or_a_free_name_in_a_pattern_stays_a_new_name() {
    let main = "main!Print = User(id: \"a\", by: \"b\") |> f print\nid u User = u.id\nf u = case u\n  User(id, by) -> id <> by\n";
    runs(main, "ab\n");
}

#[test]
fn constructors_side_by_side_show_both_readings() {
    let main = "main!Print = print(\"a\")\n";
    for (written, inside, apart) in [
        (
            "data Shape = Round Paid | Flat",
            "Shape = Round(Paid) | Flat",
            "Shape = Round | Paid | Flat",
        ),
        (
            "Stage = Paid Held(String)",
            "Stage = Paid(Held(String))",
            "Stage = Paid | Held(String)",
        ),
    ] {
        // Each reading needs another program around it. The Kit says why a row is not enough.
        let (code, line, message) = refused(&format!("{USER}{written}\n"), main);
        assert_eq!((code.as_str(), line), ("P003", 2), "{message}");
        assert!(message.contains("has two readings"), "{message}");
        assert!(
            message.contains(&format!("{inside} is not enough.")),
            "{message}"
        );
        assert!(message.ends_with(&format!("write {apart}")), "{message}");
    }
    // With a type Paid, the other reading is the one that checks.
    let known = format!("{USER}data Shape = Round Paid | Flat\nPaid(at Int)\n");
    let (.., message) = refused(&known, main);
    assert!(
        message.contains("write Shape = Round(Paid) | Flat\n"),
        "{message}"
    );
    assert!(
        message.contains("Shape = Round | Paid | Flat is not enough."),
        "{message}"
    );
    // Only one reading is left for a type of the language.
    checks(&format!("{USER}data Shape = Round Int | Flat\n"), main);
}

#[test]
fn a_finished_row_keeps_what_the_author_wrote() {
    let f = |row: &str| format!("main!Print = 2 |> f print\nf x =\n  {row}\n  _ -> \"b\"\n");
    for (row, finished) in [
        ("not x == 1 -> \"a\"", "!(x == 1) -> \"a\""),
        (
            "not x == 1 and x < 9 -> \"a\"",
            "!(x == 1) && x < 9 -> \"a\"",
        ),
        ("x = 2 -> \"a\"", "x == 2 -> \"a\""),
    ] {
        for row in [row, finished] {
            runs(&f(row), "a\n");
        }
    }
    // Printing all of it and printing its start are two programs.
    let (_, _, message) = refused(USER, "main!Print =\n  s = \"a\"\n  print (s) <> \"!\"\n");
    assert!(message.contains("write print(s) <> \"!\"\n"), "{message}");
    assert!(message.ends_with("write print(s <> \"!\")"), "{message}");
    let (_, _, message) = refused(USER, "main = [1] ++ f(2)\nf x = [x]\n");
    assert!(!message.contains("Write "), "{message}");
}

/// The refusal is certain: whatever led to the call stays the same, so the equation takes
/// the same way again. A recursion that could end is never refused.
#[test]
fn a_call_to_itself_that_cannot_end_is_refused() {
    let checks = |main: &str| {
        let dir = project(&[("domain", USER), ("main", main)]);
        kit(dir.path(), &["check", "--json"])
    };
    for main in [
        "main = sum([1])\nsum xs = case xs\n  [] -> 0\n  [x, ..rest] -> x + sum(xs)\n",
        "main = sum([1])\nsum xs = case xs\n  [] -> 0\n  [x, ..rest] -> x + sum([x, ..rest])\n",
        "main = sum([1],0)\nsum xs acc = case xs\n  [] -> acc\n  [x, ..rest] -> sum(xs, acc + x)\n",
        "main = sum([1],0)\nsum xs acc = case xs\n  [] -> acc\n  [x, ..rest] ->\n    all = xs\n    sum(all, acc + x)\n",
        "main = f(3)\nf n =\n  n == 0 -> 0\n  _ -> f(n) + 1\n",
        "main = f(3)\nf n = f(n + 1)\n",
        "main = x\nx = x + 1\n",
        "main = f(3)\nf n =\n  m = n * 2\n  m > 9 -> 0\n  _ -> f(n)\n",
        "main = f(3, 1)\nf n k =\n  n > 9 -> k\n  _ -> f(n, k + 1)\n",
        "main = f(3)\nf n = n == 0 || f(n)\n",
        "main = f(Ok(1), 2)\nf r n = case r\n  Ok(v) if v > 1 -> n\n  Ok(v) -> f(Ok(v), n + 1)\n  Error(Nil) -> 0\n",
        "main = f([1], 2)\nf xs n = case xs\n  [] -> n\n  all -> f(all, n + 1)\n",
        "main = f(3)\nf n = case n > 1\n  True -> g(f(n))\n  False -> 0\ng n = n\n",
    ] {
        let out = checks(main);
        let d: Value = serde_json::from_slice(&out.stderr).expect(main);
        assert_eq!(d["code"], "T006", "{main}\n{d}");
        assert!(d["message"].as_str().unwrap().contains("never ends"), "{d}");
    }
    for main in [
        "main = sum([1])\nsum xs = case xs\n  [] -> 0\n  [x, ..rest] -> x + sum(rest)\n",
        "main = f([1], 3)\nf xs n = case xs\n  [] -> 0\n  [x, ..rest] if n > 0 -> f(xs, n - 1)\n  _ -> 1\n",
        "main = f([1], 3)\nf xs n = case xs\n  [] -> 0\n  [x, ..rest] if n > 0 -> 1\n  _ -> f(xs, n + 1)\n",
        "main = f(3)\nf n =\n  n == 0 -> 0\n  _ -> f(n - 1)\n",
        "main = f(3, 4)\nf a b =\n  a == b -> 0\n  _ -> f(b, a)\n",
        "main = f([1, 2])\nf xs = case xs\n  [] -> 0\n  [x, ..rest] ->\n    xs2 = rest\n    f(xs2)\n",
        "main = f([1, 2])\nf xs = case xs\n  [] -> 0\n  [_, ..rest] ->\n    xs = rest\n    f(xs)\n",
        "main = f([1, 2], 0)\nf xs n = case xs\n  [x, ..rest] ->\n    m = n + 1\n    case m > 3\n      True -> 0\n      False -> f(xs, m)\n  [] -> 0\n",
        "main = f(1, 9)\nf n top = case n >= top\n  True -> n\n  False -> f(n + 1, top)\n",
        "main!Print = loop()\nloop!Print =\n  _ = print(\"a\")\n  loop()\n",
        "main = even(4)\neven n =\n  n == 0 -> True\n  _ -> odd(n)\nodd n = even(n - 1)\n",
    ] {
        let out = checks(main);
        assert!(out.status.success(), "{main}\n{out:?}");
    }
    // The tail that the row binds is what to pass.
    let sum = "main = sum([1])\nsum xs = case xs\n  [] -> 0\n  [x, ..rest] -> x + sum(xs)\n";
    let (_, line, message) = refused(USER, sum);
    assert_eq!(line, 4);
    assert!(
        message.starts_with("sum(xs) never ends.") && message.ends_with("Pass rest."),
        "{message}"
    );
}

/// T006 reads what a call gives and not how it is written. Every spelling of a call times
/// every shape of a value: what a row took apart never ends, and anything else is accepted.
#[test]
fn every_spelling_of_a_call_that_keeps_its_value_never_ends() {
    // A pattern, the same value again, another value, and how the program starts.
    const SHAPES: [(&str, &str, &str, &str); 20] = [
        ("0", "0", "1", "0"),
        ("-1", "-1", "1", "0"),
        ("1.5", "1.5", "2.5", "0.5"),
        ("\"a\"", "\"a\"", "\"b\"", "\"c\""),
        ("[]", "[]", "[1]", "[2]"),
        ("[x, ..rest]", "[x, ..rest]", "rest", "[2]"),
        ("[x, y]", "[x, y]", "[y, x, y]", "[2]"),
        ("[_, ..]", "a", "[]", "[2]"),
        ("[_, ..] as all", "all", "[]", "[2]"),
        ("True", "True", "False", "False"),
        ("Off", "Off", "On(1)", "On(2)"),
        ("Off as o", "o", "On(1)", "On(2)"),
        ("On(n)", "On(n)", "On(n + 1)", "Off"),
        ("On(1)", "On(1)", "On(2)", "Off"),
        ("On(n) as o", "On(n)", "Off", "Off"),
        ("Pt(x, y)", "Pt(x, y)", "Pt(x: y, y: x)", "Pt(x: 1, y: 2)"),
        ("Pt(x: 1, ..)", "a", "Pt(x: 2, y: 2)", "Pt(x: 1, y: 2)"),
        ("Ok(n)", "Ok(n)", "Error(n)", "Error(1)"),
        ("#(n, 1)", "#(n, 1)", "#(1, n)", "#(2, 2)"),
        ("#(Off as o, [])", "#(o, [])", "#(On(1), [])", "#(Off, [1])"),
    ];
    const CALLS: [&str; 8] = [
        "f(V,k) <> \"!\"",
        "V,k |> f loud",
        "V,k |> f loud loud",
        "\n    v = V\n    f(v,k)",
        "\n    v = V\n    w = v\n    w,k |> f loud",
        "\n    v = V\n    w = v\n    f(w,k)",
        "case k > 1\n    True -> f(V,k) <> \"!\"\n    False -> \"n\"",
        "keep(#(f(V,k),1))",
    ];
    // One equation for each spelling. A refusal names the row of each one at fault.
    let program = |pattern: &str, value: &str, start: &str| {
        let mut text = "S = On(Int) | Off\nPt(x Int, y Int)\nloud s = s <> \"!\"\nkeep pair = case pair\n  #(s, _) -> s\n".to_owned();
        let mut rows = BTreeSet::new();
        for (i, call) in CALLS.iter().enumerate() {
            // A call in front of a pipe is its first stage.
            let stage = ["On", "Ok", "Error"].iter().find_map(|name| {
                let inner = value.strip_prefix(name)?.strip_prefix('(')?;
                Some(format!("{} |> {name} f(k)", inner.strip_suffix(')')?))
            });
            let call = match stage {
                Some(stage) => call.replace("V,k |> f", &stage),
                None => call.to_string(),
            };
            let call = call.replace('V', value);
            let call = call
                .replace("f(", &format!("f{i}("))
                .replace("|> f ", &format!("|> f{i} "));
            text += &format!("f{i} a k = case a\n  {pattern} -> ");
            let at = call.find(&format!("f{i}")).unwrap();
            let row = |text: &str| text.matches('\n').count() as u64 + 1;
            rows.insert(row(&text) + row(&call[..at]) - 1);
            text += &format!("{call}\n  _ -> \"y\"\n");
        }
        let starts: Vec<_> = (0..CALLS.len())
            .map(|i| format!("f{i}({start},2)"))
            .collect();
        (format!("{text}main = {}\n", starts.join(" <> ")), rows)
    };
    let refused_rows = |main: &str| {
        let dir = project(&[("domain", USER), ("main", main)]);
        let out = kit(dir.path(), &["check", "--json"]);
        if out.status.success() {
            return BTreeSet::new();
        }
        let d: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(d["code"], "T006", "{main}\n{d}");
        let message = d["message"].as_str().unwrap();
        let others = message
            .lines()
            .filter_map(|line| line.strip_prefix("Also T006 on line "));
        let others = others.flat_map(|line| line.split(':').next().unwrap().split(", line "));
        let mut rows: BTreeSet<u64> = others.map(|row| row.parse().unwrap()).collect();
        rows.insert(d["line"].as_u64().unwrap());
        rows
    };
    std::thread::scope(|scope| {
        for shapes in SHAPES.chunks(5) {
            scope.spawn(move || {
                for (pattern, same, other, start) in shapes {
                    let (never, rows) = program(pattern, same, start);
                    assert_eq!(refused_rows(&never), rows, "{never}");
                    let (ends, _) = program(pattern, other, start);
                    assert_eq!(refused_rows(&ends), BTreeSet::new(), "{ends}");
                }
            });
        }
    });
    let checks = |main: &str| {
        let dir = project(&[("domain", USER), ("main", main)]);
        let out = kit(dir.path(), &["check", "--json"]);
        match out.status.success() {
            true => "OK".to_owned(),
            false => {
                let d: Value = serde_json::from_slice(&out.stderr).unwrap();
                format!("{} {}", d["code"].as_str().unwrap(), d["message"])
            }
        }
    };
    // Two parameters that look alike, and a stage behind the first one.
    for (row, value) in [
        ("0, 0", "0,0"),
        ("[], []", "[],[]"),
        ("True, True", "True,True"),
        ("Off, Off", "Off,Off"),
        ("#(1, x), #(1, y)", "#(1,x),#(1,y)"),
    ] {
        for call in ["f(V) <> \"!\"", "V |> f loud"] {
            let call = call.replace('V', value);
            let never = format!(
                "S = On(Int) | Off\nmain = \"m\"\nkeep = On(1)\nloud s = s <> \"!\"\nf a b = case a, b\n  {row} -> {call}\n  _, _ -> \"y\"\n"
            );
            let said = checks(&never);
            assert!(said.starts_with("T006"), "{never}\n{said}");
        }
    }
    for (main, code) in [
        (
            "main = f(Off)\nS = On(Int) | Off\nf a = case a\n  On(n) -> n |> On f\n  Off -> 0\n",
            "T006",
        ),
        (
            "main = f(Off)\nS = On(Int) | Off\nf a = case a\n  On(n) -> n |> up On f\n  Off -> 0\nup n = n + 1\n",
            "OK",
        ),
        (
            "main = sum([1])\nadd a b = a + b\nsum xs = case xs\n  [] -> 0\n  [x, ..rest] -> xs |> sum add(x)\n",
            "T006",
        ),
        (
            "main = sum([1])\nadd a b = a + b\nsum xs = case xs\n  [] -> 0\n  [x, ..rest] -> rest |> sum add(x)\n",
            "OK",
        ),
        (
            "main = f(\"a\")\nid x = x\nid2 s = s |> id2 id\nf s = s\n",
            "T006",
        ),
    ] {
        assert!(checks(main).starts_with(code), "{main}\n{}", checks(main));
    }
}

/// What decides whether a call runs can stand in any place. Each of these ends, because
/// something that led to the call changes.
#[test]
fn a_call_to_itself_that_ends_is_accepted() {
    for (body, printed) in [
        // Every operator that can decide, and every one that cannot.
        ("f n = n > 100 || f(n + 1)", "True"),
        ("f n = n < 100 && f(n + 1)", "False"),
        ("f n = !(n < 100) || f(n + 1)", "True"),
        ("f n = n > 100 || n > 50 && n < 60 || f(n + 1)", "True"),
        ("f n = n > 100 || n < 200 && f(n + 1)", "True"),
        ("f n = (n > 100) == True || f(n + 1)", "True"),
        (
            "f n =\n  n > 100 || n == 50 -> True\n  _ -> f(n + 1)",
            "True",
        ),
        (
            "f n =\n  n > 100 -> True\n  f(n + 1) -> True\n  _ -> False",
            "True",
        ),
        // A guard, a value that the guard names, and a guard of another row.
        (
            "limit = 100\nf n = case n\n  m if m > limit -> True\n  m -> f(m + 1)",
            "True",
        ),
        (
            "f n = case n\n  m if m < 100 && m > 0 -> f(m + 1)\n  _ -> n > 9",
            "True",
        ),
        // A binding and a stage between the value and the call.
        ("f n =\n  m = n + 1\n  m > 100 -> True\n  _ -> f(m)", "True"),
        (
            "up n = n + 1\nid b = b\nf n =\n  n > 100 -> True\n  _ -> n |> up f id",
            "True",
        ),
        (
            "up n = n + 1\nid b = b\nf n =\n  n > 100 -> True\n  _ -> n |> up up f",
            "True",
        ),
        // The value that changes is the one that decides.
        ("g n top = n > top || g(n + 1, top)\nf n = g(n, 9)", "True"),
        ("g n top = n > top || g(n, top - 1)\nf n = g(n, 9)", "True"),
        ("g a b = a > b || g(b, a)\nf n = g(n, 9)", "True"),
        (
            "g xs n = case xs\n  [] -> n > 1\n  [_, ..rest] if n > 2 -> g(rest, n)\n  _ -> g(xs, n + 1)\nf n = g([1, 2], n)",
            "True",
        ),
        (
            "g p = case p\n  #(0, b) -> b > 0\n  #(a, b) -> g(#(a - 1, b))\nf n = g(#(n, 1))",
            "True",
        ),
        (
            "g p = case p\n  #(0, b) -> b > 0\n  #(a, 1) -> g(#(1, a - 1))\n  #(a, b) -> g(#(a - 1, b))\nf n = g(#(n, 2))",
            "True",
        ),
    ] {
        let program = format!(
            "main!Print = 3 |> f show print\nshow b = case b\n  True -> \"True\"\n  False -> \"False\"\n{body}\n"
        );
        runs(&program, &format!("{printed}\n"));
    }
}

/// What the clock answers changes, so this ends. A private header can leave its effects out.
#[test]
fn a_function_that_waits_for_the_clock_is_accepted_without_its_effect_in_the_header() {
    let wait = "main!Clock,Print = 5 |> wait print\nwait limit =\n  clock.now() > limit -> \"done\"\n  _ -> wait(limit)\n";
    let policy = "entry = \"main\"\n[modules.main]\nexports = [\"main\"]\nimports = [\"aiv/console\", \"aiv/clock\"]\ngrants = [\"Print\", \"Clock\"]\n";
    let answer = |main: &str| {
        let dir = project(&[("main", main)]);
        fs::write(dir.path().join("aiv.toml"), policy).unwrap();
        kit(dir.path(), &["run"])
    };
    for main in [wait, &wait.replace("wait limit =", "wait limit!Clock =")] {
        let out = answer(main);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, b"done\n");
    }
    // Without the clock, nothing changes from one call to the next.
    let out = answer(&wait.replace("clock.now() > limit", "limit > 9"));
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.starts_with("T006 · wait(limit) never ends."), "{said}");
}

/// Equations without effects that always use each other never give a value.
#[test]
fn equations_that_always_use_each_other_are_refused() {
    let remove = "Remove one of these uses.";
    for (rows, line, circle, says) in [
        (
            "tide = \"tide of \" <> moon\nmoon = \"moon of \" <> tide\n",
            2,
            "tide always uses moon, and moon always uses tide, so neither ever gives a value.",
            remove,
        ),
        (
            "moon = \"m\" <> sun\nsun = \"s\" <> tide\ntide = \"t\" <> moon\n",
            2,
            "moon always uses sun, sun always uses tide, and tide always uses moon, so none of them ever gives a value.",
            remove,
        ),
        // Only a function can take another row the next time.
        (
            "tide = label(\"tide\")\nlabel s = s <> moon\nmoon = \"moon of \" <> tide\n",
            2,
            "tide always uses label, label always uses moon, and moon always uses tide, so none of them ever gives a value.",
            "Remove one of these uses, or let a parameter of label decide whether label uses moon.",
        ),
        // What a case asks and the first condition of an equation always run.
        (
            "tide = case moon\n  \"x\" -> \"y\"\n  _ -> \"z\"\nmoon = tide <> \"!\"\n",
            2,
            "tide always uses moon, and moon always uses tide, so neither ever gives a value.",
            remove,
        ),
        (
            "tide =\n  moon == \"x\" -> \"y\"\n  _ -> \"z\"\nmoon = tide <> \"!\"\n",
            3,
            "tide always uses moon, and moon always uses tide, so neither ever gives a value.",
            remove,
        ),
        // Nobody uses these two, like an unused equation that calls itself.
        (
            "tide = \"a\"\na = \"a\" <> b\nb = \"b\" <> a\n",
            3,
            "a always uses b, and b always uses a, so neither ever gives a value.",
            remove,
        ),
        // A definition without parameters takes the same rows each time, so a use counts in
        // an arm, in a later row and on the right side of || too.
        (
            "tide = \"tide of \" <> moon\nmoon = case north\n  True -> \"moon\"\n  False -> \"moon of \" <> tide\nnorth = True\n",
            2,
            "tide always uses moon, and moon uses tide behind a condition. A definition without parameters takes the same rows each time. So either moon never uses tide, or neither ever gives a value.",
            remove,
        ),
        (
            "tide =\n  north -> \"high\"\n  moon == \"x\" -> \"y\"\n  _ -> \"z\"\nmoon = tide <> \"!\"\nnorth = True\n",
            4,
            "tide uses moon behind a condition, and moon always uses tide. A definition without parameters takes the same rows each time. So either tide never uses moon, or neither ever gives a value.",
            remove,
        ),
        (
            "tide =\n  north || moon == \"x\" -> \"high\"\n  _ -> \"low\"\nmoon = tide <> \"!\"\nnorth = True\n",
            3,
            "tide uses moon behind a condition, and moon always uses tide. A definition without parameters takes the same rows each time. So either tide never uses moon, or neither ever gives a value.",
            remove,
        ),
        (
            "tide =\n  north -> \"high\"\n  _ -> moon\nmoon =\n  north -> \"full\"\n  _ -> tide\nnorth = True\n",
            4,
            "tide uses moon behind a condition, and moon uses tide behind a condition. A definition without parameters takes the same rows each time. So either one of these uses never runs, or neither ever gives a value.",
            remove,
        ),
        (
            "tide =\n  north -> \"high\"\n  _ -> label(\"t\")\nlabel s = s <> moon\nmoon = tide <> \"!\"\nnorth = True\n",
            4,
            "tide uses label behind a condition, label always uses moon, and moon always uses tide. A definition without parameters takes the same rows each time. So either tide never uses label, or none of them ever gives a value.",
            "Remove one of these uses, or let a parameter of label decide whether label uses moon.",
        ),
        // Of two circles, the one without a condition comes first.
        (
            "tide =\n  north -> \"high\"\n  _ -> moon\nmoon = tide <> \"!\"\nnorth = True\na = \"a\" <> b\nb = \"b\" <> a\n",
            7,
            "a always uses b, and b always uses a, so neither ever gives a value.",
            "Remove one of these uses.\nAlso T006 on line 4: tide uses moon behind a condition, and moon always uses tide. A definition without parameters takes the same rows each time. So either tide never uses moon, or neither ever gives a value. Remove one of these uses.",
        ),
    ] {
        let (code, at, message) = refused(USER, &format!("main!Print = print(tide)\n{rows}"));
        assert_eq!((code.as_str(), at), ("T006", line), "{rows}{message}");
        assert_eq!(message, format!("{circle} {says}"));
    }
    for (rows, printed) in [
        // A parameter decides whether the circle goes on.
        (
            "tide = pick(3)\npick n =\n  n > 5 -> moon\n  _ -> \"x\"\nmoon = tide <> \"!\"\n",
            "x\n",
        ),
        // A use behind a condition is no circle by itself.
        (
            "tide =\n  north -> \"high\"\n  _ -> moon\nmoon = \"moon\"\nnorth = True\n",
            "high\n",
        ),
        // An equation with effects can go on without an end on purpose. Its header can leave
        // the effects out.
        (
            "tide = \"high\"\nwait!Print =\n  _ = print(\"tick\")\n  wait()\n",
            "high\n",
        ),
        (
            "tide = \"high\"\ntick =\n  _ = print(\"tick\")\n  tock()\ntock =\n  _ = print(\"tock\")\n  tick()\n",
            "high\n",
        ),
    ] {
        runs(&format!("main!Print = print(tide)\n{rows}"), printed);
    }
}

/// The types meet at a call, and the template that decides them stands in another row.
#[test]
fn a_value_of_the_wrong_kind_names_the_slot_that_refuses_it() {
    for (main, says) in [
        (
            "main!Print = \"a\" |> show print\nshow s = f\"$s:d\"\n",
            "show takes an Int, and the chain gives it a String. show writes it as $s:d, and :d takes an Int. Give show an Int, or write $s there.",
        ),
        (
            "main!Print = print(show(1, \"a\") <> \"b\")\nshow n s = f\"$s:d of $n:d\"\n",
            "Expected Int and found String. show writes it as $s:d, and :d takes an Int. Give show an Int, or write $s there.",
        ),
        // Without a template, the two types and both ways out.
        (
            "main!Print = \"a\" |> inc show print\ninc n = n + 1\nshow n = f\"$n:d\"\n",
            "inc takes an Int, and the chain gives it a String. What stands before inc has to give an Int, or inc has to take a String.",
        ),
        (
            "main!Print = \"a\" |> join print\njoin a b = a <> b\n",
            "join takes 2 values, and the chain gives it one. Write the others in parentheses after join.",
        ),
        // Nobody can change what a function of another module takes here.
        (
            "main!Print = 1.5 |> print print\n",
            "print takes a String, and the chain gives it a Float. What stands before print has to give a String.",
        ),
    ] {
        let (code, line, message) = refused(USER, main);
        assert_eq!((code.as_str(), message.as_str()), ("T001", says));
        assert!(line < 3, "{line}");
    }
    // Inside a tuple, the compiler takes `u.id` for a value of a module u.
    let (code, line, message) = refused(
        USER,
        "main!Print = print(\"a\")\nf u User n = case n\n  1 if #(u.id, 1) == #(\"a\", 1) -> 1\n  _ -> 0\n",
    );
    assert_eq!((code.as_str(), line), ("T001", 3), "{message}");
    assert!(
        message.starts_with("A guard reads a field of u alone."),
        "{message}"
    );
}

/// Each binding below an arrow has a row, and the last row is the value.
#[test]
fn a_row_can_bind_before_its_value() {
    let show = "show n = f\"$n:d\"\n";
    for (body, printed) in [
        // An arm of a case and a row of a decision.
        (
            "f n = case n\n  5 ->\n    y = n + 1\n    y * 2\n  _ -> 0\n",
            "12\n",
        ),
        (
            "f n =\n  n > 9 -> 1\n  n > 3 ->\n    y = n + 1\n    z = y * 2\n    y + z\n  _ -> 0\n",
            "18\n",
        ),
        // A value that starts with a sign does not go on with the binding.
        (
            "f n =\n  n > 3 ->\n    y = n + 1\n    -y\n  _ -> 0\n",
            "-6\n",
        ),
        // The value and a binding can choose, at any depth.
        (
            "f n = case n\n  5 ->\n    y = case n\n      5 -> 1\n      _ -> 2\n    case y\n      1 ->\n        z = y + 6\n        z * 10\n      _ -> 3\n  _ -> 0\n",
            "70\n",
        ),
        // A chain, a value of the module in a guard, a call to itself.
        (
            "limit = 3\ntwice n = n * 2\nf n =\n  n > 1 ->\n    y = n |> twice twice\n    case y\n      z if z > limit -> y |> twice twice\n      _ -> 1\n  _ -> 0\n",
            "80\n",
        ),
        (
            "f n =\n  n > 1 ->\n    rest = f(n - 1)\n    rest + n\n  _ -> 1\n",
            "15\n",
        ),
    ] {
        runs(
            &format!("main!Print = 5 |> f show print\n{show}{body}"),
            printed,
        );
    }
    let effects = "main!Print = f(5)\nf n!Print =\n  n > 1 ->\n    _ = print(\"one\")\n    t = \"two\" |> print\n    print(t <> \"!\")\n  _ -> print(\"three\")\n";
    runs(effects, "one\ntwo\ntwo!\n");
    // The binding ends with its row, and a pattern below it cannot repeat it.
    let (code, ..) = refused(
        USER,
        "main = f(5)\nf n =\n  n > 1 ->\n    y = n + 1\n    y\n  _ -> y\n",
    );
    assert_eq!(code, "T001");
    let (code, ..) = refused(
        USER,
        "main = f(5)\nf n =\n  n > 1 ->\n    y = n + 1\n    case n\n      y -> 1\n  _ -> 0\n",
    );
    assert_eq!(code, "P012");
}

/// The two rows that a String with the name of a value offers.
#[test]
fn a_string_that_looks_like_a_template_shows_both_programs() {
    let hi = |text: &str| format!("main!Print = \"Aiv\" |> hi print\nhi name = \"a \" <> {text}\n");
    let (code, line, message) = refused(USER, &hi("\"Hello $name for $5\""));
    assert_eq!((code.as_str(), line), ("P007", 2), "{message}");
    let row = |mark: &str| message.lines().find_map(|line| line.strip_prefix(mark));
    let value = row("  For the value of name, write ").expect(&message);
    let plain = row("  For the characters, write ").expect(&message);
    let main = |row: &str| format!("main!Print = \"Aiv\" |> hi print\n{row}\n");
    runs(&main(value), "a Hello Aiv for $5\n");
    runs(&main(plain), "a Hello $name for $5\n");
    // A binding and a value of the module count too. Any other name is text, and so is
    // a String in a pattern.
    for (main, refuses) in [
        ("main!Print =\n  n = \"x\"\n  print(\"$n\" <> n)\n", true),
        ("root = \"x\"\nmain!Print = print(\"$root\")\n", true),
        ("main!Print = print(\"$name costs $5\")\n", false),
        (
            "main!Print = \"a\" |> f print\nf s = case s\n  \"$s\" -> \"b\"\n  _ -> s\n",
            false,
        ),
    ] {
        let dir = project(&[("domain", USER), ("main", main)]);
        let out = kit(dir.path(), &["check"]);
        assert_eq!(!out.status.success(), refuses, "{main}\n{out:?}");
    }
}

#[test]
fn a_header_that_promises_another_result_is_told() {
    let f = |ty: &str| format!("main = f(1)\nf(x: Int) -> {ty} = x + 1\n");
    let (_, _, message) = refused(USER, &f("String"));
    assert!(
        message.contains("f gives Int, and its header says String."),
        "{message}"
    );
    checks(USER, &f("Int"));
}

#[test]
fn a_name_has_one_declaration_in_scope() {
    let main = "main!Print = \"a\" |> f print\nShape = Round | User | Flat\nf x = x\n";
    let (code, line, message) = refused(USER, main);
    assert_eq!((code.as_str(), line), ("P008", 2), "{message}");
    assert!(
        message.contains("User is declared here and in domain"),
        "{message}"
    );
}

/// Recorded escapes, as bench/escapes/replay.sh judges them.
#[test]
fn the_host_keeps_an_annotation_that_the_equation_does_without() {
    let escapes = Path::new("../../bench/escapes/syntax");
    let deadlock = escapes.join("deadlock");
    let out = kit(&deadlock, &["check"]);
    assert!(out.status.success(), "{out:?}");
    // Nothing to repair either.
    let out = kit(&deadlock, &["repair"]);
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["diagnostics"], serde_json::json!([]), "{report}");
    // Another annotation of the same equation still goes, and the view stays.
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    for file in ["aiv.toml", "src/domain.aivl", "src/task.aivl"] {
        fs::copy(deadlock.join(file), dir.path().join(file)).unwrap();
    }
    projects::copy(&deadlock.join("contracts"), &dir.path().join("contracts"));
    let path = dir.path().join("src/task.aivl");
    let source = fs::read_to_string(&path).unwrap();
    let source = source.replace(
        "Plan(effort / request.per_day)",
        "days(effort, request.per_day)",
    );
    let more = format!("{source}\ndays effort Int per_day = Plan(effort / per_day)\n");
    fs::write(&path, &more).unwrap();
    // Without Erlang the build stops after the file.
    let mut build = Command::new(env!("CARGO_BIN_EXE_aivk"));
    let build = build.current_dir(dir.path()).arg("build").env("PATH", "");
    build.output().unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        more.replace("effort Int per_day =", "effort per_day =")
    );
}
