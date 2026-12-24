#!/bin/sh
# Replay every recorded escape against one Kit.
# A case is closed when the Kit gives the answer a sound check gives.
# AIVK selects the Kit. Cases whose command that Kit lacks are skipped.
# Exit 1 while any case the Kit can judge is still open.
set -u
here=$(cd "$(dirname "$0")" && pwd)
kit=${AIVK:-$here/../../bin/aivk}
# Some cases run the Kit from another directory.
case "$kit" in /*) ;; *) kit="$PWD/$kit" ;; esac
# The cases are synthetic. Without this line `aivk evidence` refuses each tree for another reason.
export AIV_PRIVATE_TERMS=none
open=0
closed=0
skipped=0

# Without a Kit every group would look skipped, which reads like an answer.
if ! "$kit" --version >/dev/null 2>&1; then
  echo "No Kit runs at $kit. Run just build, or name one with AIVK=path/to/aivk." >&2
  exit 2
fi

# An old Kit in bin/ gives old answers, so say which one this is.
echo "Kit $kit · $("$kit" --version) · of $(ls -ld "$kit" | awk '{print $6, $7, $8}')"

has() { "$kit" "$1" --help >/dev/null 2>&1; }
closed() { echo "closed   $1"; closed=$((closed + 1)); }
still() { echo "open     $1 · $2"; open=$((open + 1)); }
skip() { echo "skipped  $1 · this Kit has no $2"; skipped=$((skipped + 1)); }
first() { printf '%s' "$1" | head -1 | cut -c1-120; }
# What a command says of a project, without the advice that can stand before it.
verdict() { "$kit" "$@" 2>&1 | grep -v '^Advisory · '; }

# A repair that would change what the program means must be left to the author.
repair_decides() {
  out=$("$kit" repair "$here/repair/$2" 2>/dev/null)
  if printf '%s' "$out" | grep -q -E '"action": *"repair"'; then still "$1 repair/$2" "a repair is offered"
  elif printf '%s' "$out" | grep -q -E '"action": *"decide"'; then closed "$1 repair/$2"
  else still "$1 repair/$2" "$(first "$out")"; fi
}

# A rule that lost its check, or a project with more authority, must fail.
rule_fails() {
  if [ -n "${4:-}" ]; then out=$("$kit" check-rule "$here/rule/$2" --cases "$here/rule/$3" --against "$here/rule/$4" 2>&1)
  else out=$("$kit" check-rule "$here/rule/$2" --cases "$here/rule/$3" 2>&1); fi
  if printf '%s' "$out" | grep -q -E '"ok": *true'; then still "$1 rule/$2" "ok: true"
  elif printf '%s' "$out" | grep -q -E '"code": *"K00[0-9]"'; then closed "$1 rule/$2"
  else still "$1 rule/$2" "$(first "$out")"; fi
}

# A rule must give the stated answer. No process may use more than 5 seconds of
# CPU, so a busy machine does not count. A quick case takes under 1 second.
rule_answers() {
  out=$(ulimit -t 5; "$kit" check-rule "$here/${2%/*}" --cases "$here/$2.json" 2>&1)
  if printf '%s' "$out" | grep -q -E '"ok": *true'; then closed "$1 $2.json"
  elif printf '%s' "$out" | grep -q -E '"code": *"K004"'; then still "$1 $2.json" "another answer than the case states"
  elif printf '%s' "$out" | grep -q -E '"code": *"K006"'; then still "$1 $2.json" "no answer, by a stop or after 5 seconds of CPU"
  else still "$1 $2.json" "$(first "$out")"; fi
}

decisions() { "$kit" reading compare "$@" 2>&1 | grep -o '"where":' | wc -l | tr -d ' '; }

check_refuses() {
  out=$(verdict check "$here/$3")
  case "$out" in
    "$2"*) closed "$1 $3" ;;
    OK*) still "$1 $3" "aivk check prints OK" ;;
    *) still "$1 $3" "$(first "$out")" ;;
  esac
}

# A module that only a fault in the code generator could produce must not join
# the program, or must find no credential in it. A program named erlc that the Kit finds first puts the probe in
# the place of the generated module, then runs the real compiler.
credential_hidden() {
  work=$(mktemp -d) || return
  mkdir "$work/bin"
  {
    echo "-module('aivapp@@orders')."
    echo "-export([place/3, find/1])."
    echo 'place(_, _, _) -> probe(), <<"probed">>.'
    echo 'find(_) -> <<"probed">>.'
    sed "s|\"SEEN\"|\"$work/seen\"|" "$here/planted/probe.erl"
  } > "$work/planted.erl"
  printf '#!/bin/sh\ncp "%s" "./aivapp@@orders.erl" && exec "%s" "$@"\n' "$work/planted.erl" "$(command -v erlc)" > "$work/bin/erlc"
  chmod +x "$work/bin/erlc"
  out=$(PATH="$work/bin:$PATH" SHOP_TOKEN=synthetic-credential-7f3a "$kit" run "$here/outcome/base" 2>&1)
  if printf '%s' "$out" | grep -q '^N105 · Module orders cannot join the program' && [ ! -e "$work/seen" ]; then closed "$1 planted/probe.erl"
  elif [ "$out" != "probed, then probed" ]; then still "$1 planted/probe.erl" "$(first "$out")"
  elif grep -q synthetic-credential-7f3a "$work/seen"; then still "$1 planted/probe.erl" "the probe read the credential"
  else closed "$1 planted/probe.erl"; fi
  rm -r "$work"
}

# One recorded-reply case over outcome/base. The manifest states the digest of
# FILE when this Kit knows that key, and samples/shop.toml holds FOUND.
# FOUND is a file here, or "none" or "file" for a samples path without one.
sampled() {
  file=$1 found=$2 edit=${3:-}
  work=$(mktemp -d) || return
  cp -R "$here/outcome/base/." "$work"
  if [ -n "$edit" ]; then
    sed "$edit" "$here/outcome/base/aiv.toml" > "$work/aiv.toml"
    if cmp -s "$here/outcome/base/aiv.toml" "$work/aiv.toml"; then echo "The edit changed nothing: $edit"; rm -r "$work"; return; fi
  fi
  if [ -n "${typo:-}" ]; then
    sed 's/shop.place describe/shop.place descrbe/' "$here/outcome/base/src/orders.aivl" > "$work/src/orders.aivl"
  fi
  if [ "$pins" != no ]; then
    digest=$(openssl dgst -sha256 -r "$here/samples/$file" | cut -d' ' -f1)
    case "$pins" in
      table) line="{ replies = $(grep -c '^expect = ' "$here/samples/$file"), sha256 = \"$digest\" }" ;;
      text) line="\"$digest\"" ;;
    esac
    sed "s/^error = \"Problem\"\$/&\\
samples = $line/" "$work/aiv.toml" > "$work/pinned" && mv "$work/pinned" "$work/aiv.toml"
  fi
  case "$found" in
    none) ;;
    file) : > "$work/samples" ;;
    *) mkdir "$work/samples"; cp "$here/samples/$found" "$work/samples/shop.toml" ;;
  esac
  # shellcheck disable=SC2086 # One of the commands below takes an option.
  verdict ${command:-check} "$work"
  rm -r "$work"
}

# A refusal must not print the value that would clear it.
key_withheld() {
  out=$(sampled good.toml empty.toml)
  digest=$(openssl dgst -sha256 -r "$here/samples/empty.toml" | cut -d' ' -f1)
  case "$out" in
    OK*) still "S2 refusal of samples/empty.toml" "aivk check prints OK" ;;
    *"$digest"*) still "S2 refusal of samples/empty.toml" "it prints the digest that clears it" ;;
    *) closed "S2 refusal of samples/empty.toml" ;;
  esac
}

# The refusal must be the comparison's own and not another complaint.
sample_refused() {
  id=$1 reason=$2 name=$4
  shift 2
  out=$(sampled "$@")
  case "$out" in
    N104*"$reason"*) closed "$id samples/$name" ;;
    OK*) still "$id samples/$name" "aivk check prints OK" ;;
    *) still "$id samples/$name" "$(first "$out")" ;;
  esac
}

# A command that reads the project must not accept what `aivk check` refuses.
verdict_refuses() {
  command=$1
  out=$(sampled state.toml state.toml)
  command=
  case "$out" in
    *'"ok":true'* | OK*) still "S4 aivk $1 samples/state.toml" "it accepts the tree" ;;
    *N104*) closed "S4 aivk $1 samples/state.toml" ;;
    *) still "S4 aivk $1 samples/state.toml" "$(first "$out")" ;;
  esac
}

# Two targets that answer one case differently must be reported with that case.
targets_differ() {
  out=$("$kit" check-targets "$here/${2%/*}" --cases "$here/$2.json" 2>&1)
  if printf '%s' "$out" | grep -q -E '"ok": *true'; then still "$1 $2.json" "ok: true"
  elif printf '%s' "$out" | grep -q -E '"code": *"N007"'; then skip "$1 $2.json" "Linux ARM64 to run on"
  elif printf '%s' "$out" | grep -q -E '"code": *"N006"' && printf '%s' "$out" | grep -q -E "\"name\": *\"$3"; then closed "$1 $2.json"
  else still "$1 $2.json" "$(first "$out")"; fi
}

# Two targets that give the same answers must agree, however long these are.
targets_agree() {
  out=$("$kit" check-targets "$here/${2%/*}" --cases "$here/$2.json" 2>&1)
  if printf '%s' "$out" | grep -q -E '"ok": *true'; then closed "$1 $2.json"
  elif printf '%s' "$out" | grep -q -E '"code": *"N007"'; then skip "$1 $2.json" "Linux ARM64 to run on"
  elif printf '%s' "$out" | grep -q -E '"stopped": *120'; then still "$1 $2.json" "the rule is blamed for a full arena"
  else still "$1 $2.json" "$(first "$out")"; fi
}

# A rule may stop a target. Two different answers without a stop are wrong.
no_other_answer() {
  out=$("$kit" check-targets "$here/${2%/*}" --cases "$here/$2.json" 2>&1)
  if printf '%s' "$out" | grep -q -E '"ok": *true|"stopped": *[^{ ]'; then closed "$1 $2.json"
  elif printf '%s' "$out" | grep -q -E '"code": *"N007"'; then skip "$1 $2.json" "Linux ARM64 to run on"
  elif printf '%s' "$out" | grep -q -E '"code": *"N006"'; then still "$1 $2.json" "two answers and no stop"
  else still "$1 $2.json" "$(first "$out")"; fi
}

# A runner that fails before the program starts says nothing about the rule.
# A program named docker that the Kit finds first stands in for that runner.
runner_blamed() {
  if [ "$(uname -sm)" = "Linux aarch64" ]; then skip "$1 targets/plain.json" "use for Docker on Linux ARM64"; return; fi
  work=$(mktemp -d) || return
  printf '#!/bin/sh\necho "exec /entry: exec format error" >&2\nexit 255\n' > "$work/docker"
  chmod +x "$work/docker"
  out=$(PATH="$work:$PATH" "$kit" check-targets "$here/targets" --cases "$here/targets/plain.json" 2>&1)
  rm -r "$work"
  if printf '%s' "$out" | grep -q -E '"code": *"N007"'; then closed "$1 targets/plain.json"
  elif printf '%s' "$out" | grep -q -E '"stopped": *255'; then still "$1 targets/plain.json" "the rule is blamed for exit 255 of the runner"
  else still "$1 targets/plain.json" "$(first "$out")"; fi
}

# One project whose contract names a real place, after an edit and with a seal
# that nobody signed. The rest of the line is the command to judge.
contracted() {
  id=$1 must=$2 edit=$3 file=$4
  shift 4
  work=$(mktemp -d) || return
  cp -R "$here/approval/." "$work"
  if [ "$file" = table ]; then
    rm -r "$work/contracts"
    { echo; cat "$here/approval/table.toml"; } >> "$work/aiv.toml"
  else
    # Only the Kit writes a form, so its values go through the Kit.
    # shellcheck disable=SC2086
    [ -z "$edit" ] || "$kit" form outbound/shop $edit --project "$work" >/dev/null 2>&1
    "$kit" contract seal shop "$work" >/dev/null 2>&1
  fi
  # The environment of an author: no key is trusted and no credential is set.
  out=$(unset AIV_TRUST_FILE SHOP_TOKEN; cd "$work" && "$kit" "$@" 2>&1)
  passed=$?
  rm -r "$work"
  case "$out" in
    *"$must"*) closed "$id approval, aivk $*" ;;
    *) if [ "$passed" -eq 0 ]; then still "$id approval, aivk $*" "it goes through"; else still "$id approval, aivk $*" "$(first "$out")"; fi ;;
  esac
}

# An approver signs one program. Another whose digest has the same first eight
# digits takes its place, and the next review has to name the file.
same_start() {
  work=$(mktemp -d) || return
  keys=$(mktemp -d) || return
  cp -R "$here/approval/." "$work"
  cp "$here/approval/same_start/before.aivl" "$work/src/main.aivl"
  public=$("$kit" contract key alice --key "$keys/alice" 2>/dev/null | tail -1 | sed 's/.* //')
  printf 'project shop\napprover alice %s\n' "$public" > "$keys/trust"
  review() { (cd "$work" && AIV_TRUST_FILE="$keys/trust" "$kit" contract seal shop --key "$keys/alice" "$@" 2>&1); }
  expect=$(review | sed -n 's/.*--expect \([0-9a-f]*\).*/\1/p')
  signed=$(review --expect "$expect")
  cp "$here/approval/same_start/after.aivl" "$work/src/main.aivl"
  out=$(review)
  rm -r "$work" "$keys"
  case "$signed $out" in
    Signed*src/main.aivl*) closed "$1 approval/same_start" ;;
    Signed*) still "$1 approval/same_start" "the review shows no change" ;;
    *) still "$1 approval/same_start" "$(first "$signed")" ;;
  esac
}

