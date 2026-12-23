//! Count complete equations and run the one spelling of a chain.
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
const CHAIN: &str = "main!Print = [1,2],0 |> sum label print";
const LONG_CHAIN: &str = "main!Print = [1,2],0 |> sum normalize clamp classify render print";
// Recorded spellings of old editions. They are only counted.
const TWO: [&str; 3] = [
    "main!Print = ~p(label(sum([1,2],0)))",
    "main!Print = ~p([1,2] |> sum(0) |> label)",
    "main!Print = [1,2] |> sum(0) |> label |> console.println",
];
const FIVE: [&str; 3] = [
    "main!Print = ~p(render(classify(clamp(normalize(sum([1,2],0))))))",
    "main!Print = ~p([1,2] |> sum(0) |> normalize |> clamp |> classify |> render)",
    "main!Print = [1,2] |> sum(0) |> normalize |> clamp |> classify |> render |> console.println",
];

#[test]
fn count_spellings_with_and_without_a_final_newline() {
    let o = tiktoken_rs::o200k_base_singleton();
    let c = tiktoken_rs::cl100k_base_singleton();
    let count = |s: &str| (o.encode_ordinary(s).len(), c.encode_ordinary(s).len());
    println!("(o200k_base, cl100k_base) without LF | with LF | source");
    for (line, bare, lf) in [
        (TWO[0], 15, 15),
        (TWO[1], 19, 19),
        (TWO[2], 19, 20),
        ("main!Print = ~p{[1,2],0} |> sum |> label", 18, 19),
        ("main!Print = ~p{[1,2],0} $sum $label", 18, 19),
        ("main!Print = ~p{[1,2],0} >sum >label", 18, 19),
        ("main!Print = ~p([1,2] >sum(0) >label)", 19, 19),
        ("main!Print = ~p label sum([1,2],0)", 15, 15),
        ("main!Print = [1,2],0 |> sum label ~p", 15, 16),
        (CHAIN, 14, 15),
        (LONG_CHAIN, 17, 18),
        (FIVE[0], 22, 22),
        (FIVE[1], 25, 25),
        (FIVE[2], 25, 26),
        (
            "main!Print = ~p render classify clamp normalize sum([1,2],0)",
            18,
            18,
        ),
        (
            "main!Print = [1,2],0 |> sum normalize clamp classify render ~p",
            18,
            19,
        ),
    ] {
        let plain = count(line);
        let terminated = count(&format!("{line}\n"));
        println!("{plain:?} | {terminated:?} | {line}");
        assert_eq!((plain, terminated), ((bare, bare), (lf, lf)), "{line}");
    }
}

// Spelling measurements only. The stage names are placeholders, so these
// pairs make no claims about API availability, execution or model accuracy.
#[test]
fn paired_spellings_measure_tokens_and_max_call_depth() {
    let o = tiktoken_rs::o200k_base_singleton();
    let c = tiktoken_rs::cl100k_base_singleton();
    let count = |s: &str| (o.encode_ordinary(s).len(), c.encode_ordinary(s).len());
    println!(
        "Spelling only · (o200k_base, cl100k_base) without LF | with LF | max call depth | source"
    );
    for pair in [
        [
            (
                "slug raw_title = trim_dashes(replace_spaces(remove_accents(strip_html(lower(trim(raw_title))))))",
                21,
                21,
                6,
            ),
            (
                "slug raw_title = raw_title |> trim lower strip_html remove_accents replace_spaces trim_dashes",
                19,
                20,
                0,
            ),
        ],
        [
            (
                r#"total raw_bytes = round(decimal(replace(strip(decode(raw_bytes)),"[^0-9.]","")),2)"#,
                24,
                24,
                5,
            ),
            (
                r#"total raw_bytes = raw_bytes |> decode strip replace("[^0-9.]","") decimal round(2)"#,
                23,
                23,
                1,
            ),
        ],
    ] {
        for (line, bare, lf, expected_depth) in pair {
            // These fixtures have no escaped quotes or grouping parentheses.
            let (mut depth, mut peak) = (0, 0);
            for byte in line.split('"').step_by(2).flat_map(str::bytes) {
                match byte {
                    b'(' => {
                        depth += 1;
                        peak = peak.max(depth);
                    }
                    b')' => {
                        assert!(depth > 0, "{line}");
                        depth -= 1;
                    }
                    _ => {}
                }
            }
            assert_eq!(depth, 0, "{line}");
            let plain = count(line);
            let terminated = count(&format!("{line}\n"));
            println!("{plain:?} | {terminated:?} | {peak} | {line}");
            assert_eq!((plain, terminated), ((bare, bare), (lf, lf)), "{line}");
            assert_eq!(peak, expected_depth, "{line}");
        }
    }
}

