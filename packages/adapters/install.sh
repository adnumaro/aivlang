#!/bin/sh
# Install one or both reviewed Hex releases. Never read project metadata,
# compile a project, or resolve dependencies in this step.
set -eu

decimal=d965b1477e3265351fa10f545c318b057254873bee9b86b26e9ed5c474483c75
stdlib=7c69c71d8c493ae11a5184828a77110eb05a7786ebf8b25b36a72f879c3ee107
target="$PWD/bin/aiv-beam"
unset ERL_LIBS ERL_FLAGS ERL_AFLAGS ERL_ZFLAGS ERL_COMPILER_OPTIONS ELIXIR_ERL_OPTIONS
export ERL_CRASH_DUMP_SECONDS=0

sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$@"
    else
        shasum -a 256 "$@"
    fi
}

fetch() {
    curl -q --proto '=https' --fail --silent --show-error --max-time 60 \
        --max-filesize 1048576 --output "$1.tar" "https://repo.hex.pm/tarballs/$1.tar"
    printf '%s  %s.tar\n' "$2" "$1" | sha256 -c -
    mkdir "$1"
    tar -xOf "$1.tar" contents.tar.gz > "$1.tar.gz"
    tar -xzf "$1.tar.gz" -C "$1"
}

index() (
    cd "$1"
    export LC_ALL=C
    case "$1" in
        */decimal) sha256 ebin/*.beam LICENSE.txt ELIXIR-LICENSE NOTICE ;;
        */gleam_stdlib) sha256 ebin/*.beam LICENCE ;;
        *) exit 1 ;;
    esac
)

check() (
    dir="$1/$2"
    case "$2" in
        decimal)
            expected=$decimal
            probe=$(cat <<'ERLANG'
D = 'Elixir.Decimal',
C = 'Elixir.Decimal.Context',
ok = C:set((C:get())#{precision := 70}),
<<"0.3">> = D:to_string(D:add(D:new(<<"0.1">>), D:new(<<"0.2">>)), normal),
<<"-3.2">> = D:to_string(D:add(D:new(<<"2.8">>), D:new(<<"-6">>)), normal),
<<"10000000000000000000000000000000000.00000000000000000000000000000001">> =
    D:to_string(D:add(D:new(<<"9999999999999999999999999999999999">>), D:new(<<"1.00000000000000000000000000000001">>)), normal),
io:format("Decimal 3.2.1 passed on OTP ~s~n", [erlang:system_info(otp_release)]),
halt().
ERLANG
)
            ;;
        gleam_stdlib)
            expected=$stdlib
            probe=$(cat <<'ERLANG'
<<"ba", 16#301/utf8>> = 'gleam@string':reverse(<<"a", 16#301/utf8, "b">>),
<<"STRASSE">> = 'gleam@string':uppercase(<<"stra", 16#DF/utf8, "e">>),
io:format("gleam_stdlib 0.65.0 passed on OTP ~s~n", [erlang:system_info(otp_release)]),
halt().
ERLANG
)
            ;;
        *) exit 1 ;;
    esac
    printf '%s\n' "$expected" | cmp - "$dir/source.sha256"
    index "$dir" | cmp - "$dir/SHA256SUMS"
    # Each package must work on plain OTP without the other adapter or driver.
    cd "$work"
    erl +S 2:2 +A 1 -noshell -noinput -no_dot_erlang -pa "$dir/ebin" -eval "$probe"
)

compile_decimal() {
    fetch decimal-3.2.1 "$decimal"
    (
        cd decimal-3.2.1
        elixirc --no-debug-info --no-docs -o ../out lib/decimal.ex lib/decimal/*.ex
    )
    elixir_lib=$(elixir -e 'IO.write(:code.lib_dir(:elixir))')
    cp out/Elixir.Decimal.beam out/Elixir.Decimal.Context.beam \
        "$elixir_lib/ebin/Elixir.Process.beam" "$dest/decimal/ebin/"
    cp decimal-3.2.1/LICENSE.txt "$dest/decimal/"
    # Elixir 1.20.5 and Decimal 3.2.1 ship identical Apache 2.0 text.
    # The official slim Elixir image omits the license from its install tree.
    cp decimal-3.2.1/LICENSE.txt "$dest/decimal/ELIXIR-LICENSE"
    cat > "$dest/decimal/NOTICE" <<'NOTICE'
Decimal 3.2.1, Copyright 2013 Eric Meadows-Jönsson
Elixir.Process, Copyright 2012 Plataformatec, Copyright 2021 The Elixir Team
NOTICE
    printf '%s\n' "$decimal" > "$dest/decimal/source.sha256"
}

compile_gleam_stdlib() {
    fetch gleam_stdlib-0.65.0 "$stdlib"
    mkdir empty
    gleam compile-package --target erlang --no-dev --package "$work/gleam_stdlib-0.65.0" \
        --out "$work/gleam_out" --lib "$work/empty"
    cp gleam_out/ebin/gleam@string.beam gleam_out/ebin/gleam_stdlib.beam "$dest/gleam_stdlib/ebin/"
    cp gleam_stdlib-0.65.0/LICENCE "$dest/gleam_stdlib/"
    printf '%s\n' "$stdlib" > "$dest/gleam_stdlib/source.sha256"
}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
case "$#:${1-}" in
    0:) set -- decimal gleam_stdlib ;;
    1:decimal|1:gleam_stdlib) ;;
    1:--check)
        check "$target" decimal
        check "$target" gleam_stdlib
        exit ;;
    *) echo "Usage: sh packages/adapters/install.sh [--check|decimal|gleam_stdlib]" >&2; exit 2 ;;
esac

if [ -L "$PWD/bin" ] || [ -L "$target" ]; then
    echo "The Kit adapter directory must not be a symbolic link." >&2
    exit 1
fi
mkdir -p bin
stage=$(mktemp -d "$PWD/bin/.aiv-beam.XXXXXXXX")
trap 'rm -rf "$work" "$stage"' EXIT
dest="$stage/new"
(
    cd "$work"
    export ERL_COMPILER_OPTIONS='[deterministic]'
    for package do
        mkdir -p "$dest/$package/ebin"
        case "$package" in
            decimal) compile_decimal ;;
            gleam_stdlib) compile_gleam_stdlib ;;
        esac
        index "$dest/$package" > "$dest/$package/SHA256SUMS"
    done
)
for package do
    check "$dest" "$package"
done

# A single-package update leaves the sibling directory untouched.
if [ "$#" -eq 1 ]; then
    mkdir -p "$target"
    target="$target/$1"
    dest="$dest/$1"
fi
if [ -e "$target" ] || [ -L "$target" ]; then
    mv "$target" "$stage/previous"
fi
if ! mv "$dest" "$target"; then
    if [ -e "$stage/previous" ]; then mv "$stage/previous" "$target"; fi
    exit 1
fi
