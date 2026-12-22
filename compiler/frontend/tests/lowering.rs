// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Exercise the public lowering boundary without the Kit, OTP or a filesystem.
use aiv_core::parse::{Token, lexer::make_equation_tokenizer};
use aiv_frontend::{Lowered, declarations, lower_expressions};
use aiv_transition::Diagnostic;

fn lower(source: &str, imports: &[&str]) -> Result<Lowered, Diagnostic> {
    let tokens = make_equation_tokenizer(source)
        .collect::<Result<_, _>>()
        .unwrap();
    let imports = imports.iter().map(|path| path.to_string()).collect();
    lower_expressions("demo", source, tokens, &imports, false)
}

#[test]
fn print_interpolation_and_trace_preserve_the_original_utf8_spans() {
    let source = "greet name = ~p\"海 $name\"\r\nnext x =\r\n  ~t(x)\r\n";
    let out = lower(source, &["aiv/console", "aiv/observe"]).unwrap();
    assert!(!out.error_sigil);
    let lines = declarations(source, &out.tokens);
    assert_eq!(lines.len(), 2);
    let name = source.rfind("name").unwrap() as u32;
    assert!(lines[0].contains(&(
        name,
        Token::Name {
            name: "name".into()
        },
        name + 4
    )));
    let at = source.find("~t").unwrap() as u32;
    let site = Token::String {
        value: format!("demo.next@{at}").into(),
    };
    assert!(lines[1].contains(&(at, site, at)));
}

#[test]
fn error_construction_reserves_the_constructor_only_for_a_real_sigil() {
    assert!(!lower(r#"main = "~e(missing)""#, &[]).unwrap().error_sigil);
    for source in [r#"main = ~e"missing""#, "main = ~e(Missing)"] {
        let out = lower(source, &[]).unwrap();
        assert!(out.error_sigil);
        assert!(
            out.tokens
                .iter()
                .any(|(_, t, _)| matches!(t, Token::UpName { name } if name == "Error"))
        );
    }
}

#[test]
fn object_values_expand_field_paths_before_object_validation() {
    let source = "main r = #{visible:r@task@active(false)}";
    let out = lower(source, &["aiv/json"]).unwrap();
    let calls = out
        .tokens
        .windows(3)
        .filter_map(|window| match window {
            [
                (_, Token::Name { name }, _),
                (_, Token::Dot, _),
                (_, Token::Name { name: function }, _),
            ] if name == "json" => Some(function.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(calls, ["obj", "value", "bool", "get", "get"]);
    let at = source.find("false").unwrap() as u32;
    assert!(out.tokens.contains(&(
        at,
        Token::UpName {
            name: "False".into()
        },
        at + 5
    )));
}

#[test]
fn approved_imports_are_distinct_and_never_derived_from_use() {
    for (source, term, required) in [
        ("main = ~p(1)", "~p", "aiv/console"),
        ("main = ~t(1)", "~t", "aiv/observe"),
        ("main r = r@id", "r@", "aiv/json"),
        ("main r = #{id:r@id}", "#{", "aiv/json"),
    ] {
        let others: Vec<_> = ["aiv/console", "aiv/observe", "aiv/json"]
            .into_iter()
            .filter(|name| *name != required)
            .collect();
        let err = lower(source, &others).unwrap_err();
        assert_eq!(err.code, "A002");
        assert_eq!(err.module, "demo");
        assert_eq!(err.offset as usize, source.find(term).unwrap());
        assert!(err.message.contains(required));
    }
}

#[test]
fn syntax_diagnostics_precede_json_authorization() {
    for (source, code, location, message) in [
        (
            "main = @tag",
            "P003",
            "@",
            "Attributes are forbidden in equations.",
        ),
        (
            "main r = r@key(other)",
            "P004",
            "(",
            "Use one literal Int, String or Bool fallback.",
        ),
        (
            r#"main = #{id:1,"\u{69}d":2}"#,
            "P004",
            "\"",
            "Duplicate object key.",
        ),
        (
            r#"main = ~print"hi""#,
            "P005",
            "~",
            "Replace ~print with ~p. Keep the argument unchanged.",
        ),
    ] {
        let err = lower(source, &[]).unwrap_err();
        assert_eq!(err.code, code);
        assert_eq!(err.module, "demo");
        assert_eq!(err.offset as usize, source.find(location).unwrap());
        assert_eq!(&*err.message, message);
    }
}
