//! What authors looked for in the documentation, and the command of the Kit that answers it.
//! A trial counted the needs. See "Why the authors read documents and not lessons" in
//! docs/research/evidence.md. A need that loses its answer sends the next author back there.
use std::{fs, path::Path, process::Command};
use tempfile::{TempDir, tempdir};

/// The need, the command, and the words that its answer must hold.
const NEEDS: &[(&str, &str, &[&str])] = &[
    (
        "start a project",
        "new fresh",
        &["aivk teach names the lessons for each kind of program"],
    ),
    (
        "know what to read first",
        "teach",
        &[
            "every program: syntax library · ",
            "an outside service: contract ",
            "a web service: service ",
            "aivk teach MODULE.FUNCTION",
            "aivk teach --error CODE",
        ],
    ),
    (
        "know the rules of the syntax",
        "teach --syntax",
        &["size n Int = n", "x,y |> first second(2) print", "Order(id, amount: total)"],
    ),
    (
        "know which modules Aiv has",
        "teach --library",
        &["dict · ", "json · ", "list · ", "text · ", "clock · ", "--library=dict,text"],
    ),
    (
        "know which functions a module of Aiv has",
        "teach --library=json",
        &["json.items(Value)->List(Value)", "json.text(Value,String)->String"],
    ),
    (
        "count different values",
        "teach --library",
        &["dict · finds a value by its key, and counts different values. See --dict"],
    ),
    (
        "count different values, with an example",
        "teach --dict",
        &["fold(ids, dict.new, seen)", "dict.size("],
    ),
    (
        "use a module of Aiv that is not imported",
        "check dict",
        &["main does not import aiv/dict.", "aivk form modules/main imports+=aiv/dict"],
    ),
    (
        "use a module of the project that is not imported",
        "check price",
        &["main does not import price.", "aivk form modules/main imports+=price"],
    ),
    (
        "give a new module its contract",
        "check added",
        &["The module extra has no form", "aivk form modules/extra exports=label"],
    ),
    (
        "find the module of a function by its name",
        "discover main.label shop --name total",
        &["price.total(Int)->Int", "aivk form modules/main imports+=price"],
    ),
    (
        "find a function by its types",
        "discover main.main shop --args Int --to String",
        &["label(Int)->String"],
    ),
    (
        "write a number into a text",
        "discover main.label shop --args Int --to String",
        &["f\"$n:d\" n Int->String"],
    ),
    (
        "write a number into a text as in other languages",
        "check to_string",
        &["A template writes an Int, as in f\"$n:d\"."],
    ),
    (
        "do something with each element of a list",
        "check map",
        // The Kit takes the module away.
        &["OK · "],
    ),
    (
        "know what goes through a list",
        "teach --lists",
        &["map(xs,f) gives f(x) for each x.", "map(xs,row(user)) calls row(x,user)", "# is the position"],
    ),
    (
        "go through a list, with an example",
        "teach --loops",
        &["map(line(#))", "[x, ..rest] -> x <> \", \" <> join(rest)"],
    ),
    (
        "read JSON lines",
        "teach --worker --field --array",
        &["main r Value = r", "r@qty(0)", "json.items"],
    ),
    (
        "describe an outside service",
        "teach --contract",
        &["aivk form outbound/shop", "contracts/outbound/shop.aivl", "PlaceInput(key Key, sku String)"],
    ),
    (
        "know which characters a path takes",
        "form outbound/wiki pages.path --project wiki",
        &["A path holds letters, digits and / - . _ ~ : , @ |", "The host encodes what needs it"],
    ),
    (
        "send the same header with every request",
        "form outbound/wiki fixed --project wiki",
        &["Headers that every request carries with the same text", "Example: fixed="],
    ),
    (
        "read a header of the reply",
        "form outbound/wiki keep --project wiki",
        &["outbound.header(kept, "],
    ),
    (
        "make a call that sends nothing",
        "teach --contract",
        &["A call that sends nothing has place.inputs=none"],
    ),
    (
        "read an object whose keys are data",
        "teach --alternatives",
        &["aivk form outbound/shop Part.id={key}"],
    ),
    (
        "try a reply without the service",
        "teach --contract",
        &["samples/shop.toml", "origin='written'"],
    ),
    (
        "call the service from the program",
        "form outbound/wiki.pages --use --project wiki",
        &["aivk form modules/MODULE 'grants+=Http<wiki>'", "wiki.pages(", "Unknown(..) ->"],
    ),
    (
        "know who signs and records",
        "teach --approval",
        &["aivk contract seal", "aivk contract record"],
    ),
    (
        "understand a message",
        "teach --error U003",
        &["Write a value that the message lists."],
    ),
];

