#!/bin/sh
# Run in the required PR job and on a workstation with Chromium and loopback.
# A missing or renamed regression must fail even when Cargo finds zero matches.
set -eu
. tools/test-groups.sh
set -- \
    judge::compare::layout::tests::only_a_wider_document_fails_at_its_own_screen_widths \
    judge::compare::reflow::tests::simulated_reflow_keeps_the_page_and_its_own_findings_separate \
    judge::compare::keyboard::tests::tab_reaches_the_control_without_pressing_it \
    cache::styled_checks_reuse_the_judgment_without_chromium \
    cache::service_css_keeps_the_exclusion_on_a_cache_hit \
    cache::automatic_measurements_follow_the_browser_and_static_files \
    check_says_when_chromium_is_missing \
    a_numeric_slip_reveals_its_answer_in_the_comparison \
    a_toggle_can_filter_the_closed_or_the_open_parts \
    both_states_of_a_local_toggle_are_checked_and_compared \
    local::a_comparison_fills_in_a_form_badly_and_well_and_prints_it \
    local::a_printed_form_does_not_print_what_comes_after_it \
    local::a_page_that_fails_early_does_not_make_the_total_smaller \
    local::a_check_fills_in_every_local_form \
    local::a_check_refuses_a_box_that_does_nothing_or_hides_itself \
    local::a_press_that_leaves_an_equation_needs_a_page \
    local::a_control_over_the_whole_window_is_pressed_like_any_other \
    local::a_file_of_the_design_does_not_hide_what_the_page_sends \
    local::a_press_behind_a_page_that_differs_counts_as_missed \
    a_step_back_brings_no_text_of_a_local_form \
    check_measures_the_generated_stylesheet_in_chromium \
    tab_reaches_each_walk_in_the_theme_navigation \
    the_last_column_of_the_theme_table_scrolls_into_view_without_moving_the_page \
    check_reports_the_page_width_and_the_source_of_the_wide_box \
    check_names_the_page_when_generated_content_has_no_source_position \
    simulated_overflow_is_separate_from_a_defect_on_the_page \
    the_keyboard_sample_names_the_link_focused_outside_the_viewport \
    check_reads_the_colors_of_the_text_that_the_browser_gets \
    check_link_colors_follow_the_surrounding_look_unless_the_link_sets_its_own \
    check_inherited_backgrounds_include_the_page_canvas \
    text_over_a_border_does_not_take_the_color_of_the_background_behind_it \
    check_transparent_boxes_stop_at_an_uncertain_background \
    a_picture_gives_the_contrast_that_the_styles_leave_open \
    a_picture_has_the_color_of_each_text_right_behind_its_letters \
    picture_contrast_keeps_the_viewport_even_below_the_fold \
    check_reads_the_colors_of_a_dark_theme \
    check_draws_a_mixed_theme_with_the_same_card_on_both_sides \
    check_names_a_declaration_that_chromium_leaves_out \
    a_condition_of_a_look_wins_over_its_dark_side \
    a_comparison_has_the_dark_side_that_either_of_them_has \
    a_comparison_finds_a_dark_side_that_only_a_press_shows \
    a_font_that_nobody_has_is_a_finding \
    check_compares_opaque_srgb_colors_without_rounding_to_bytes \
    check_keeps_the_contrast_report_when_an_emoji_straddles_either_text_limit \
    measured_ratios_are_grouped_and_a_low_one_needs_the_word_of_the_project \
    a_rule_alone_does_not_prove_that_text_has_the_color_of_its_background \
    a_button_out_of_use_needs_no_contrast \
    the_focus_follows_the_message_inside_the_disclosure_that_opens \
    the_focus_follows_the_message_inside_the_menu_that_sent_the_form
output=$("${CARGO:-cargo}" test -p aivlang --locked --features javascript \
    --bin aivk --test compare --test page_script -- \
    --exact --include-ignored --format pretty --test-threads=2 "$@") ||
    { printf '%s\n' "$output"; exit 1; }
printf '%s\n' "$output"
require_passes "$output" "$@"