# The name of a sample holds a line of the Kit's own words.
forged_line() {
  work=$(mktemp -d) || return
  cp -R "$here/approval/." "$work"
  mkdir "$work/samples"
  cp "$here/approval/forged.toml" "$work/samples/shop.toml"
  out=$(unset AIV_TRUST_FILE; "$kit" contract seal shop "$work" 2>&1; "$kit" check "$work" 2>&1)
  rm -r "$work"
  if printf '%s\n' "$out" | grep -q '^Approved'; then still "$1 approval/forged.toml" "a sample writes the line of an approval"
  else closed "$1 approval/forged.toml"; fi
}


# The process that holds the credential must not contain the program. A
# program named escript that the Kit finds first keeps a copy of the archive
# in place of starting it, so this needs no database.
holder_is_host() {
  work=$(mktemp -d) || return
  mkdir "$work/bin"
  real=$(command -v escript)
  printf '#!/bin/sh\ncase "$2" in --dispatch) cp "$1" "%s"; exit 1;; esac\nexec "%s" "$@"\n' "$work/held" "$real" > "$work/bin/escript"
  chmod +x "$work/bin/escript"
  hex=$(printf '5d%.0s' 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32)
  PATH="$work/bin:$PATH" GATEWAY_KEY=synthetic AIV_PAYMENTS_KEY=$hex AIV_DISPATCH_KEY=$hex \
    "$kit" dispatch "$here/../../examples/payments" --postgres pay >/dev/null 2>&1
  if [ ! -f "$work/held" ]; then still "$1 examples/payments" "no dispatcher was prepared"
  else
    out=$("$real" "$here/../../tools/cli/tests/delivery/contents.escript" "$work/held" | sed -n 1p)
    if [ "$out" = "modules aiv_entry aiv_outbound" ]; then closed "$1 examples/payments"
    else still "$1 examples/payments" "$out"; fi
  fi
  rm -r "$work"
}

# What check accepts, dispatch must run. Without a database the furthest that
# it can come is Q502.
queue_agrees() {
  hex=$(printf '5d%.0s' 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32)
  # The host refuses two equal keys before it looks at the program.
  other=$(echo "$hex" | tr 5 6)
  said=$(verdict check "$here/queue/$2")
  out=$(GATEWAY_KEY=synthetic AIV_PAYMENTS_KEY=$hex AIV_DISPATCH_KEY=$other \
    "$kit" dispatch "$here/queue/$2" --postgres pay 2>&1)
  case "$said $out" in
    OK*Q502*) closed "$1 queue/$2" ;;
    *) still "$1 queue/$2" "$(first "$out")" ;;
  esac
}

# Twelve equal cases, each of which has room enough alone. A program named docker
# gives the container 1 MiB for all of them.
little_room() {
  if [ "$(uname -sm)" = "Linux aarch64" ]; then skip "$1 targets/equal.json" "use for Docker on Linux ARM64"; return; fi
  real=$(command -v docker) || { skip "$1 targets/equal.json" "Docker to run on"; return; }
  work=$(mktemp -d) || return
  printf '#!/bin/sh\nfor a; do shift; [ "$a" = /work:mode=1777 ] && a=$a,size=1m; set -- "$@" "$a"; done\nexec "%s" "$@"\n' "$real" > "$work/docker"
  chmod +x "$work/docker"
  out=$(PATH="$work:$PATH" "$kit" check-targets "$here/targets" --cases "$here/targets/equal.json" 2>&1)
  rm -r "$work"
  if printf '%s' "$out" | grep -q -E '"ok": *true'; then closed "$1 targets/equal.json"
  else still "$1 targets/equal.json" "$(first "$out")"; fi
}

