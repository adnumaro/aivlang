// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2022 The Gleam contributors

use crate::assert_erl;

/// The Erlang of a module. A thread of a test has too little stack for a module with some
/// thousand levels.
fn erlang(source: String) -> String {
    let compile = move || {
        crate::erlang::tests::compile_test_project(
            &source,
            "/root/project/test/my/mod.gleam",
            vec![],
        )
    };
    let thread = std::thread::Builder::new().stack_size(256 << 20);
    thread.spawn(compile).unwrap().join().unwrap()
}

/// The rows of a decision as the frontend hands them over: each row is a case on its
/// condition, and the next row is what its False clause holds.
fn rows(conditions: impl Iterator<Item = String>, otherwise: &str) -> String {
    let conditions: Vec<String> = conditions.collect();
    let rows: String = conditions
        .iter()
        .enumerate()
        .map(|(n, condition)| format!("case {condition} {{\n True -> {n}\n False -> "))
        .collect();
    format!("{rows}{otherwise}{}", "\n}".repeat(conditions.len()))
}

fn deepest_indentation(text: &str) -> Option<usize> {
    text.lines()
        .map(|line| line.len() - line.trim_start().len())
        .max()
}

/// With an indentation for every level, the text of cases inside cases grows with the square
/// of the levels, and erlc needs minutes to read it.
#[test]
fn deep_cases_are_indented_up_to_a_limit() {
    let levels = 60;
    let cases: String = (0..levels)
        .map(|n| format!("case x {{\n {n} -> {n}\n _ -> "))
        .collect();
    let erlang = erlang(format!(
        "pub fn go(x) {{\n{cases}-1{}\n}}\n",
        "\n}".repeat(levels)
    ));
    assert_eq!(deepest_indentation(&erlang), Some(80));
    assert!(erlang.len() < 100_000, "{} bytes", erlang.len());
}

#[test]
fn rows_that_compare_one_value_with_numbers_are_one_case() {
    let rows = rows((0..3).map(|n| format!("x == {n}")), "-1");
    let erlang = erlang(format!("pub fn go(x) {{\n{rows}\n}}\n"));
    assert!(erlang.contains("case X of"), "{erlang}");
    assert!(erlang.contains("        2 ->"), "{erlang}");
    assert!(erlang.contains("        _ ->"), "{erlang}");
    assert!(!erlang.contains("=:="), "{erlang}");
}

#[test]
fn rows_that_compare_one_value_with_texts_are_one_case() {
    let rows = rows(
        ["a", "b"].iter().map(|text| format!("x == \"{text}\"")),
        "-1",
    );
    let erlang = erlang(format!("pub fn go(x) {{\n{rows}\n}}\n"));
    assert!(erlang.contains("case X of"), "{erlang}");
    assert!(erlang.contains("        ~\"b\" ->"), "{erlang}");
    assert!(!erlang.contains("=:="), "{erlang}");
}

/// erlc reads 3,000 clauses of one case in a fraction of the time it needs for 3,000 cases
/// inside each other.
#[test]
fn a_table_of_3000_rows_is_not_nested() {
    let rows = rows((0..3000).map(|n| format!("x == {n}")), "-1");
    let erlang = erlang(format!("pub fn go(x) {{\n{rows}\n}}\n"));
    assert_eq!(deepest_indentation(&erlang), Some(12), "{}", &erlang[..600]);
    assert_eq!(erlang.matches("case ").count(), 1);
}

/// The second `x == 0` can never be equal first. The table ends before it, so that erlc does
/// not meet a clause that repeats.
#[test]
fn a_table_ends_where_a_number_returns() {
    let rows = rows(
        ["x == 0", "x == 1", "x == 0", "x == 2"]
            .iter()
            .map(|c| c.to_string()),
        "-1",
    );
    let erlang = erlang(format!("pub fn go(x) {{\n{rows}\n}}\n"));
    assert_eq!(erlang.matches("case X of").count(), 2, "{erlang}");
    assert_eq!(erlang.matches(" 0 ->").count(), 2, "{erlang}");
}

/// A row with another condition stays a case on that condition, between the two tables.
#[test]
fn a_row_with_another_condition_stays_between_two_tables() {
    let conditions = ["x == 0", "x == 1", "y > 3", "x == 2", "x == 3"];
    let rows = rows(conditions.iter().map(|c| c.to_string()), "-1");
    let erlang = erlang(format!("pub fn go(x, y) {{\n{rows}\n}}\n"));
    assert_eq!(erlang.matches("case X of").count(), 2, "{erlang}");
    assert_eq!(erlang.matches("case Y > 3 of").count(), 1, "{erlang}");
}

/// A call can do something each time it runs, so its rows keep calling it once per row.
#[test]
fn rows_that_compare_a_call_are_not_a_table() {
    let rows = rows((0..3).map(|n| format!("next() == {n}")), "-1");
    let erlang = erlang(format!("fn next() {{ 1 }}\npub fn go() {{\n{rows}\n}}\n"));
    assert_eq!(erlang.matches("case next() =:= ").count(), 3, "{erlang}");
}

#[test]
fn one_row_alone_is_a_case_on_its_condition() {
    let erlang = erlang("pub fn go(x) {\n case x == 0 {\n True -> 1\n False -> 2\n }\n}\n".into());
    assert!(erlang.contains("case X =:= 0 of"), "{erlang}");
}

