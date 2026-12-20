#!/bin/sh
# Probe shared BEAM values separately from the Aiv compiler's import rules.
set -eu
umask 077
root=$(cd "$(dirname "$0")/../.." && pwd)
kit=${AIVK:-"$root/bin/aivk"}
case "$kit" in /*) ;; *) kit="$PWD/$kit" ;; esac
work=$(mktemp -d "${TMPDIR:-/tmp}/aiv-beam.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
(
cd "$work"
unset ERL_LIBS
export XDG_CACHE_HOME="$PWD/cache" HEX_HOME="$PWD/hex" MIX_HOME="$PWD/mix"
export ERL_FLAGS="+S 2:2 +A 1 -no_dot_erlang"
mkdir -p aiv/src gleam/src elixir denied/src
"$kit" --version
gleam --version
elixirc --version

cat >aiv/aiv.toml <<'EOF'
edition = 4
entry = "aiv_step"
[modules.aiv_step]
imports = []
exports = ["main", "step", "consume"]
EOF
cat >aiv/src/aiv_step.aivl <<'EOF'
main = Nil
step n:Int =
  n >= 0 -> Ok(n + 1)
  _ -> ~e"negative"
consume value:Result(Int,String) = case value
  Ok(n) -> n + 1
  Error("negative") -> -1
  _ -> 0
EOF
"$kit" build aiv
cat >gleam/gleam.toml <<'EOF'
name = "gleam_step"
version = "1.0.0"
target = "erlang"
EOF
cat >gleam/src/gleam_step.gleam <<'EOF'
pub fn step(n: Int) -> Result(Int, String) {
  case n >= 0 {
    True -> Ok(n + 1)
    False -> Error("negative")
  }
}
pub fn consume(value: Result(Int, String)) -> Int {
  case value {
    Ok(n) -> n + 1
    Error("negative") -> -1
    _ -> 0
  }
}
EOF
(cd gleam && gleam build --target erlang)
cat >elixir/elixir_step.ex <<'EOF'
defmodule ElixirStep do
  def step(n) when is_integer(n) and n >= 0, do: {:ok, n + 1}
  def step(n) when is_integer(n), do: {:error, "negative"}
  def consume({:ok, n}) when is_integer(n), do: n + 1
  def consume({:error, "negative"}), do: -1
  def consume(_), do: 0
end
EOF
elixirc -o elixir elixir/elixir_step.ex
cat >probe.erl <<'EOF'
-module(probe).
-export([run/0]).
run() ->
    {ok,S} = escript:extract("aiv/build/aiv_step.escript", []),
    {archive,A} = lists:keyfind(archive, 1, S),
    {ok,Files} = zip:extract(A, [memory]),
    {Beam,Bin} = lists:keyfind("aivapp@@aiv_step.beam", 1, Files),
    {module,aivapp@@aiv_step} = code:load_binary(aivapp@@aiv_step, Beam, Bin),
    {module,gleam_step} = code:load_file(gleam_step),
    {module,'Elixir.ElixirStep'} = code:load_file('Elixir.ElixirStep'),
    All = [aivapp@@aiv_step, gleam_step, 'Elixir.ElixirStep'],
    Inputs = [{0,{ok,1}}, {41,{ok,42}}, {-1,{error,<<"negative">>}},
              {1 bsl 80,{ok,(1 bsl 80) + 1}}],
    12 = length([Expected = M:step(N) || M <- All, {N,Expected} <- Inputs]),
    12 = length([Expected = To:consume(From:step(N)) ||
                 From <- All, To <- All, From =/= To, {N,Expected} <- [{41,43},{-1,-1}]]),
    {ok,X} = aivapp@@aiv_step:step(39),
    {ok,Y} = gleam_step:step(X),
    {ok,42} = 'Elixir.ElixirStep':step(Y),
    io:format("BEAM ~p: 12 values, 12 cross-language matches, chain 39 to 42~n", [self()]).
EOF
erlc probe.erl
export ERL_LIBS="$PWD/gleam/build/dev/erlang"
erl -noshell -pa elixir -s probe run -s init stop
expect_error() {
    if "$kit" check denied --json >diagnostic 2>&1 || ! grep -Eq "\"code\"[[:space:]]*:[[:space:]]*\"$1\"" diagnostic; then
        cat diagnostic >&2
        echo "Expected Aiv diagnostic $1." >&2
        exit 1
    fi
    echo "Expected rejection $1"
}
cat >denied/aiv.toml <<'EOF'
edition = 4
entry = "aiv_step"
[modules.aiv_step]
imports = ["gleam_step"]
exports = ["main", "step"]
EOF
cat >denied/src/aiv_step.aivl <<'EOF'
main = Nil
step n:Int = gleam_step.step(n)
EOF
expect_error A005
cp aiv/aiv.toml denied/aiv.toml
cat >denied/src/aiv_step.aivl <<'EOF'
main = Nil
@external(erlang, "gleam_step", "step")
step n:Int = Ok(n)
consume n:Int = n
EOF
expect_error P003
cat >denied/aiv.toml <<'EOF'
edition = 1
entry = "aiv_step"
[modules.aiv_step]
imports = []
exports = ["main", "step"]
EOF
cat >denied/src/aiv_step.aivl <<'EOF'
pub pure main() -> Nil { Nil }
@external(erlang, "gleam_step", "step")
pub pure step(n: Int) -> Result(Int, String) { Ok(n) }
EOF
expect_error A003
)
