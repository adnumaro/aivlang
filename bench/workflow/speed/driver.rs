mod workflow;
use std::hint::black_box;
use std::io::{self, Read};
use std::time::Instant;

fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let mut nums = text.split_whitespace().map(|x| x.parse::<i64>().unwrap());
    while let Some(n) = nums.next() {
        let count = nums.next().unwrap();
        let events: Vec<[i64; 8]> = (0..n)
            .map(|_| std::array::from_fn(|_| nums.next().unwrap()))
            .collect();
        let expected: Vec<[i64; 5]> = (0..n)
            .map(|_| std::array::from_fn(|_| nums.next().unwrap()))
            .collect();
        for _ in 0..count {
            let batch = events.clone();
            let start = Instant::now();
            let out = black_box(workflow::run(black_box(batch)));
            let elapsed = start.elapsed().as_nanos();
            assert_eq!(out, expected);
            let digest = out
                .iter()
                .flatten()
                .fold(0_i64, |a, v| (a * 6449 + v + 1_000_000_007) % 1_000_000_007);
            println!("{elapsed} {digest}");
        }
    }
}
