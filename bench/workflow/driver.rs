mod workflow;
use std::io::{self, Read};

fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut nums = text.split_whitespace().map(|x| x.parse::<i64>().unwrap());
    while let Some(n) = nums.next() {
        let batch = (0..n)
            .map(|_| std::array::from_fn(|_| nums.next().unwrap()))
            .collect();
        let results = workflow::run(batch);
        assert_eq!(results.len(), n as usize);
        for [code, v, p, s, k] in results {
            println!("{code} {v} {p} {s} {k}");
        }
    }
}
