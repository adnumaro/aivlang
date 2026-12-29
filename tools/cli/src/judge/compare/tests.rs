use super::{
    base64,
    browser::{Browser, UDP},
    cut, families,
    server::{KEPT, keep},
};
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

/// The check before a design runs finds the hole that it looks for, whichever of its two names
/// the switch has here.
#[test]
#[ignore = "requires Chromium and loopback sockets"]
fn a_chromium_that_lets_a_packet_out_is_found() {
    let closed = |switches: &[&str]| {
        let browser = Browser::start(None, switches).unwrap_or_else(|_| panic!("no Chromium"));
        browser.closed().unwrap_or_else(|why| panic!("{why:?}"))
    };
    assert!(!closed(&[]), "Without the switch a packet arrives");
    assert!(closed(&UDP));
}

#[test]
fn a_design_cannot_fill_the_memory_with_addresses() {
    let mut list = BTreeSet::new();
    for at in 0..KEPT + 10 {
        keep(&mut list, &format!("{at}{}", "x".repeat(1000)));
    }
    assert_eq!(list.len(), KEPT);
    assert!(list.iter().all(|one| one.len() == 500));
}
