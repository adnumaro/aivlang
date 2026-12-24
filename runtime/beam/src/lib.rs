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
pub const PACKAGE: &str = include_str!("../package.escript");
pub const OBSERVER: &str = include_str!("../witness.escript");
pub const CASES: &str = include_str!("../cases.escript");
pub const APPLY: &str = include_str!("../apply.erl");

/// Build a plain JSON worker without any storage or listener code.
pub fn worker(entry: &str) -> String {
    WORKER
        .replace("$args", "[]")
        .replace("$invoke", "invoke(Input) -> '$entry':main(Input).")
        .replace("$entry", entry)
}