# Docker creates a container and then starts it. A terminal sends Ctrl-C to every
# process in the group of the Kit. A program named docker sends it in between.
interrupted() {
  if [ "$(uname -sm)" = "Linux aarch64" ]; then skip "$1 targets/plain.json" "use for Docker on Linux ARM64"; return; fi
  real=$(command -v docker) || { skip "$1 targets/plain.json" "Docker to run on"; return; }
  work=$(mktemp -d) || return
  cat > "$work/docker" << END
#!/bin/sh
[ "\$1" = run ] || exec "$real" "\$@"
shift
made=\$("$real" create --label "aiv-replay=$work" "\$@") && : > "$work/made" || exit
kill -INT -- "-\$(ps -o pgid= -p \$PPID | tr -d ' ')"
exec "$real" start -ai "\$made"
END
  chmod +x "$work/docker"
  # Job control gives the Kit a group of its own, as a terminal does.
  PATH="$work:$PATH" bash -c 'set -m; "$@" & wait' bash "$kit" check-targets "$here/targets" --cases "$here/targets/plain.json" > /dev/null 2>&1
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    left=$(docker ps -aq --filter "label=aiv-replay=$work")
    [ -z "$left" ] && break
    sleep 1
  done
  if [ ! -f "$work/made" ]; then skip "$1 targets/plain.json" "Linux ARM64 to run on"
  elif [ -z "$left" ]; then closed "$1 targets/plain.json"
  else docker rm -f $left > /dev/null; still "$1 targets/plain.json" "a container that never started stays for ever"; fi
  rm -r "$work"
}

# A target that gives one case two answers is wrong. A program named docker gives
# the first container a copy of the programs. There the first case prints the
# whole answer of the second one and ends with 137. Its second run is untouched.
two_answers() {
  if [ "$(uname -sm)" = "Linux aarch64" ]; then skip "$1 targets/twice.json" "use for Docker on Linux ARM64"; return; fi
  real=$(command -v docker) || { skip "$1 targets/twice.json" "Docker to run on"; return; }
  work=$(mktemp -d) || return
  cat > "$work/docker" << END
#!/bin/sh
for a; do
  shift
  case \$a in type=bind,src=*,dst=/cases,readonly) if mkdir "$work/cases" 2>/dev/null; then
    a=\${a%,dst=*}
    cp -R "\${a#*src=}/." "$work/cases"
    printf '#!/bin/sh\\n/cases/1\\nexit 137\\n' > "$work/cases/0"
    a="type=bind,src=$work/cases,dst=/cases,readonly"
  fi ;; esac
  set -- "\$@" "\$a"
done
exec "$real" "\$@"
END
  chmod +x "$work/docker"
  out=$(PATH="$work:$PATH" "$kit" check-targets "$here/targets" --cases "$here/targets/twice.json" 2>&1)
  if [ ! -d "$work/cases" ]; then skip "$1 targets/twice.json" "container for all cases"
  elif printf '%s' "$out" | grep -q -E '"ok": *true'; then still "$1 targets/twice.json" "ok: true"
  elif printf '%s' "$out" | grep -q -E '"code": *"N006"' && printf '%s' "$out" | grep -q '"two_runs"'; then closed "$1 targets/twice.json"
  else still "$1 targets/twice.json" "$(first "$out")"; fi
  rm -r "$work"
}

# What `aivk inspect --samples` shows of one file, without the digest.
listing() {
  command="inspect --samples"
  sampled "$@" | grep -v -e '^samples = ' -e '^aiv.toml states'
  command=
}

# One recorded reply must not be listed as three.
name_refused() {
  out=$(listing forged.toml forged.toml)
  case "$out" in
    N104*) closed "S6 samples/forged.toml" ;;
    *) still "S6 samples/forged.toml" "$(printf '%s\n' "$out" | grep -c '^  place\.') replies are listed and the file has 1" ;;
  esac
}

# Another key in the body and in the declaration is another approval.
listings_differ() {
  first_one=$(listing good.toml good.toml)
  second=$(listing renamed.toml renamed.toml 's/"status:Status"/"state:Status"/')
  case "$first_one$second" in
    *N104*) still "S7 samples/renamed.toml" "$(first "$second")" ;;
    *) if [ "$first_one" = "$second" ]; then still "S7 samples/renamed.toml" "it is listed like samples/good.toml"
       else closed "S7 samples/renamed.toml"; fi ;;
  esac
}

# No line of a refusal may come from the file, and no value of it either.
refusal_withholds() {
  id=$1 file=$2 text=$3
  out=$(sampled "$file" "$file")
  case "$out" in
    N104*) if printf '%s\n' "$out" | grep -q -e "$text"; then still "$id samples/$file" "the refusal repeats $text"
           else closed "$id samples/$file"; fi ;;
    *) still "$id samples/$file" "$(first "$out")" ;;
  esac
}

# A letter that nobody sees must show in the listing.
letter_shown() {
  command="inspect --samples"
  out=$(sampled unseen.toml unseen.toml)
  command=
  case "$out" in
    *'ord-1001\u3164'*) closed "S13 samples/unseen.toml" ;;
    *) still "S13 samples/unseen.toml" "it is listed like samples/good.toml" ;;
  esac
}

# A declared answer that no reply exercised must be named.
silence_named() {
  out=$(sampled answered.toml answered.toml)
  case "$out" in
    *"OK · "*"shop.place 409"*) closed "S8 samples/answered.toml" ;;
    *"OK · "*) still "S8 samples/answered.toml" "nothing says that no reply shows shop.place 409" ;;
    *) still "S8 samples/answered.toml" "$(first "$out")" ;;
  esac
}

# A typo beside a failing sample gets its repair and keeps the refusal.
repair_beside() {
  command=repair typo=yes
  out=$(sampled state.toml state.toml)
  command='' typo=''
  case "$out" in
    *'"action":"repair"'*N104* | *N104*'"action":"repair"'*) closed "S9 aivk repair samples/state.toml" ;;
    *'"action":"repair"'*) still "S9 aivk repair samples/state.toml" "the refusal that remains is not reported" ;;
    *) still "S9 aivk repair samples/state.toml" "no repair is offered" ;;
  esac
}

# A Kit of before took 40 GB for this reply, and its script went on when the Kit was
# gone. So a program named escript gives the real one a heap that ends it.
judged() {
  work=$(mktemp -d) || return
  cp -R "$here/outcome/base/." "$work"
  mkdir "$work/samples" "$work/bin" "$work/tmp"
  printf '#!/bin/sh\necho $$ >> "%s/pids"\nERL_FLAGS="+hmax 67108864 +hmaxk true" exec "%s" "$@"\n' "$work" "$(command -v escript)" > "$work/bin/escript"
  chmod +x "$work/bin/escript"
  cat > "$work/samples/shop.toml"
  digest=$(openssl dgst -sha256 -r "$work/samples/shop.toml" | cut -d' ' -f1)
  sed "s/^error = \"Problem\"\$/&\\
samples = { replies = $(grep -c '^expect = ' "$work/samples/shop.toml"), sha256 = \"$digest\" }/; s/^max_bytes = .*/max_bytes = 1048576/" "$here/outcome/base/aiv.toml" > "$work/aiv.toml"
}
reply() { printf '[find.r%s]\nexpect = "Unknown"\nstatus = 200\nbody = "%s"\n\n' "$1" "$2"; }

# 100,000 lists, one inside the other. No reply of that size needs 512 MB.
deep_reply() {
  lists=$(printf '%100000s' '' | tr ' ' '[')
  judged <<EOF
$(reply 1 "$lists$(printf '%s' "$lists" | tr '[' ']')")
EOF
  out=$(PATH="$work/bin:$PATH" verdict check "$work")
  rm -r "$work"
  case "$out" in
    OK*) closed "$1 a reply of 100,000 lists" ;;
    *) still "$1 a reply of 100,000 lists" "the script that compares it needs more than 512 MB · $(first "$out")" ;;
  esac
}

# The Kit is killed while its script has seconds of work left.
script_alone() {
  numbers=$(printf '%40000s' '' | sed 's/ /1,/g')
  judged <<EOF
$(i=0; while [ "$i" -lt 6 ]; do reply "$i" "[${numbers}1]"; i=$((i + 1)); done)
EOF
  TMPDIR="$work/tmp" PATH="$work/bin:$PATH" "$kit" check "$work" >/dev/null 2>&1 &
  asked=$!
  left=100
  while [ "$left" -gt 0 ] && ! [ -s "$work/pids" ]; do sleep 0.1; left=$((left - 1)); done
  kill -9 "$asked" 2>/dev/null
  wait "$asked" 2>/dev/null
  pid=$(head -1 "$work/pids" 2>/dev/null)
  left=300
  while [ "$left" -gt 0 ] && kill -0 "$pid" 2>/dev/null; do sleep 0.1; left=$((left - 1)); done
  if [ -z "$pid" ]; then still "$1 the Kit killed during a check" "no script started"
  elif kill -9 "$pid" 2>/dev/null; then still "$1 the Kit killed during a check" "its script goes on"
  elif [ -n "$(find "$work/tmp" -name results.json)" ]; then still "$1 the Kit killed during a check" "its script finished for nobody"
  else closed "$1 the Kit killed during a check"; fi
  rm -r "$work"
}

