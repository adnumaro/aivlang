#!/usr/bin/env bash
# Check parallel capture without Docker or model files.
set -euo pipefail
dir=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export PATH="$work:$PATH"
cat > "$work/docker" <<'STUB'
#!/usr/bin/env bash
set -eu
prompt=$(jq -r '.prompt')
case "$prompt" in
  fail) echo '{"done":true}'; exit 7 ;;
  invalid) echo '{"done":false}'; exit ;;
  first) sleep 0.1 ;;
esac
echo '{"output":"ok","done":true}'
STUB
chmod +x "$work/docker"
run() {
  bash "$dir/capture.sh" "$work" "$work/infer" "$work/out" shipped "$work/cases" > "$work/log"
}
write() {
  jq -nc --args '$ARGS.positional[] | {id: ., prompt: ., system:"Responde en español en una frase breve."}' "$@" > "$work/cases"
}
write first second third
AIV_QWEN_JOBS=2 run
test "$(cut -d' ' -f1 "$work/log")" = "$(printf 'first\nsecond\nthird')"
cp "$work/log" "$work/parallel"
AIV_QWEN_JOBS=1 run
cmp "$work/parallel" "$work/log"
for scenario in fail invalid; do
  write first "$scenario" third
  if AIV_QWEN_JOBS=2 run 2>"$work/err"; then exit 1; fi
  grep -q "Capture failed: shipped/$scenario" "$work/err"
done
write first first
if run 2>"$work/err"; then exit 1; fi
grep -q 'unique prompt IDs' "$work/err"
write valid
if AIV_QWEN_JOBS=0 run 2>"$work/err"; then exit 1; fi
grep -q 'AIV_QWEN_JOBS' "$work/err"
printf '\n' >> "$work/cases"
if run 2>"$work/err"; then exit 1; fi
test ! -s "$work/log"
echo 'Parallel capture preserved order and reported failed, incomplete and duplicate prompts.'
