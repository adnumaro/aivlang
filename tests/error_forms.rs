//! Token comparisons for grammar candidates. Only the examples in the
//! executable test suite are legal Aiv. A short throw would change control flow.
#[test]
fn error_spelling_cost() {
    let a = tiktoken_rs::o200k_base_singleton();
    let b = tiktoken_rs::cl100k_base_singleton();
    for expression in [
        r#"~e"missing""#,
        r#"Error("missing")"#,
        r#"throw Error "missing""#,
        r#"~e::CustomError"missing""#,
        r#"~e:CustomError"missing""#,
        r#"~e(CustomError("missing"))"#,
        r#"Error(CustomError("missing"))"#,
        r#"throw CustomError "missing""#,
        r#"~e:Module::Error"missing""#,
        r#"~e:module.Error"missing""#,
        r#"throw Module::Error "missing""#,
        r#"~e(module.Error("missing"))"#,
        r#"Error(module.Error("missing"))"#,
        "~e(Missing)",
        "Error(Missing)",
        "~e(domain.Missing)",
        "Error(domain.Missing)",
        "~e:Missing",
        "~e.Missing",
        "aivk discover main.username --name domain.Error",
        "domain.Error(field:String,reason:String)->domain.SignupError\n",
        "throw Missing",
        r#"~e(domain.Error(field: "Username", reason: "reserved"))"#,
        r#"~e(domain.Error("Username", "reserved"))"#,
        r#"~e(domain.Error("Username","reserved"))"#,
        r#"~e(domain.Error "Username" "reserved")"#,
        r#"Error(domain.Error("Username","reserved"))"#,
        r#"~e(domain.Reserved)"#,
        "~e Missing",
        "~e domain.Missing",
        "~e CustomError(\"missing\")",
        "~e module.Error(\"missing\")",
        "~e CustomError \"missing\"",
        "err Missing",
        "err domain.Missing",
        "!Missing",
        "~Missing",
        "~e!Missing",
        r#"~e(domain.Invalid(field: "name", code: "missing"))"#,
    ] {
        let branch = format!("  empty -> {expression}\n");
        println!(
            "{:2} {:2} {:2} {:2} {expression}",
            a.encode_ordinary(expression).len(),
            b.encode_ordinary(expression).len(),
            a.encode_ordinary(&branch).len(),
            b.encode_ordinary(&branch).len()
        );
    }
}
