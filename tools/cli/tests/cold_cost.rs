//! Visible prompt and answer accounting. No model or provider traffic.
use serde_json::Value;
use std::{fs, path::Path};
use tiktoken_rs::o200k_base_singleton;

#[test]
fn report_each_cold_attempt_with_the_entire_visible_prompt() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/cold");
    let read = |file: &str| fs::read_to_string(dir.join(file)).unwrap();
    let count = |text: &str| o200k_base_singleton().encode_ordinary(text).len();
    let prefix = "Do not use tools, other context, markdown fences, or explanations. ";
    let mut totals = vec![];
    for (task, lesson) in [
        ("a", ""),
        ("a", "_syntax"),
        ("b", ""),
        ("b", "_syntax"),
        ("b", "_pattern"),
    ] {
        let brief = read(&format!("tasks/{task}.txt"));
        let mut prompt = format!("{prefix}{}", brief.trim());
        if !lesson.is_empty() {
            let hint = read(&format!("lessons/{task}{lesson}.txt"));
            prompt.push_str(&format!("\nAiv syntax:\n{}", hint.trim()));
        }
        for author in ["luna", "astra"] {
            let name = format!("{task}_{author}{lesson}");
            let record: Value =
                serde_json::from_str(&read(&format!("authors/{name}.json"))).unwrap();
            let output = count(&read(&format!("authors/{name}.aivl")));
            assert_eq!(record["output_tokens"], output);
            let input = count(&prompt);
            let total = input + output;
            println!(
                "{name}\t{input}\t{output}\t{total}\t{}",
                record["assessment"]["status"]
            );
            totals.push((
                name,
                input,
                output,
                total,
                record["assessment"]["status"].as_str().unwrap().to_string(),
            ));
        }
    }
    let table = totals
        .iter()
        .map(|(name, input, output, total, status)| {
            format!("| `{name}` | {input} | {output} | {total} | {status} |")
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        read("README.md").contains(&table),
        "Update visible token accounting\n{table}"
    );
}
