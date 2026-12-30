#!/bin/sh
# Exercise the pure cases in mixed suites. Keep live cases out of offline,
# even when a developer has a test database in the environment.
set -eu
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL
. tools/test-groups.sh
set -- rejects_mistyped_or_ambiguous_documents draft_cannot_be_renamed_filtered_or_used_to_order_a_read_view \
    custom_adapters_fail_closed_before_dispatch contracts_bind_tickets_and_block_stale_or_damaged_imports \
    refused_destination_preserves_worker_and_user_files rejects_broken_columns_types_paths_and_links \
    rejects_bad_paths_incompatible_types_cycles_and_unchecked_expressions \
    rejects_ambiguous_ownership_and_unstable_identity \
    seeds_and_defaults_must_satisfy_the_declared_types_and_keys invalid_objects_constraints_and_sql_fragments_are_rejected
report=$("${CARGO:-cargo}" test -p aivlang --locked --offline --test infra_documents --test infra_http \
    --test infra_maps --test infra_reads --test infra_refresh --test infra_storage -- --exact --format pretty "$@") ||
    { printf '%s\n' "$report"; exit 1; }
printf '%s\n' "$report"
require_passes "$report" "$@"

# The live observer remains ignored unless explicitly selected by just observe.
audit=active_audit_requires_a_guarded_entry_before_connecting
report=$("${CARGO:-cargo}" test -p aivlang --locked --offline --test access_postgres -- --format pretty observer:: "$audit") ||
    { printf '%s\n' "$report"; exit 1; }
printf '%s\n' "$report"
require_passes "$report" "$audit"
test "$(printf '%s\n' "$report" | grep -c '^test observer::.* \.\.\. ok$')" -ge 15

# These use only the Kit, fixture files and local child processes.
set -- copying_unchanged_delivery_forms_matches_refilling_them_with_the_kit \
    service_startup_rejects_a_missing_address_and_bounds_a_stalled_host \
    promises::promise_workers_are_bounded_without_truncating_the_seed_list \
    promises::descending_seed_ranges_cannot_silently_skip_a_story \
    promises::zero_workers_cannot_silently_skip_all_stories
report=$("${CARGO:-cargo}" test -p aivlang --locked --offline --test delivery_postgres -- --exact --format pretty "$@") ||
    { printf '%s\n' "$report"; exit 1; }
printf '%s\n' "$report"
require_passes "$(printf '%s\n' "$report" | sed 's/ - should panic \.\.\. ok$/ ... ok/')" "$@"