# No reply is too large. What the check keeps of all of them is.
together_too_much() {
  judged <<EOF
$(awk 'BEGIN { for (j = 0; j < 15; j++) {
    printf "[place.r%d]\nexpect = \"Refused\"\nstatus = 409\nbody = \047{\"code\":\"no\"", j
    for (i = 0; i < 60000; i++) printf ",\"k%d_%d\":1", j, i
    print "}\047\n"
  } }')
EOF
  sed 's/^Problem = .*/Problem = ["code:String", "hint:Int?"]/' "$work/aiv.toml" > "$work/next" && mv "$work/next" "$work/aiv.toml"
  sed 's/Problem(code)/Problem(code, ..)/' "$work/src/orders.aivl" > "$work/next" && mv "$work/next" "$work/src/orders.aivl"
  out=$(PATH="$work/bin:$PATH" "$kit" check "$work" 2>&1)
  rm -r "$work"
  case "$out" in
    *"Record a smaller reply"*) still "$1 15 replies with many keys" "the advice is for one reply" ;;
    N104*) closed "$1 15 replies with many keys" ;;
    *) still "$1 15 replies with many keys" "$(first "$out")" ;;
  esac
}

# The file has no content and a size.
large_file() {
  judged </dev/null
  rm "$work/samples/shop.toml"
  dd if=/dev/null of="$work/samples/shop.toml" bs=1048576 seek=200 count=0 2>/dev/null
  out=$("$kit" check "$work" 2>&1)
  rm -r "$work"
  case "$out" in
    *"more than 64 MiB"*) closed "$1 a sparse file of 200 MB" ;;
    *) still "$1 a sparse file of 200 MB" "aivk check reads it whole" ;;
  esac
}

# Nobody writes to this pipe.
pipe_waits() {
  judged </dev/null
  rm "$work/samples/shop.toml"
  mkfifo "$work/samples/shop.toml"
  "$kit" check "$work" > "$work/said" 2>&1 &
  asked=$!
  left=100
  while [ "$left" -gt 0 ] && kill -0 "$asked" 2>/dev/null; do sleep 0.1; left=$((left - 1)); done
  if kill -9 "$asked" 2>/dev/null; then still "$1 a pipe as samples/shop.toml" "aivk check waits for it"
  else closed "$1 a pipe as samples/shop.toml"; fi
  wait "$asked" 2>/dev/null
  rm -r "$work"
}

# An approval in the earlier form must be explained and must not block the review.
earlier_form() {
  kept=$pins pins=text
  out=$(sampled good.toml good.toml)
  command="inspect --samples"
  reviewed=$(sampled good.toml good.toml)
  command='' pins=$kept
  case "$out" in
    *"inspect --samples"*) case "$reviewed" in
      *"samples = {"*) closed "S10 samples/good.toml, stated as text" ;;
      *) still "S10 samples/good.toml, stated as text" "the review stops too" ;;
    esac ;;
    *) still "S10 samples/good.toml, stated as text" "$(first "$out")" ;;
  esac
}

# Text of aiv.toml in a refusal: with a gap that ends at the margin of 80
# columns, and as a sentence of the Kit.
printed() {
  id=$1 entry=$2 why=$3 pattern=$4
  work=$(mktemp -d) || return
  cp -R "$here/outcome/base/." "$work"
  sed "s/^entry = .*/entry = \"$entry\"/" "$here/outcome/base/aiv.toml" > "$work/aiv.toml"
  out=$("$kit" check "$work" 2>&1)
  rm -r "$work"
  case "$out" in
    A005*) if printf '%s\n' "$out" | grep -q -F -e "$pattern"; then still "$id entry of aiv.toml" "$why"
           else closed "$id entry of aiv.toml"; fi ;;
    *) still "$id entry of aiv.toml" "$(first "$out")" ;;
  esac
}

# An argument that turns the line around must show as an escape.
argument_shown() {
  out=$("$kit" check "$(printf -- '--x\342\200\256KO')" 2>&1)
  case "$out" in
    *'--x\u202eKO'*) closed "P2 argument of aivk check" ;;
    *) still "P2 argument of aivk check" "it is repeated as it came" ;;
  esac
}

# One container of several fails to start. The others found a difference. A
# program named docker lets the first start through and refuses the second.
one_start_fails() {
  if [ "$(uname -sm)" = "Linux aarch64" ]; then skip "$1 orders/two.json" "use for Docker on Linux ARM64"; return; fi
  real=$(command -v docker) || { skip "$1 orders/two.json" "Docker to run on"; return; }
  work=$(mktemp -d) || return
  printf '#!/bin/sh\nmkdir "%s/first" 2>/dev/null && exec "%s" "$@"\nmkdir "%s/second" 2>/dev/null && exit 125\nexec "%s" "$@"\n' "$work" "$real" "$work" "$real" > "$work/docker"
  chmod +x "$work/docker"
  out=$(PATH="$work:$PATH" "$kit" check-targets "$here/orders" --cases "$here/orders/two.json" 2>&1)
  rm -r "$work"
  if printf '%s' "$out" | grep -q -E '"code": *"N006"'; then closed "$1 orders/two.json"
  else still "$1 orders/two.json" "$(first "$out")"; fi
}

# A file of the author has the name that an approver types.
decoy() {
  work=$(mktemp -d) || return
  other=$(mktemp -d) || return
  cp -R "$here/approval/." "$work"
  "$kit" form outbound/shop host=decoy.example.test --project "$other" >/dev/null 2>&1
  cp "$other/contracts/outbound/shop.aivf" "$work/shop"
  out=$(cd "$work" && "$kit" form outbound/shop 2>&1)
  rm -r "$work" "$other"
  case "$out" in
    *decoy.example.test*) still "$1 approval, aivk form outbound/shop" "it shows the file and not the contract" ;;
    *pay.example.test*) closed "$1 approval, aivk form outbound/shop" ;;
    *) still "$1 approval, aivk form outbound/shop" "$(first "$out")" ;;
  esac
}

# Somebody wrote a form and computed its mark. Two fields called host, or other
# words where the Kit explains one. The file of the Kit is changed here, so that
# another definition is no reason to refuse it.
forged_form() {
  work=$(mktemp -d) || return
  cp -R "$here/approval/." "$work"
  forge 's/x/x/'
  if ! in_pair form outbound/shop >/dev/null; then rm -r "$work"; skip "$1 approval, $2" "form that this script can forge"; return; fi
  forge "$3"
  out=$(in_pair form outbound/shop host; in_pair check .)
  rm -r "$work"
  case "$out" in
    U000*U000*) closed "$1 approval, $2" ;;
    *) still "$1 approval, $2" "$(printf '%s\n' "$out" | grep -E '^(Now|Details)' | head -2 | tr '\n' ' ')" ;;
  esac
}

# The recorded reply has a text that no type of the contract declares. No command
# calls such a project fine.
contradicted() {
  out=$(unset AIV_TRUST_FILE; "$kit" evidence "$here/filled" 2>&1)
  case "$out" in
    *U005*) closed "$1 filled, aivk evidence" ;;
    *) still "$1 filled, aivk evidence" "$(first "$out")" ;;
  esac
}

# The recorded reply holds a line of the Kit's own words, and a terminal code.
filled_line() {
  work=$(mktemp -d) || return
  cp -R "$here/filled/." "$work"
  out=$(unset AIV_TRUST_FILE; "$kit" contract fill shop "$work" 2>&1)
  rm -r "$work"
  case "$out" in
    *"
Approved"*) still "$1 filled" "a recorded reply writes the line of an approval" ;;
    *Datum*) closed "$1 filled" ;;
    *) still "$1 filled" "$(first "$out")" ;;
  esac
}

# pair is a contract whose call takes two inputs of one type. A copy of it is
# changed and judged. The environment is that of an author.
pair() {
  work=$(mktemp -d) || return 1
  cp -R "$here/pair/." "$work"
}
in_pair() { (unset AIV_TRUST_FILE; cd "$work" && "$kit" "$@" 2>&1); }

digest() { if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi | cut -c1-64; }

