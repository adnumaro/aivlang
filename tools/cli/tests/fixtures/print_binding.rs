//! print_pipe writes these verbatim. syntax_acceptance adds a trailing
//! newline and checks that the command leaves the project unchanged.
pub const DIRECT: &str = "main!Print =\n  s = \"Aiv\" |> print";
pub const SEPARATE: &str = "main!Print =\n  s = \"Aiv\"\n  print(s)";
