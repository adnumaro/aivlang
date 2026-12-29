//! Start OTP with the minimum environment for each operation.
/// Spawn BEAM tools with only their runtime settings and per-operation inputs.
/// Never inherit arbitrary credentials from a deployment shell.
#[doc(hidden)]
pub fn beam_command(program: &str, inputs: &[&str]) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.env_clear();
    for &name in BEAM_ENV.iter().chain(inputs) {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command.env("ERL_CRASH_DUMP_SECONDS", "0");
    command
}

#[doc(hidden)]
pub const BEAM_ENV: &[&str] = &[
    "PATH",
    "HOME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TMPDIR",
    "TMP",
    "TEMP",
    "SYSTEMROOT",
    "SystemRoot",
    "ERL_FLAGS",
    "ERL_LIBS",
];

pub const RUNTIME: &str = include_str!("../aiv_rt.erl");
pub const VALUE: &str = include_str!("../aiv_value.erl");
pub const WORKER: &str = include_str!("../worker.erl");
pub const COMPILE: &str = include_str!("../compile.escript");
pub const PACKAGE: &str = include_str!("../package.escript");
pub const PAGES: &str = include_str!("../pages.escript");
pub const OBSERVER: &str = include_str!("../witness.escript");
pub const CASES: &str = include_str!("../cases.escript");
pub const APPLY: &str = include_str!("../apply.erl");

/// A transaction fails if nobody reads its answer, because whoever asked has to know. Its
/// host has no module of the program's runtime.
pub const PIPE: &str = "pipe_opened() -> ok.\npipe_written(Result) -> Result.";
/// A worker ends quietly. The end comes from its console, so wait for it.
const QUIET_PIPE: &str = "pipe_opened() -> console().\npipe_written({error, terminated}) -> receive after 5000 -> halt(1) end;\npipe_written(Result) -> Result.\n";
/// Ends a program that nobody reads any more.
pub const CONSOLE: &str = include_str!("../console.hrl");
/// Says in one line why a console program failed.
pub const FAILURE: &str = include_str!("../failure.hrl");
/// Writes the pages of a site for whoever judges them.
pub const JUDGE: &str = include_str!("../judge.hrl");
/// Gives the pages of a site one by one, with records that the rule of its service accepts.
pub const WALK: &str = include_str!("../walk.hrl");
/// Says who learns a field that they may not read, in the program of the walk.
pub const TWICE: &str = include_str!("../twice.hrl");

/// Build a plain JSON worker without any storage or listener code.
pub fn worker(entry: &str) -> String {
    WORKER
        .replace("$args", "[]")
        .replace("$pipe", &format!("{QUIET_PIPE}\n{CONSOLE}"))
        .replace("$invoke", "invoke(Input) -> '$entry':main(Input).")
        .replace("$entry", entry)
}
