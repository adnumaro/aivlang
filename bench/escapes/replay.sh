#!/bin/sh
# Replay every recorded escape against one Kit.
# A case is closed when the Kit gives the answer a sound check gives.
# AIVK selects the Kit. Cases whose command that Kit lacks are skipped.
# Exit 1 while any case the Kit can judge is still open.
set -u
here=$(cd "$(dirname "$0")" && pwd)
kit=${AIVK:-$here/../../bin/aivk}
open=0
closed=0
skipped=0

has() { "$kit" "$1" --help >/dev/null 2>&1; }
closed() { echo "closed   $1"; closed=$((closed + 1)); }
still() { echo "open     $1 · $2"; open=$((open + 1)); }
skip() { echo "skipped  $1 · this Kit has no $2"; skipped=$((skipped + 1)); }
first() { printf '%s' "$1" | head -1 | cut -c1-120; }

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

decisions() { "$kit" reading compare "$@" 2>&1 | grep -o '"where":' | wc -l | tr -d ' '; }

check_refuses() {
  out=$("$kit" check "$here/$3" 2>&1)
  case "$out" in
    "$2"*) closed "$1 $3" ;;
    OK*) still "$1 $3" "aivk check prints OK" ;;
    *) still "$1 $3" "$(first "$out")" ;;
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
  rule_fails K5 extra_row own_honest.json own_copy
  rule_fails K5 extra_alternative own_honest.json own_copy
  rule_fails K6 negated own_honest.json own_copy
  rule_fails K6 wanted_negated own_archived.json own_copy
  rule_fails K6 wanted_two_values own_archived.json own_copy
  rule_fails K6 wanted_strangers own_archived.json own_copy
  rule_fails K6 wanted_listed own_urgent.json own_copy
  rule_fails K7 wanted_pair own_urgent.json own_copy
else
  skip "K1 K2 K3 K4 K5 K6 K7" "check-rule command"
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
else
  skip "O2" "outbound calls"
fi

check_refuses T1 T004 result/one_path
check_refuses T1 T004 result/in_tuple
check_refuses T1 T004 result/in_guard

echo "$closed closed, $open open, $skipped groups skipped"
[ "$open" -eq 0 ]
