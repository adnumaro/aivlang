//! Compare spelling candidates on the same entity, without assuming any
//! grammar support. The unmarked form measures the cost of the three flags.
#[test]
fn field_visibility_spelling_cost() {
    let o200k = tiktoken_rs::o200k_base_singleton();
    let cl100k = tiktoken_rs::cl100k_base_singleton();
    for (suffix, expected) in [
        ("", (29, 28)),
        (" Expose", (35, 34)),
        (" Exp", (32, 31)),
        (" Exps", (35, 34)),
    ] {
        let entity = format!(
            "entity Document
  id Id
  workspace WorkspaceId
  title String{suffix}
  content String{suffix}
  owner UserId
  status Status{suffix}
"
        );
        let counts = (
            o200k.encode_ordinary(&entity).len(),
            cl100k.encode_ordinary(&entity).len(),
        );
        println!(
            "{suffix:?} o200k_base {} cl100k_base {}",
            counts.0, counts.1
        );
        assert_eq!(counts, expected, "suffix {suffix:?}");
    }
}
