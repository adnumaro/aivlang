//! Count complete equations. Only the ordinary spellings below run in the Kit.
use std::{
    io::Write,
    process::{Command, Stdio},
};

const KIT: &str = env!("CARGO_BIN_EXE_aivk");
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

#[test]
fn nested_and_piped_calls_agree_on_beam() {
    let helpers = r#"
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
    for line in TWO.into_iter().chain(FIVE) {
        let mut child = Command::new(KIT)
            .arg("single")
            .env("ERL_FLAGS", "+S 1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{line}\n{helpers}").unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success() && out.stderr.is_empty(),
            "{line}: {out:?}"
        );
        assert_eq!(out.stdout, b"positive\n", "{line}");
    }
}

#[test]
fn teach_pipe_composes_in_request_order() {
    let teach = |flags: &[&str]| {
        let out = Command::new(KIT).arg("teach").args(flags).output().unwrap();
        assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let pipe = "out x y = x |> f(y) |> g\nSame as g(f(x,y)).\n";
    assert_eq!(teach(&["--pipe"]), pipe);
    assert_eq!(
        teach(&["--pipe", "--matching"]),
        format!("{pipe}{}", teach(&["--matching"]))
    );
}
