#!/bin/sh
# Run this on the PR merge result in CI and on the proposed commit locally.
set -eu

candidate() {
    git diff --quiet || { echo 'Stage the intended work and isolate other changes first.' >&2; exit 1; }
    if [ -n "$(git ls-files --others --exclude-standard)" ]; then
        echo 'The working tree has untracked inputs. Isolate them before testing the commit.' >&2
        exit 1
    fi
    git write-tree
}

if [ "$#" -ne 0 ]; then
    [ "$#" -eq 2 ] && [ "$1" = --commit ] && [ -s "$2" ] || {
        echo 'Usage: just round-commit MESSAGE_FILE' >&2
        exit 1
    }
    branch=$(git symbolic-ref --short HEAD)
    [ "$branch" != main ] || { echo 'Use a work branch and a pull request.' >&2; exit 1; }
    parent=$(git rev-parse HEAD)
    tree=$(candidate)
    [ "$tree" != "$(git rev-parse 'HEAD^{tree}')" ] || { echo 'No staged changes.' >&2; exit 1; }
    git diff --cached --check
fi

export INSTA_UPDATE=no
sh tools/rounds-test.sh
sh tools/test-groups-test.sh
sh tools/web-standards/test.sh
bash bench/qwen/parity/capture-test.sh
node --check packages/http/page.mjs
node --test docs/guide/run.test.mjs
"${CARGO:-cargo}" test --locked --workspace --exclude aivlang --lib
"${CARGO:-cargo}" test --locked -p aiv-test-support --example test-escript
sh tools/test-beam.sh sh tools/test-beam-test.sh
. tools/test-groups.sh
profile=--features=javascript
# Build all targets once. dev_web has only Docker cases, run by just dev-check.
echo 'dev_web: compile only (run just dev-check for the live tests)'
set_round_targets() {
    set -- --test judge --test twice --test pages --test styles
    for target in $first_group $second_group; do set -- "$@" --test "$target"; done
    "${CARGO:-cargo}" test --locked -p aivlang "$profile" "$@" --no-run
}
set_round_targets
test_pair first_local second_local
test_pair judge_choices twice_choices
# Compare the judge with a built site, an empty message position and generated pages.
# A checked site must also build without rewriting the repository.
# A drawing of somebody else stands in a page only after the list of the Kit has read it.
unit_tests() {
    output=$("${CARGO:-cargo}" test --locked -p aivlang "$profile" --bin aivk -- --exact --format pretty "$@") ||
        { printf '%s\n' "$output"; return 1; }
    printf '%s\n' "$output"
    require_passes "$output" "$@"
}
unit_tests judge::tests::the_judge_reads_the_page_that_the_program_writes \
    project::corrected::tests::a_build_rewrites_no_source_of_this_repository \
    pages::drawing::tests::a_drawing_keeps_its_shapes_and_gets_ids_of_its_own \
    pages::drawing::tests::a_drawing_keeps_each_dimension_of_its_own \
    pages::drawing::tests::a_rule_for_paper_does_not_change_the_color_on_screen \
    pages::drawing::tests::href_wins_over_the_older_attribute_in_either_order \
    pages::drawing::tests::the_styles_of_a_drawing_count_as_in_a_browser \
    pages::drawing::tests::whatever_is_on_no_list_is_refused_with_its_repair \
    pages::drawing::tests::a_drawing_that_a_browser_would_draw_without_end_is_refused
threads=1 filtered_tests html every_part_has_its_text every_part_has_its_text
threads=1 filtered_tests html a_link_in_a_link_and_a_part_in_an_image_are_taken_out a_link_in_a_link_and_a_part_in_an_image_are_taken_out
threads=1 filtered_tests html no_text_for_an_author no_text_for_an_author_names_the_type_of_a_place
threads=1 filtered_tests html a_part_in_the_wrong_place a_part_in_the_wrong_place_gets_the_element_that_it_needs
threads=1 filtered_tests lessons lessons_and_discovery_use_the_checked_program lessons_and_discovery_use_the_checked_program
threads=1 filtered_tests needs the_lessons_for_each_kind_of_program_stay_small the_lessons_for_each_kind_of_program_stay_small
# Run all style tests and require both checks of the public value types.
threads=1 filtered_tests styles '' \
    a_dark_pair_belongs_only_to_the_set_that_asks_for_it a_style_takes_a_set_and_lengths_take_numbers \
    inspecting_a_dress_reuses_only_complete_rows_from_the_current_program
# The plain example and the rule checks protect different mistakes.
threads=1 filtered_tests pages a_class_needs_more_than_an_empty_rule a_class_needs_more_than_an_empty_rule
threads=1 filtered_tests pages a_toggle_belongs_to_a_page_and_names_the_part_it_controls a_toggle_belongs_to_a_page_and_names_the_part_it_controls
threads=1 filtered_tests pages local:: \
    local::a_local_form_has_its_own_stylesheet_and_only_its_own_image_origins \
    local::a_local_form_allows_the_icon_of_its_page_and_nothing_more \
    local::a_shape_in_an_import_names_its_own_line_when_a_local_form_would_lose_it \
    local::a_local_form_has_no_address_and_ties_each_mistake_to_its_field \
    local::a_local_form_that_could_send_something_is_refused \
    local::a_mistake_and_a_legend_are_heard_with_their_fields \
    local::a_name_from_a_heading_needs_a_part_and_a_heading \
    local::a_box_that_hides_itself_is_refused \
    local::a_drawing_from_a_file_stands_in_the_page_itself \
    local::a_drawing_that_could_do_more_than_draw_is_refused
threads=1 filtered_tests pages the_style_library \
    the_style_library_keeps_the_words_of_a_page the_style_library_reports_each_missing_tone \
    the_style_library_moves_to_another_site
sh tools/round-browser.sh

if [ "$#" -ne 0 ]; then
    [ "$branch" = "$(git symbolic-ref --short HEAD)" ] && [ "$parent" = "$(git rev-parse HEAD)" ] &&
        [ "$tree" = "$(candidate)" ] || {
        echo 'The branch or inputs changed during verification. Run the checks again.' >&2
        exit 1
    }
    git commit -F "$2"
    [ "$tree" = "$(git rev-parse 'HEAD^{tree}')" ] || {
        echo 'A hook changed the commit. Recheck the new tree before pushing.' >&2
        exit 1
    }
fi