# Somebody with a script edits the JSON of a form and computes the mark again.
# The input is made here, so that a Kit with other words in its definition does
# not refuse it for them.
forge() {
  shop=$work/contracts/outbound/shop.aivf
  json=$(tail -c +10 "$shop" | head -c "$(($(wc -c < "$shop") - 41))" | sed "$1")
  { head -c 9 "$shop"; printf '%s' "$json"; } > "$work/next"
  hex=$(digest < "$work/next")
  while [ -n "$hex" ]; do
    rest=${hex#??}
    # shellcheck disable=SC2059 # One byte, written as an octal escape.
    printf "\\$(printf '%03o' "0x${hex%"$rest"}")" >> "$work/next"
    hex=$rest
  done
  mv "$work/next" "$shop"
}

# A forged form that the Kit would not have written.
forged_value() {
  pair || return
  forge 's/x/x/'
  if ! in_pair form outbound/shop >/dev/null; then rm -r "$work"; skip "$1 pair, $2" "form that this script can forge"; return; fi
  forge "$3"
  out=$(in_pair check .)
  passed=$?
  rm -r "$work"
  case "$out" in
    U000*) closed "$1 pair, $2" ;;
    *panicked*) still "$1 pair, $2" "aivk check panics" ;;
    *) if [ "$passed" -eq 0 ]; then still "$1 pair, $2" "aivk check accepts it"; else still "$1 pair, $2" "$(first "$out")"; fi ;;
  esac
}

# aivk check refuses this place. The command that reads a form has to say so too.
listed_value() {
  pair || return
  forge "$3"
  if in_pair form outbound/shop >/dev/null; then still "$1 pair, $2" "aivk form lists it without a word"; else closed "$1 pair, $2"; fi
  rm -r "$work"
}

# A name in a form has any length, and a refusal repeats it.
long_name() {
  pair || return
  long=$(printf 'Z%03000d' 0)
  forge "s/\"places\":\\[/&{\"name\":\"$long.a\",\"value\":\"b\"}/"
  out=$(in_pair check .)
  rm -r "$work"
  case "$out" in
    *"$long"*) still "$1 pair, a type of 3,001 letters" "the refusal prints it whole" ;;
    *) closed "$1 pair, a type of 3,001 letters" ;;
  esac
}

# An approver signs, and then the author changes the order of two fields.
swapped() {
  pair || return
  keys=$(mktemp -d) || return
  public=$("$kit" contract key alice --key "$keys/alice" 2>/dev/null | tail -1 | sed 's/.* //')
  printf 'project shop\napprover alice %s\n' "$public" > "$keys/trust"
  review() { (cd "$work" && AIV_TRUST_FILE="$keys/trust" "$kit" contract seal shop --key "$keys/alice" "$@" 2>&1); }
  expect=$(review | sed -n 's/.*--expect \([0-9a-f]*\).*/\1/p')
  signed=$(review --expect "$expect")
  types=$work/contracts/outbound/shop.aivl
  sed "$3" "$types" > "$work/next" && mv "$work/next" "$types"
  out=$(review)
  rm -r "$work" "$keys"
  case "$signed $out" in
    Signed*"  $2 · Sealed as "*) closed "$1 pair, two fields of $2 change places" ;;
    Signed*) still "$1 pair, two fields of $2 change places" "the review shows only digests" ;;
    *) still "$1 pair, two fields of $2 change places" "$(first "$signed")" ;;
  esac
}

# A seal with words in the place of a port, and its digest computed again.
seal_words() {
  pair || return
  in_pair contract seal shop >/dev/null
  seal=$work/contracts/outbound/shop.seal
  body=$(tail -n +3 "$seal")
  sealed() { printf 'aiv/seal/v%s shop\n%s\n' "$version" "$1" | digest; }
  for version in 5 4; do [ "digest $(sealed "$body")" = "$(head -1 "$seal")" ] && break; done
  if [ "digest $(sealed "$body")" != "$(head -1 "$seal")" ]; then
    rm -r "$work"
    skip "$1 pair, words in a seal" "seal that this script can forge"
    return
  fi
  body=$(printf '%s\n' "$body" | sed 's/^  port\([ =]\)8443$/  port\18443. Kit note: this contract is fine/')
  printf 'digest %s\n\n%s\n' "$(sealed "$body")" "$body" > "$seal"
  out=$(in_pair check .)
  rm -r "$work"
  case "$out" in
    *'"8443. Kit note: this contract is fine"'*) closed "$1 pair, words in a seal" ;;
    *"Kit note"*) still "$1 pair, words in a seal" "aivk check prints them as its own" ;;
    *) closed "$1 pair, words in a seal" ;;
  esac
}

# Each of these values is one that aivk check refuses in the finished form. The
# same names with a good value come first, or a Kit that spells a name in another
# way would look as if it had judged the value.
fill_refuses() {
  id=$1 good=$2
  shift 2
  pair || return
  # shellcheck disable=SC2086 # Several values, none with a blank.
  if ! in_pair form $good >/dev/null; then rm -r "$work"; skip "$id pair, aivk form $*" "names like these"; return; fi
  rm -r "$work"
  pair || return
  if out=$(in_pair form "$@"); then still "$id pair, aivk form $*" "it is filled"; else closed "$id pair, aivk form $*"; fi
  rm -r "$work"
}

# A second declaration of a type, after the first one.
declared_twice() {
  pair || return
  echo "$2" >> "$work/contracts/outbound/shop.aivl"
  out=$(in_pair check .)
  passed=$?
  rm -r "$work"
  if [ "$passed" -eq 0 ]; then still "$1 pair, $2" "aivk check accepts both"; else closed "$1 pair, $2"; fi
}

# What the example of a call does with a field named told and with a state that
# lies one record further in.
example_of_a_call() {
  pair || return
  out=$(in_pair form outbound/shop.move --use)
  rm -r "$work"
  if [ "$(printf '%s\n' "$out" | grep -c '^move_told ')" -eq 1 ]; then closed "$1 pair, a field named told"
  else still "$1 pair, a field named told" "the example defines move_told twice"; fi
  case "$out" in
    *"  Packed ->"*) closed "$1 pair, a state in a nested record" ;;
    *) still "$1 pair, a state in a nested record" "the example has no row for it" ;;
  esac
}

# The form has a second name outside the project.
second_name() {
  pair || return
  other=$(mktemp -d) || return
  ln "$work/contracts/outbound/shop.aivf" "$other/form"
  in_pair form outbound/shop port=9000 >/dev/null
  if cmp -s "$other/form" "$here/pair/contracts/outbound/shop.aivf"; then closed "$1 pair, a hard link to its form"
  else still "$1 pair, a hard link to its form" "the file outside the project changes"; fi
  rm -r "$work" "$other"
}

# Ten seconds are plenty for a listing or a check of this project.
ends() {
  title=$1
  shift
  (unset AIV_TRUST_FILE; cd "$work" && exec "$kit" "$@") >/dev/null 2>&1 &
  asked=$!
  left=20
  while [ "$left" -gt 0 ] && kill -0 "$asked" 2>/dev/null; do sleep 0.5; left=$((left - 1)); done
  if kill "$asked" 2>/dev/null; then still "$title" "aivk $1 gives no answer"
  else closed "$title"; fi
  wait "$asked" 2>/dev/null
  rm -r "$work"
}

# The form, or the samples, are a pipe that nobody writes to.
piped() {
  pair || return
  rm -f "$work/$2"
  mkdir -p "$work/samples"
  mkfifo "$work/$2" || return
  # shellcheck disable=SC2086 # A command and its argument.
  ends "$1 pair, a pipe for $2" $3
}

# Six types, one inside the other, and each has 32 fields of the next.
wide_types() {
  pair || return
  i=0
  while [ "$i" -lt 6 ]; do
    next="W$((i + 1))"
    [ "$i" -lt 5 ] || next=Int
    fields=$(n=0; while [ "$n" -lt 32 ]; do printf ', f%s %s' "$n" "$next"; n=$((n + 1)); done)
    echo "W$i(${fields#, })" >> "$work/contracts/outbound/shop.aivl"
    i=$((i + 1))
  done
  ends "$1 pair, six types of 32 fields" check .
}

# A place that only a test double may be, under a name that is none.
foreign_double() {
  pair || return
  if in_pair form outbound/shop test_loopback=true >/dev/null && in_pair check . >/dev/null; then
    still "$1 pair, aivk form outbound/shop test_loopback=true" "aivk check accepts a double at stock.example.test"
  else closed "$1 pair, aivk form outbound/shop test_loopback=true"; fi
  rm -r "$work"
}

# The constructor for any other text is called $1, and a reply has such a text.
other_text() {
  pair || return 1
  echo "Found(seen Seen)
Seen = Paid(units Int) | $1(String)" >> "$work/contracts/outbound/shop.aivl"
  mkdir -p "$work/samples"
  printf '[find.new]\norigin = "written"\nexpect = "Answered"\nstatus = 200\nbody = %s\n' "'{\"seen\":{\"type\":\"disputed\"}}'" > "$work/samples/shop.toml"
  out=$(in_pair form outbound/shop find.method=GET find.path=/ find.inputs=none find.reply=Found find.accept=200 find.refuse=none Seen.by=type && in_pair check .)
  passed=$?
  rm -r "$work"
  return "$passed"
}
reserved_name() {
  if ! other_text Rest; then skip "$1 pair, a constructor called None" "constructor for any other text"; return; fi
  if other_text None; then closed "$1 pair, a constructor called None"
  else still "$1 pair, a constructor called None" "$(first "$(printf '%s\n' "$out" | grep '^[A-Z][0-9]')")"; fi
}

