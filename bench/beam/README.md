# Shared BEAM values

For the supported Aiv imports, see [external packages](../../docs/research/external.md). Run `just external-check` to install and test the pinned adapters. The [boundary test](boundary.escript) works on a temporary copy and executes the packaged calls without a project code path. The probe below separately measures the VM representations.

Run `sh bench/beam/run.sh` after building the Kit. Set `AIVK` to select another executable. The probe needs Gleam, Elixir and Erlang/OTP on PATH. It builds three small programs in a temporary directory, with no package dependencies.

An Erlang process extracts one application module from the Aiv executable in memory. It loads the Gleam and Elixir modules, calls all three and passes raw success and error values between every ordered pair. Elixir explicitly uses `{:ok, integer}` and `{:error, binary}`.

With Aiv 0.2.0-dev.24, Gleam 1.19.2, Elixir 1.20.5 and OTP 29.0.6 on macOS, all 12 individual results and 12 cross-language pattern matches passed. A chain from Aiv through Gleam to Elixir returned 42 from 39. The earlier trial required two corrections to edition 4 spelling, one for the error literal and one for the case header.

The probe depends on internal module names and archive layout. It establishes compatibility only for the tested values. Aiv still rejects a direct import of the installed Gleam module (A005) and application `@external` attributes (P003 in edition 4, A003 in edition 1). Manually loading bytecode from Erlang provides no Aiv API stability, type checking or effect enforcement at that boundary.