/// The most that the lessons for one kind of program may cost, in o200k tokens.
const KINDS: &[(&str, usize)] = &[
    ("every program", 700),
    ("an HTML page", 1400),
    ("JSON input", 850),
    ("an outside service", 1900),
    ("a web service", 1000),
    ("records with roles", 1250),
    ("a running service", 850),
    ("a reviewed rule", 1000),
    ("database tables", 800),
    ("an Elixir or Gleam package", 800),
];

fn kit(root: &Path, args: &str) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .current_dir(root)
        .args(args.split_whitespace())
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.success(), String::from_utf8(text).unwrap())
}

fn project(root: &Path, name: &str, main: &str) {
    let src = root.join(name).join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(root.join(name).join("aiv.toml"), "entry = \"main\"\n").unwrap();
    fs::write(src.join("price.aivl"), "total seats Int = seats * 8\n").unwrap();
    fs::write(src.join("main.aivl"), main).unwrap();
    for form in [
        "form modules/main exports=main imports=aiv/console grants=Print",
        "form modules/price exports=total",
    ] {
        let (done, text) = kit(root, &format!("{form} --project {name}"));
        assert!(done, "{text}");
    }
}

fn projects() -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let label = "main!Print = 3 |> label print\nlabel n Int = f\"$n:d\"\n";
    project(root, "shop", label);
    for (name, value) in [
        ("dict", "dict.size(dict.new) |> label print"),
        ("price", "3 |> price.total label print"),
        ("to_string", "3 |> int.to_string print"),
        ("map", "[3] |> list.map(label) list.map(print)"),
    ] {
        project(root, name, &label.replace("3 |> label print", value));
    }
    project(root, "added", "main!Print = 3 |> extra.label print\n");
    fs::write(root.join("added/src/extra.aivl"), "label n Int = f\"$n:d\"\n").unwrap();
    project(root, "wiki", label);
    let contracts = root.join("wiki/contracts/outbound");
    fs::create_dir_all(&contracts).unwrap();
    fs::write(contracts.join("wiki.aivl"), "PagesInput(title String)\nPage(id Int)\n").unwrap();
    let form = "form outbound/wiki --project wiki host=localhost port=443 timeout_ms=3000 max_bytes=1024 secret_env=none test_loopback=true body=json fixed=none keep=retry-after error=none pages.method=GET pages.path=/pages?title={title} pages.inputs=PagesInput pages.reply=Page pages.accept=200 pages.refuse=none";
    let (done, text) = kit(root, form);
    assert!(done, "{text}");
    dir
}

#[test]
fn the_kit_answers_each_need_that_authors_had() {
    let dir = projects();
    for (need, ask, words) in NEEDS {
        let (_, answer) = kit(dir.path(), ask);
        for word in *words {
            assert!(answer.contains(word), "{need}: aivk {ask}\nlacks {word}\n{answer}");
        }
    }
}

#[test]
fn the_lessons_for_each_kind_of_program_stay_small() {
    let dir = tempdir().unwrap();
    let (_, list) = kit(dir.path(), "teach");
    let tokens = tiktoken_rs::o200k_base_singleton();
    let mut kinds = Vec::new();
    for line in list.lines().skip_while(|line| !line.starts_with("every program: ")) {
        let (kind, topics) = line.split_once(": ").unwrap();
        let first = topics.split(" · ").next().unwrap().split(' ');
        let first = first.map(|topic| topic.split('[').next().unwrap());
        let first = first.filter(|topic| !["syntax", "library"].contains(topic));
        let ask = first.fold("teach --syntax --library".into(), |ask: String, topic| ask + " --" + topic);
        let (done, text): (bool, String) = kit(dir.path(), &ask);
        assert!(done, "{text}");
        let size = tokens.encode_ordinary(&text).len();
        let limit = KINDS.iter().find(|(name, _)| *name == kind).expect(kind).1;
        println!("{size:5} of {limit} · {kind}");
        assert!(size <= limit, "{kind} costs {size} tokens, more than {limit}");
        kinds.push(kind);
    }
    let limited: Vec<_> = KINDS.iter().map(|(kind, _)| *kind).collect();
    assert_eq!(kinds, limited);
}