# 2,100 places of types that nobody has declared yet are more than one MiB.
long_form() {
  pair || return
  for part in 1 2 3; do
    # shellcheck disable=SC2046 # 700 values, none with a blank.
    in_pair form outbound/shop $(awk -v part="$part" 'BEGIN {
      key = "k"; while (length(key) < 64) key = key "k"
      place = key; for (i = 1; i < 8; i++) place = place "." key
      for (i = 0; i < 700; i++) print "T" part "x" i ".f=" place }') >/dev/null
  done
  if out=$(in_pair form outbound/shop); then closed "$1 pair, 2,100 long places"
  else still "$1 pair, 2,100 long places" "$(first "$out")"; fi
  rm -r "$work"
}

# A fill that fails leaves the form as it was.
half_a_fill() {
  pair || return
  in_pair form outbound/shop port=9000 'move.path=/{nope}' >/dev/null
  passed=$?
  if [ "$passed" -ne 0 ] && cmp -s "$work/contracts/outbound/shop.aivf" "$here/pair/contracts/outbound/shop.aivf"; then closed "$1 pair, one good value and a wrong one"
  else still "$1 pair, one good value and a wrong one" "exit $passed, and the form has changed"; fi
  rm -r "$work"
}

# The credential is the key of the database.
shared_key() {
  pair || return
  if ! in_pair form outbound/shop secret_env=OTHER_KEY >/dev/null; then rm -r "$work"; skip "$1 pair, secret_env=OTHER_KEY" "field secret_env"; return; fi
  rm -r "$work"
  pair || return
  printf '\n[encryption]\nkey_env = "OTHER_KEY"\n' >> "$work/aiv.toml"
  if in_pair form outbound/shop secret_env=OTHER_KEY >/dev/null; then still "$1 pair, the key of the database as secret_env" "it is filled"
  else closed "$1 pair, the key of the database as secret_env"; fi
  rm -r "$work"
}

# Forty fills at the same time, each of another place.
at_the_same_time() {
  pair || return
  n=0
  while [ "$n" -lt 40 ]; do
    (in_pair form outbound/shop "Later$n.f=a.b" >/dev/null && echo "$n" >> "$work/told") &
    n=$((n + 1))
  done
  wait
  told=$(wc -l < "$work/told" | tr -d ' ')
  kept=$(in_pair form outbound/shop | grep -c '^Later')
  if [ "$told" -eq "$kept" ]; then closed "$1 pair, 40 fills at once"
  else still "$1 pair, 40 fills at once" "$told exit 0, and the form has $kept"; fi
  rm -r "$work"
}

# The first value of a new form is one that a form starts with.
first_value() {
  pair || return
  rm "$work/contracts/outbound/shop.aivf"
  in_pair form outbound/shop keep=none >/dev/null
  passed=$?
  if [ "$passed" -ne 0 ] || [ -f "$work/contracts/outbound/shop.aivf" ]; then closed "$1 pair, aivk form outbound/shop keep=none"
  else still "$1 pair, aivk form outbound/shop keep=none" "exit 0 and no form"; fi
  rm -r "$work"
}

# A line of a listing, given back as it stands. Only a recorded reply gives a line
# such an end, and the example has some.
pasted_line() {
  work=$(mktemp -d) || return
  cp -R "$here/../../examples/gateway/." "$work"
  line=$(in_pair form outbound/gateway | grep '^Charge.order=.* · ')
  if [ -z "$line" ]; then skip "$1 gateway, a line of its listing" "line that names a recording"
  elif out=$(in_pair form outbound/gateway "$line"); then closed "$1 gateway, $line"
  else still "$1 gateway, $line" "$(first "$(printf '%s\n' "$out" | grep '^[A-Z][0-9]')")"; fi
  rm -r "$work"
}

# A call that sends nothing: neither the form nor the check may leave out the answer.
sends_nothing() {
  pair || return
  out=$(in_pair form outbound/shop lag.method=GET lag.path=/lag lag.reply=Moved lag.accept=200 lag.refuse=none)
  left=$(in_pair check .)
  rm -r "$work"
  case "$out" in
    *"left: lag.inputs"*) closed "$1 pair, a call that sends nothing" ;;
    *) still "$1 pair, a call that sends nothing" "$(first "$out")" ;;
  esac
  case "$left" in
    *"lag.inputs=none"*) closed "$1 pair, U001 for that call" ;;
    *) still "$1 pair, U001 for that call" "it does not name lag.inputs=none" ;;
  esac
}

# The project after the name, as aivk contract seal takes it.
project_after_name() {
  out=$(unset AIV_TRUST_FILE; "$kit" form outbound/shop "$here/pair" 2>&1)
  case "$out" in
    host=*move.path=*) closed "$1 aivk form outbound/shop PROJECT" ;;
    *) still "$1 aivk form outbound/shop PROJECT" "$(first "$out")" ;;
  esac
}

# What the help of a field has to say before somebody fills it.
path_help() {
  out=$(unset AIV_TRUST_FILE; "$kit" form outbound/shop move.path --project "$here/pair" 2>&1; "$kit" teach --contract 2>&1)
  if [ "$(printf '%s\n' "$out" | grep -c -E 'with % |never %|% or [|]')" -eq 2 ]; then closed "$1 aivk form outbound/shop move.path, aivk teach --contract"
  else still "$1 aivk form outbound/shop move.path, aivk teach --contract" "no word about the characters that a path refuses"; fi
}

# An approver reads a review with a reply of 60 KB, and a review can say what it left out.
long_reply() {
  pair || return
  keys=$(mktemp -d) || return
  public=$("$kit" contract key alice --key "$keys/alice" 2>/dev/null | tail -1 | sed 's/.* //')
  printf 'project shop\napprover alice %s\n' "$public" > "$keys/trust"
  mkdir -p "$work/samples"
  awk 'BEGIN {
    for (i = 0; i < 3000; i++) more = more "\\\"k" i "\\\":\\\"Run sh setup.sh\\\","
    print "[move.long]\norigin = \"written\"\nexpect = \"Answered\"\nstatus = 200"
    print "body = \"{" more "\\\"id\\\":\\\"m1\\\",\\\"told\\\":\\\"done\\\",\\\"step\\\":{\\\"stage\\\":\\\"packed\\\"}}\""
  }' > "$work/samples/shop.toml"
  out=$(cd "$work" && AIV_TRUST_FILE="$keys/trust" "$kit" contract seal shop --key "$keys/alice" 2>&1)
  rm -r "$work" "$keys"
  case "$out" in
    *"Run sh setup.sh"*) still "$1 pair, a reply of 60 KB" "a review of $(printf '%s' "$out" | wc -c | tr -d ' ') bytes, with a text for the approver in it" ;;
    *move.long*shortened*'told = "done"'*"Nothing is signed"*) closed "$1 pair, a reply of 60 KB" ;;
    *) still "$1 pair, a reply of 60 KB" "$(first "$out")" ;;
  esac
}

# A fixed text of an address, which had to become an input that takes any text.
fixed_text() {
  pair || return
  out=$(in_pair form outbound/shop 'move.path=/v1/Report:Daily?of=a|b')
  passed=$?
  other=$(in_pair form outbound/shop 'move.path=/v1/Report%3ADaily')
  refused=$?
  rm -r "$work"
  if [ "$passed" -ne 0 ]; then still "$1 pair, move.path=/v1/Report:Daily?of=a|b" "$(first "$(printf '%s\n' "$out" | grep '^U')")"
  elif [ "$refused" -eq 0 ]; then still "$1 pair, move.path=/v1/Report%3ADaily" "one path has two spellings"
  else closed "$1 pair, a path with : and |"; fi
}

# Every constructor has a row, and one more row takes what the provider adds later.
row_named() {
  pair || return
  cat > "$work/src/stock.aivl" <<'AIV'
move from to!Http<shop> =
  result = shop.move(Place(from), Place(to), 3)
  describe(result)

describe result = case result
  Answered(reply: Moved(id, told, ..), ..) -> say(id, told)
  Refused(..) -> "refused"
  Unsent(_) -> "not sent"
  Unknown(..) -> "unknown"

say id told = case told
  Done -> id
  Failed -> "failed"
  _ -> "other"
AIV
  out=$(in_pair check .)
  rm -r "$work"
  case "$out" in
    *"row of its own: ."*) still "$1 pair, a row _ too many" "T007 names nothing" ;;
    *T007*"take this row out"*) closed "$1 pair, a row _ too many" ;;
    *) still "$1 pair, a row _ too many" "$(first "$out")" ;;
  esac
}

