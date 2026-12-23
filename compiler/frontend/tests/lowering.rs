// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Exercise the public lowering boundary without the Kit, OTP or a filesystem.
use aiv_core::parse::{
    Token,
    lexer::{Spanned, make_equation_tokenizer},
};
use aiv_frontend::{declarations, lower_expressions};
use aiv_transition::Diagnostic;

fn lower(source: &str, imports: &[&str]) -> Result<Vec<Spanned>, Diagnostic> {
    let tokens = make_equation_tokenizer(source)
        .collect::<Result<_, _>>()
        .unwrap();
    let imports = imports.iter().map(|path| path.to_string()).collect();
    lower_expressions("demo", source, tokens, &imports)
}

#[test]
fn interpolation_preserves_the_original_utf8_spans() {
    let source = "greet name = f\"海 $name\"\r\nnext n =\r\n  f\"$n:d\"\r\n";
    let out = lower(source, &[]).unwrap();
    let lines = declarations(source, &out);
    assert_eq!(lines.len(), 2);
    let name = source.rfind("name").unwrap() as u32;
    assert!(lines[0].contains(&(
        name,
        Token::Name {
            name: "name".into()
        },
        name + 4
    )));
}

#[test]
fn object_values_expand_field_paths_before_object_validation() {
    let source = "main r = #{visible:r@task@active(False)}";
    let out = lower(source, &["aiv/json"]).unwrap();
    let calls = out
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
    let at = source.find("False").unwrap() as u32;
    assert!(out.contains(&(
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
    ] {
        let err = lower(source, &[]).unwrap_err();
        assert_eq!(err.code, code);
        assert_eq!(err.module, "demo");
        assert_eq!(err.offset as usize, source.find(location).unwrap());
        assert_eq!(&*err.message, message);
    }
}
