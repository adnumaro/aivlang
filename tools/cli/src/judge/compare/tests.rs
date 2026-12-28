use super::{base64, cut, families};
use std::collections::BTreeSet;

#[test]
fn an_address_of_google_names_families_and_weights() {
    let found = families(
        "https://fonts.googleapis.com/css2?family=Boat+Sans:ital,wght@0,400;0,700;1,400&family=Wren&family=Lark%20Mono:wght@200..900&display=swap",
    );
    let named = |name: &str, weights: &[u32]| {
        (
            name.to_owned(),
            BTreeSet::from_iter(weights.iter().copied()),
        )
    };
    assert_eq!(
        found,
        [
            named("Boat Sans", &[400, 700]),
            named("Wren", &[]),
            named("Lark Mono", &[200])
        ]
    );
}

#[test]
fn bytes_and_long_texts() {
    for (bytes, text) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
    ] {
        assert_eq!(base64(bytes.as_bytes()), text);
    }
    assert_eq!(cut(&"é".repeat(81)), "é".repeat(80) + "…");
    assert_eq!(cut("Lark"), "Lark");
}