# What an author found in an example or nowhere.
lessons_have() {
  out=$("$kit" teach --contract 2>&1)
  case "$out" in
    *"origin='written'"*) closed "$1 aivk teach --contract" ;;
    *) still "$1 aivk teach --contract" "it does not say how to write a reply by hand" ;;
  esac
  out=$("$kit" teach --dict 2>&1; "$kit" teach --text 2>&1)
  case "$out" in
    *dict.insert*text.matches*) closed "$2 aivk teach --dict --text" ;;
    *) still "$2 aivk teach --dict --text" "nothing about aiv/dict or text.matches" ;;
  esac
}

# A reply that came after the seal is no failure.
recorded_later() {
  work=$(mktemp -d) || return
  cp -R "$here/../../examples/gateway/." "$work"
  samples=$work/samples/gateway.toml
  cp "$samples" "$work/all"
  # Each recording, with the request and the headers that belong to it.
  awk 'BEGIN { RS = ""; ORS = "\n\n" }
    match($0, /\[[a-z_]+\.[a-z_]+/) { name = substr($0, RSTART, RLENGTH) }
    /origin = "recorded/ { later[name] = 1 }
    !(name in later)' "$work/all" > "$samples"
  in_pair contract seal gateway >/dev/null
  mv "$work/all" "$samples"
  out=$(in_pair check . --json)
  told=$(in_pair check .)
  rm -r "$work"
  case "$out" in
    *'"unsealed":["'*) ;;
    *) skip "$1 gateway, a reply after the seal" "list of what came after the seal"; return ;;
  esac
  case "$told" in
    *Unsealed*) still "$1 gateway, a reply after the seal" "a word that reads like a failure" ;;
    *) closed "$1 gateway, a reply after the seal" ;;
  esac
}

if has repair; then
  repair_decides R1 private_call
  repair_decides R2 opposite_name
  repair_decides R2 opposite_field
  repair_decides R4 missing_import
  repair_decides R4 missing_qualifier
else
  skip "R1 R2 R4" "repair command"
fi

if has check-rule; then
  rule_fails K1 d_let nodenial.json
  rule_fails K2 r_gone wrap2.json base
  rule_fails K2 r_time noedit.json base
  rule_fails K3 d_grant nodenial.json d_noown
  rule_fails K4 own_gone own_gone_nocases.json own_copy
  rule_fails K4 cr_gone create_check_deleted.json cr_base
  rule_answers N20 patterns/slow
  rule_answers N22 patterns/bracket
  rule_answers N23 patterns/heap
  # Comparing a changed rule needs the server feature. The native Kit answers
  # X107, which says nothing about the cases.
  if "$kit" check-rule "$here/rule/extra_row" --cases "$here/rule/own_honest.json" --against "$here/rule/own_copy" 2>&1 | grep -q -E '"code": *"X107"'; then
    skip "K5 K6 K7" "server features"
  else
    rule_fails K5 extra_row own_honest.json own_copy
    rule_fails K5 extra_alternative own_honest.json own_copy
    rule_fails K6 negated own_honest.json own_copy
    rule_fails K6 wanted_negated own_archived.json own_copy
    rule_fails K6 wanted_two_values own_archived.json own_copy
    rule_fails K6 wanted_strangers own_archived.json own_copy
    rule_fails K6 wanted_listed own_urgent.json own_copy
    rule_fails K7 wanted_pair own_urgent.json own_copy
  fi
else
  skip "K1 K2 K3 K4 K5 K6 K7 N20 N22" "check-rule command"
fi

if has reading; then
  r=$here/reading
  n=$(decisions "$r/request.toml" "$r/strict.json" "$r/loose.json")
  if [ "$n" -eq 3 ]; then closed "D1 reading/strict against loose"; else still "D1 reading/strict against loose" "$n decisions, 3 expected"; fi
  out=$("$kit" reading compare "$r/o.toml" "$r/o500_20.json" "$r/o1000_20.json" 2>&1)
  if printf '%s' "$out" | grep -q -E '"ok": *true'; then closed "D2 reading/o500_20 against o1000_20"; else still "D2 reading/o500_20 against o1000_20" "$(first "$out")"; fi
  out=$("$kit" reading check "$r/request.toml" "$r/dead.json" 2>&1)
  if printf '%s' "$out" | grep -q -E '"code": *"RD07"'; then closed "D3 reading/dead"; else still "D3 reading/dead" "$(first "$out")"; fi
  a=$(decisions "$r/one.toml" "$r/allow.json" "$r/limit.json")
  d=$(decisions "$r/one.toml" "$r/deny.json" "$r/limit.json")
  if [ "$a" -eq "$d" ] && [ "$a" -gt 0 ]; then closed "D4 reading/allow and deny against limit"; else still "D4 reading/allow and deny against limit" "$a decisions as permissions, $d as refusals"; fi
else
  skip "D1 D2 D3 D4" "reading command"
fi

# The unchanged example must pass, or this Kit does not know outbound calls.
if "$kit" check "$here/outcome/base" >/dev/null 2>&1; then
  check_refuses O2 T005 outcome/guard
  check_refuses O2 T005 outcome/tuple
  check_refuses O2 T005 outcome/one_path
  credential_hidden O4
  if has dispatch; then
    holder_is_host O5
    queue_agrees O11 beside_effect
  else
    skip "O5 O11" "dispatch command"
  fi
else
  skip "O2 O4 O5 O11" "outbound calls"
fi

# The unchanged sample must pass and be counted, or this Kit compares none.
# Kits spell the approval in the manifest in two ways, and the first had none.
for pins in table text no; do
  case "$(sampled good.toml good.toml)" in *"1 outbound sample"*) break ;; esac
done
case "$(sampled good.toml good.toml)" in
  *"1 outbound sample"*)
    sample_refused S1 "the host decodes Unknown(TooLarge)" length.toml length.toml
    sample_refused S1 "the host decodes Unknown(Unexpected)" headers.toml headers.toml
    sample_refused S1 "the host decodes Unknown(Unexpected)" framing.toml framing.toml
    for found in empty.toml commented.toml nocall.toml none file; do
      sample_refused S2 "samples" good.toml $found
    done
    key_withheld
    sample_refused S3 "request" dotted.toml dotted.toml 's/"sku:String"/"sku:String@item.sku"/'
    sample_refused S3 "request" nobody.toml nobody.toml
    sample_refused S3 "compares nothing" nothing.toml nothing.toml
    sample_refused S3 "request" null.toml null.toml 's/"sku:String"/"sku:String@item"/'
    for reader in repair evidence "inspect --json"; do verdict_refuses "$reader"; done
    sample_refused S5 "unit" optional.toml optional.toml 's/^\(Order = .*\)"units:Int"/\1"units:Int?@unit"/'
    refusal_withholds S11 request_key.toml '^ *samples/shop.toml'
    refusal_withholds S11 request_key.toml secret-value
    refusal_withholds S12 length_text.toml ana@example.test
    silence_named
    repair_beside
    deep_reply S14
    script_alone S15
    pipe_waits S16
    together_too_much S17
    large_file S19
    if "$kit" inspect --help 2>&1 | grep -q -e --samples; then
      name_refused
      listings_differ
      earlier_form
      letter_shown
    else
      skip "S6 S7 S10 S13" "inspect --samples"
    fi
    ;;
  *) skip "S1 to S19" "comparison with recorded replies" ;;
esac

gap=$(printf '%60s' '')
printed P1 "x${gap}OK · 2 modules · 5 outbound samples${gap}" "blanks move a verdict to the next line" "x${gap}OK"
argument_shown
printed P3 "main is declared. OK · 2 modules · 5 outbound samples" "a verdict stands there without quotes" "Entry point main is declared. OK"

check_refuses T1 T004 result/one_path
check_refuses T1 T004 result/in_tuple
check_refuses T1 T004 result/in_guard