// https://github.com/gleam-lang/gleam/issues/1675
#[test]
fn alternative_pattern_variable_rewriting() {
    assert_erl!(
        "
pub fn myfun(mt) {
  case mt {
    1 | _ ->
      1
      |> Ok
  }
  1
  |> Ok
}
"
    )
}

#[test]
fn case_defining_some_variables_that_are_later_shadowed() {
    assert_erl!(
        "
pub fn go(x) {
  case x {
    1 -> {
      let a = 1
      Nil
    }
    2 -> {
      let a = 2
      Nil
    }
    _ -> Nil
  }

  let a = 3
  a + 1
}
"
    )
}

#[test]
fn case_defining_some_variables_that_are_later_shadowed_2() {
    assert_erl!(
        "
pub fn go(x) {
  case x {
    1 | 2 -> {
      let a = 1
      Nil
    }
    3 -> {
      let a = 2
      Nil
    }
    _ -> Nil
  }

  let a = 4
  a + 1
}
"
    )
}

#[test]
fn multiple_alternative_branches_with_same_variable_names() {
    assert_erl!(
        "
pub fn go(x) {
  case x {
    1 as x | x -> {
      let a = 1 + x
      Nil
    }
    3 as x | x -> {
      let a = 2 + x
      Nil
    }
  }

  let a = 3
  a + 1
}
"
    )
}

// https://github.com/gleam-lang/gleam/issues/2349
#[test]
fn positive_zero_pattern() {
    assert_erl!(
        "
pub fn main(x) {
  case x {
    0.0 -> 1
    _ -> 2
  }
}
"
    )
}

// https://github.com/gleam-lang/gleam/issues/2349
#[test]
fn negative_zero_pattern() {
    assert_erl!(
        "
pub fn main(x) {
  case x {
    -0.0 -> 1
    _ -> 2
  }
}
"
    )
}

#[test]
fn not() {
    assert_erl!(
        r#"pub fn main(x, y) {
  case x {
    _ if !y -> 0
    _ -> 1
  }
}
"#,
    );
}

#[test]
fn not_two() {
    assert_erl!(
        r#"pub fn main(x, y) {
  case x {
    _ if !y && !x -> 0
    _ -> 1
  }
}
"#,
    );
}

// https://github.com/gleam-lang/gleam/issues/2657
#[test]
fn spread_empty_list() {
    assert_erl!(
        r#"
pub fn main() {
  case [] {
    [..] -> 1
  }
}
"#,
    );
}

// https://github.com/gleam-lang/gleam/issues/2657
#[test]
fn spread_empty_list_assigning() {
    assert_erl!(
        r#"
pub fn main() {
  case [] {
    [..rest] -> rest
  }
}
"#,
    );
}

// https://github.com/gleam-lang/gleam/issues/5055
#[test]
fn alternative_patter_with_string_alias() {
    assert_erl!(
        r#"
pub fn main(x) {
  case x {
    "a" as letter <> _ | "b" as letter <> _ -> letter
    _ -> "wibble"
  }
}
"#,
    );
}

// https://github.com/gleam-lang/gleam/issues/5115
#[test]
fn aliased_string_prefix_pattern_referenced_in_guard() {
    assert_erl!(
        r#"
pub fn main(x) {
  case x {
    "a" as letter <> _ if letter == x -> letter
    _ -> "wibble"
  }
}
"#,
    );
}

#[test]
fn list_with_tail_used_in_guard() {
    assert_erl!(
        r#"
pub fn go(x: List(Int), y: List(Int)) {
  case x {
    [1, ..x] if [1, 2, ..x] == y -> True
    _ -> False
  }
}"#
    )
}

#[test]
fn string_prefix_pattern_assigns_variable() {
    assert_erl!(
        r#"
pub fn go(x) {
  case x {
    "a" as letter <> rest
    | "b" as letter <> rest -> letter <> rest
    _ -> ""
  }
}
"#
    )
}

#[test]
fn nested_string_prefix_pattern_assigns_variable() {
    assert_erl!(
        r#"
pub fn go(x) {
  case x {
    ["a" as letter <> rest, ..]
    | ["b" as letter <> rest, ..] -> letter <> rest
    _ -> ""
  }
}
"#
    )
}

#[test]
fn string_prefix_pattern_used_in_guard_assigns_variable() {
    assert_erl!(
        r#"
pub fn go(x) {
  case x {
    "a" as letter <> rest
    | "b" as letter <> rest if letter == "c" -> letter <> rest
    _ -> ""
  }
}
"#
    )
}

#[test]
fn string_prefix_pattern_used_in_guard_assigns_variable_2() {
    assert_erl!(
        r#"
pub fn go(x) {
  case x {
    "a" as letter <> rest
    | "b" as rest <> letter if letter == "c" && rest == "b" -> letter <> rest
    _ -> ""
  }
}
"#
    )
}

#[test]
fn string_prefix_pattern_used_in_guard_assigns_variable_3() {
    assert_erl!(
        r#"
pub fn go(x) {
  case x {
    "a" as rest <> _
    | "b" <> rest if rest == "c" -> Nil
    _ -> Nil
  }
}
"#
    )
}

#[test]
// https://github.com/gleam-lang/gleam/issues/6179
fn unreachable_case_does_not_panic() {
    assert_erl!(
        r#"
pub fn go(x) {
  case x {
    [_, ..] -> []
    [_, ..rest] | rest -> rest
  }
}
"#
    );
}
