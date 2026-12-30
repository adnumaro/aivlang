# Source from the test recipes. Cargo still supplies the package working
# directory, runtime paths, features and binary environment for each group.
# Wait for both groups on failure. Keep the output of each group contiguous.
test_pair() (
    set -eu
    dir=$(mktemp -d)
    trap 'rm -rf "$dir"' EXIT
    case "${AIV_TEST_JOBS-4}" in
        1|2|3|4|5|6|7|8|9|10|11|12|13|14|15|16) ;;
        *) echo "AIV_TEST_JOBS must be between 1 and 16" >&2; exit 64 ;;
    esac
    threads=$(( ${AIV_TEST_JOBS-4} / 2 ))
    status=0
    if [ "$threads" -eq 0 ]; then
        threads=1
        ("$1") || status=$?
        ("$2") || status=$?
        exit "$status"
    fi
    "$1" &
    first=$!
    "$2" >"$dir/second" 2>&1 &
    second=$!
    wait "$first" || status=$?
    wait "$second" || status=$?
    cat "$dir/second"
    exit "$status"
)

# Only independent projects run together. New suites go through the ordinary
# serial Cargo invocation unless explicitly added to one of these two lists.
first_group="access_offline access_roles guard_behavior web_service"
second_group="beam delivery dev_web kit_sources lists target_edges typed_records web"

local_group() {
    names=$1
    set --
    for name in $names; do set -- "$@" --test "$name"; done
    "${CARGO:-cargo}" test -p aivlang --locked "$profile" "$@" -- --test-threads="$threads"
}

first_local() { local_group "$first_group"; }
second_local() { local_group "$second_group"; }

# A filter can match nothing or just ignored cases and still exit successfully.
# Check the actual names that passed.
require_passes() {
    report=$1
    shift
    for name do
        printf '%s\n' "$report" | grep -Fxq "test $name ... ok" || {
            echo "Missing passing test: $name" >&2
            return 1
        }
    done
}

filtered_tests() {
    target=$1
    filter=$2
    shift 2
    output=$("${CARGO:-cargo}" test -p aivlang --locked --features javascript --test "$target" -- "$filter" --format pretty --test-threads="$threads") ||
        { printf '%s\n' "$output"; return 1; }
    printf '%s\n' "$output"
    require_passes "$output" "$@"
}
judge_choices() { filtered_tests judge choice each_group_has_only_its_own_choices; }
twice_choices() {
    filtered_tests twice choice a_choice_belongs_to_the_nearest_group a_choice_that_carries_the_field_is_told \
        a_checkbox_choice_reports_the_value_that_only_the_owner_could_read \
        the_value_of_a_choice_stays_after_an_erasure the_value_of_a_choice_is_told
}
