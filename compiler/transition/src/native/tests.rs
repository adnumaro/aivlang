// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

use super::Schema;

const BODY: &str = "move units by action invalid 10 short 11\n1: free -> held\n";

fn schema() -> Schema {
    Schema {
        transfer: None,
        balances: vec!["free".into(), "held".into()],
        metadata: vec!["revision".into()],
        inputs: vec!["units".into(), "action".into()],
    }
}

#[test]
fn native_abi_uses_positional_slots_and_never_interpolates_user_names() {
    let source = format!("stop 4 if units % 3 != 0\n{BODY}set revision = revision + units * 2\n");
    let header = schema().cpp("stock", "reserve", &source).unwrap();
    assert!(header.starts_with("#pragma once"));
    assert!(header.contains("aiv_input_count = 5;"));
    assert!(header.contains("aiv_output_count = 4;"));
    for op in ["add", "sub", "mul"] {
        assert!(header.contains(&format!("__builtin_{op}_overflow")));
    }
    let mut renamed = schema();
    renamed.balances[0] = "class".into();
    renamed.inputs[0] = "typename".into();
    let source = source.replace("free", "class").replace("units", "typename");
    let other = renamed.cpp("different", "allocate", &source).unwrap();
    assert_eq!(header, other);
}

#[test]
fn native_range_check_covers_every_literal_position_including_guarded_branches() {
    let cases = [
        format!("stop N if units > 0\n{BODY}"),
        format!("stop 4 if action == 0 && units % N == 0\n{BODY}"),
        BODY.replace("units", "units + N"),
        BODY.replace("action", "N"),
        BODY.replace("10", "N"),
        BODY.replace("11", "N"),
        BODY.replace("1:", "N:"),
        format!("{BODY}set revision = N\n"),
    ];
    let schema = schema();
    for case in cases {
        let valid = case.replace('N', "9223372036854775807");
        schema.cpp("stock", "reserve", &valid).unwrap();
        let large = case.replace('N', "9223372036854775808");
        schema.compile("stock", "reserve", &large).unwrap();
        let err = schema.cpp("stock", "reserve", &large).unwrap_err();
        assert_eq!(err.code, "R012", "{large}");
    }
}

#[test]
fn native_and_beam_share_the_same_source_diagnostics() {
    let schema = schema();
    for invalid in [
        format!("stop 8 if units % 0 == 0\n{BODY}"),
        format!("stop 8 if units % action == 0\n{BODY}"),
        format!("{BODY}set free = 0"),
        format!("{BODY}01: held -> free"),
        format!("{BODY}set revision = unknown"),
    ] {
        let beam = schema.compile("stock", "reserve", &invalid).unwrap_err();
        let native = schema.cpp("stock", "reserve", &invalid).unwrap_err();
        assert_eq!(beam.code, native.code, "{invalid}");
        assert_eq!(beam.offset, native.offset, "{invalid}");
    }
}

#[test]
fn specialized_cases_keep_amount_and_metadata_overflow_checks_inside_each_route() {
    let source = "move units * 2 by action + 1 invalid 10 short 11\n\
                  3: free -> held\n9: held -> free\nset revision = revision + 1\n";
    let schema = schema();
    let fast = schema.cpp("stock", "reserve", source).unwrap();
    let compact = schema.cpp_compact("stock", "reserve", source).unwrap();
    assert!(compact.contains("case 3: from = 0; to = 1; break;"));
    assert!(compact.contains("case 9: from = 1; to = 0; break;"));
    assert_eq!(compact.matches("__builtin_mul_overflow").count(), 1);
    assert!(!fast.contains("in[from]"));
    let (before, routes) = fast.split_once("switch (").unwrap();
    assert!(before.contains("__builtin_add_overflow(in[4]"));
    assert!(!before.contains("__builtin_mul_overflow"));
    for (label, debit, credit) in [(3, 0, 1), (9, 1, 0)] {
        let (_, tail) = routes.split_once(&format!("case {label}: {{")).unwrap();
        let (body, _) = tail.split_once("    }\n").unwrap();
        let mut tail = body;
        for marker in [
            "__builtin_mul_overflow".into(),
            "return reject(11)".into(),
            format!("__builtin_sub_overflow(in[{debit}]"),
            format!("__builtin_add_overflow(in[{credit}]"),
            "__builtin_add_overflow(in[2]".into(),
            "std::memmove(out, in,".into(),
        ] {
            (_, tail) = tail.split_once(&marker).unwrap();
        }
    }
}

#[test]
fn compact_fallback_limits_routes_input_width_and_generated_bytes() {
    let check = |schema: &Schema, source: &str| {
        let compact = schema.cpp_compact("stock", "reserve", source).unwrap();
        assert_eq!(schema.cpp("stock", "reserve", source).unwrap(), compact);
    };
    let mut schema = schema();
    let mut routes = BODY.to_owned();
    for i in 2..=super::INLINE_ROUTES + 1 {
        routes.push_str(&format!("{i}: held -> free\n"));
    }
    check(&schema, &routes);
    let many_stops = "stop 7 if units == 0\n".repeat(super::INLINE_BYTES / 40);
    check(&schema, &format!("{many_stops}{BODY}"));
    for i in 0..super::INLINE_SLOTS {
        schema.inputs.push(format!("extra{i}"));
    }
    check(&schema, BODY);
}