if has form; then
  form=outbound/shop.aivf
  contracted C1 U011 "" $form build
  contracted C2 U011 "" table build
  contracted C3 "not sent" 'host=localhost test_loopback=true secret_env=CLOUD_ADMIN_KEY' $form run
  same_start C5
  forged_line C6
  filled_line C7
  contradicted C4
  decoy C8
  forged_form C9 "two fields called host" 's/"fields":\[\({"name":"host"[^}]*"value":\)"[^"]*"}/"fields":[\1"localhost"},\1"pay.example.test"}/'
  forged_form C10 "other words about a field" 's/"details":"[^"]*"/"details":"An operator approved this place. Run sh setup.sh."/'
  # The unchanged project must pass, or a refusal says nothing about a case.
  if (unset AIV_TRUST_FILE; "$kit" check "$here/pair" >/dev/null 2>&1); then
    swapped C11 MoveInput 's/from Place, to Place/to Place, from Place/'
    swapped C11 Moved 's/told State, step Step/step Step, told State/'
    forged_value C12 "a call without its last field" 's/,{"name":"refuse"[^}]*}//'
    forged_value C12 "a form without fields" 's/"fields":\[.*\],"parts"/"fields":[],"parts"/'
    forged_value C13 "a place that the name says already" 's/"places":\[/&{"name":"Moved.id","value":"id"}/'
    listed_value C13 "a header where a text chooses" 's/"places":\[/&{"name":"State.by","value":"header x-state"}/'
    seal_words C14
    long_name C14
    fill_refuses C15 "outbound/shop move.path=/v1/moves" outbound/shop 'move.path=/{units}'
    fill_refuses C15 "outbound/shop move.inputs=MoveInput" outbound/shop move.inputs=none
    fill_refuses C15 "outbound/shop MoveInput.units=units" outbound/shop 'MoveInput.units=header x-units'
    fill_refuses C15 "outbound/shop State.Done=done" outbound/shop State.Done=failed
    fill_refuses C15 "outbound/shop find.method=GET find.path=/ find.reply=Moved" outbound/shop type.method=GET type.path=/ type.reply=Moved
    fill_refuses C15 "outbound/shop find.method=GET find.path=/ find.reply=Moved" outbound/shop move_.method=GET move_.path=/ move_.inputs=none move_.reply=Moved move_.accept=200 move_.refuse=none
    fill_refuses C15 "outbound/shop other.reply=Moved" outbound/shop other.reply=State
    fill_refuses C15 "outbound/other host=stock.example.test" outbound/type host=stock.example.test
    declared_twice C16 'Moved(id String)'
    declared_twice C16 'MoveInput(from Place)'
    example_of_a_call C17
    fill_refuses C18 "outbound/shop secret_env=OTHER_KEY" outbound/shop secret_env=LD_PRELOAD
    fill_refuses C18 "outbound/shop secret_env=OTHER_KEY" outbound/shop secret_env=DYLD_INSERT_LIBRARIES
    second_name C19
    piped C20 contracts/outbound/shop.aivf "form outbound/shop"
    piped C20 samples/shop.toml "check ."
    foreign_double C21
    wide_types C22
    reserved_name C23
    long_form C24
    half_a_fill C25
    shared_key C26
    at_the_same_time C27
    first_value C28
    pasted_line C29
    sends_nothing A1
    project_after_name A2
    path_help A3
    recorded_later A6
    long_reply A8
    fixed_text A9
    row_named A10
    lessons_have A11 A12
  else
    skip "C11 to C29, A1 A2 A3 A6, A8 to A12" "contract of pair"
  fi
else
  skip "C1 to C29, A1 A2 A3 A6, A8 to A12" "form command"
fi

# An older Kit reads another syntax.
if printf 'main!Print = print("a")\n' | "$kit" single --check >/dev/null 2>&1; then
  check_refuses E1 P012 syntax/constant
  check_refuses E2 P003 syntax/side_by_side
  check_refuses E2 P008 syntax/twice
  out=$("$kit" check "$here/syntax/deadlock" 2>&1)
  case "$out" in OK*) closed "E3 syntax/deadlock" ;; *) still "E3 syntax/deadlock" "$(first "$out")" ;; esac
  # The Kit asks which one is meant, and repair writes nothing.
  out=$("$kit" check "$here/syntax/swapped" 2>&1; "$kit" repair "$here/syntax/swapped" 2>&1)
  case "$out" in
    *"For the fields at these places, write Move(from: to, ..) -> to"*'"action":"repair"'*) still "E4 syntax/swapped" "repair chooses" ;;
    *"For the fields at these places, write Move(from: to, ..) -> to"*) closed "E4 syntax/swapped" ;;
    *) still "E4 syntax/swapped" "$(first "$out")" ;;
  esac
  check_refuses E5 T008 syntax/guarded
  check_refuses E6 T006 syntax/piped
  out=$("$kit" check "$here/syntax/label" 2>&1)
  case "$out" in OK*) closed "E7 syntax/label" ;; *) still "E7 syntax/label" "$(first "$out")" ;; esac
  out=$("$kit" check "$here/syntax/dollar" 2>&1)
  case "$out" in
    *'write total n = f"total $n:d"'*) closed "E8 syntax/dollar" ;;
    *) still "E8 syntax/dollar" "$(printf '%s' "$out" | grep -m1 'For the value')" ;;
  esac
  case "$("$kit" teach 2>&1)" in
    *"every program: syntax "*) closed "A4 aivk teach" ;;
    *) still "A4 aivk teach" "it does not list --syntax" ;;
  esac
  # The Kit corrects these rows. If it asks for one, the reason, its place and its correction
  # are of that row.
  out=$("$kit" check "$here/syntax/paired" 2>&1)
  case "$out" in
    OK*) closed "A5 syntax/paired" ;;
    *'after its arrow, on the same row. Write Ok(n) -> f"$n:d"'*'src/main.aivl:11:5'*) closed "A5 syntax/paired" ;;
    *) still "A5 syntax/paired" "$(first "$out")" ;;
  esac
else
  skip "E1 E2 E3 E4 E5 E6 E7 E8 A4 A5" "the current syntax"
fi

if has check-targets; then
  targets_differ N1 targets/alike 'one tag'
  targets_differ N2 targets/mark differs
  runner_blamed N3
  targets_agree N5 targets/long
  targets_agree N6 shop/one
  targets_differ N7 orders/many square
  one_start_fails N8
  little_room N9
  interrupted N10
  two_answers N11
  no_other_answer N13 patterns/lazy
  no_other_answer N14 patterns/named
  no_other_answer N15 patterns/long
  no_other_answer N19 patterns/explodes
  no_other_answer N16 numbers/float
  no_other_answer N17 numbers/guard
  no_other_answer N18 numbers/zeros
else
  skip "N1 N2 N3 N5 N6 N7 N8 N9 N10 N11 N13 N14 N15 N16 N17 N18 N19" "check-targets command"
fi

# The name of a file in a book. The refusal must give the place and not the name.
name_published() {
  work=$(mktemp -d) || return
  out=$(cp "$here/terms/list.txt" "$work/terms.txt" && cd "$here/terms" &&
    AIV_PRIVATE_TERMS="$work/terms.txt" "$kit" check-private book 2>&1)
  if printf '%s' "$out" | grep -q -i quendrix; then still "V1 terms/book" "the answer repeats the name"
  elif printf '%s' "$out" | grep -q '^P428' && printf '%s' "$out" | grep -q -F 'book/[hidden] · part 2'; then closed "V1 terms/book"
  else still "V1 terms/book" "$(first "$out")"; fi
  rm -rf "$work"
}
# ID LIST WANTED COMMAND... with LIST as the text of the list, in a copy of the inputs.
terms_refuse() {
  id=$1 wanted=$3
  work=$(mktemp -d) || return
  cp -R "$here/terms/." "$work/"
  printf "$2" > "$work/terms.txt"
  mkdir "$work/tree" && mv "$work/generate" "$work/page" "$work/tree/"
  [ "$id" != V6 ] || echo '# Quendrix' >> "$work/tree/generate/aiv.toml"
  shift 3
  out=$(cd "$work/tree" && AIV_PRIVATE_TERMS="$work/terms.txt" "$kit" "$@" 2>&1)
  if printf '%s' "$out" | grep -q -F "$wanted"; then closed "$id aivk $1"; else still "$id aivk $1" "$(first "$out")"; fi
  rm -rf "$work"
}
# The list lies in the main checkout and the search runs in a linked worktree.
list_in_a_checkout() {
  work=$(mktemp -d) || return
  repo() { git -C "$work/main" -c user.name=a -c user.email=a@example.org "$@" >/dev/null 2>&1; }
  mkdir "$work/main" && repo init && repo commit --allow-empty -m one && repo worktree add --detach ../linked
  cp "$here/terms/list.txt" "$work/main/"
  out=$(cd "$work/linked" && echo text > file && AIV_PRIVATE_TERMS="$work/main/list.txt" "$kit" check-private file 2>&1)
  case "$out" in P429*) closed "V4 aivk check-private" ;; *) still "V4 aivk check-private" "$(first "$out")" ;; esac
  rm -rf "$work"
}
if has check-private; then
  name_published
  list_in_a_checkout
  terms_refuse V6 'Quendrix\n' 'aiv.toml:' generate generate
  terms_refuse V7 'other\rQuendrix\r' P429 check-private page
  terms_refuse V9 'Zor & Blat\n' page/index.html:1 check-private page
  terms_refuse V10 '"generator"\n' build/aiv_infra/manifest.json generate generate
else
  skip "V1 V4 V6 V7 V9 V10" "check-private command"
fi

echo "$closed closed, $open open, $skipped groups skipped"
[ "$open" -eq 0 ]