const HELPERS: &str = r#"
sum xs total = case xs
  [] -> total
  [x, ..rest] -> sum(rest,total+x)

label n =
  n < 0 -> "negative"
  n == 0 -> "zero"
  _ -> "positive"

normalize n = n * 2
clamp n = case n
  x if x > 5 -> 5
  _ -> n
classify n = n == 5
render ok = case ok
  True -> "positive"
  False -> "wrong"
"#;
const OLD_HELPERS: &str = r#"
sum xs total = case xs
  [] -> total
  [x, ..rest] -> sum(rest,total+x)

label n =
  n < 0 -> "negative"
  n == 0 -> "zero"
  _ -> "positive"

normalize n = n * 2
clamp n = case n { x if x > 5 -> 5 _ -> n }
classify n = n == 5
render ok = case ok { True -> "positive" False -> "wrong" }
"#;
#[test]
fn chains_of_two_and_five_calls_run_on_beam() {
    prints_positive("", [CHAIN, LONG_CHAIN], HELPERS);
}

// Only for old editions. The one syntax refuses the six other spellings.
#[test]
fn gone_edition_three_nested_and_piped_calls_agree_on_beam() {
    prints_positive("edition=3\n", TWO.into_iter().chain(FIVE), OLD_HELPERS);
}

fn prints_positive<'a>(edition: &str, lines: impl IntoIterator<Item = &'a str>, helpers: &str) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("aiv.toml"),
        edition.to_owned() + "entry='main'\n[modules.main]\nexports=['main']\nimports=['aiv/console']\ngrants=['Print']\n",
    )
    .unwrap();
    for line in lines {
        fs::write(root.join("src/main.aivl"), format!("{line}\n{helpers}\n")).unwrap();
        let out = Command::new(KIT)
            .arg("run")
            .arg(root)
            .env("ERL_FLAGS", "+S 1")
            .output()
            .unwrap();
        assert!(
            out.status.success() && out.stderr.is_empty(),
            "{line}: {out:?}"
        );
        assert_eq!(out.stdout, b"positive\n", "{line}");
    }
}

#[test]
fn teach_pipe_composes_in_request_order_and_runs_with_the_list_lesson() {
    let teach = |flags: &[&str]| {
        let out = Command::new(KIT).arg("teach").args(flags).output().unwrap();
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let pipe = teach(&["--pipe"]);
    let (main, rules) = pipe.split_once('\n').unwrap();
    assert_eq!(main, CHAIN);
    assert!(rules.contains("2+ stages") && rules.contains("round(2)"));
    assert!(!pipe.contains("console.println"));
    assert_eq!(
        teach(&["--pipe", "--matching"]),
        format!("{pipe}{}", teach(&["--matching"]))
    );
    let sum = teach(&["--loops=list"]);
    let program = format!("{main}\n{sum}label n =\n  n == 3 -> \"positive\"\n  _ -> \"wrong\"\n");
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("demo");
    let created = Command::new(KIT).arg("new").arg(&project).output().unwrap();
    assert!(created.status.success(), "{created:?}");
    fs::write(project.join("src/main.aivl"), &program).unwrap();
    let focused = Command::new(KIT)
        .args(["teach", "main.main"])
        .arg(project)
        .output()
        .unwrap();
    assert!(focused.status.success(), "{focused:?}");
    assert_eq!(
        focused.stdout,
        b"main->String!Print\nEdition 5 body only. A declaration without parameters is a value. With effects write ().\nname,n |> f\"$0 $1:d\" builds a String, and stages such as print can follow. Inputs and tuple indices start at zero. Use :d only and always for Int.\nprint(String)->String\nlabel(Int)->String\nsum(List(Int),Int)->Int\n"
    );
    let mut child = Command::new(KIT)
        .arg("single")
        .env("ERL_FLAGS", "+S 1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(program.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
    assert_eq!(out.stdout, b"positive\n");
}
