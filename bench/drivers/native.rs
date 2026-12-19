mod fee;
mod ledger;
use std::io::{self, BufRead};
use std::time::Instant;

fn transition(r: &[i64; 12]) -> [i64; 9] {
    ledger::step(r[..8].try_into().unwrap(), r[8], r[9], r[10], r[11])
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let simple = args[0] == "fee";
    let [count, workers, samples]: [usize; 3] =
        std::array::from_fn(|i| args[i + 1].parse().unwrap());
    let data: Vec<_> = io::stdin()
        .lock()
        .lines()
        .map(|line| {
            let mut r = [0; 12];
            for (i, s) in line.unwrap().split_whitespace().enumerate() {
                r[i] = s.parse().unwrap();
            }
            r
        })
        .collect();
    if count == 0 {
        for r in &data {
            if simple {
                println!("{}", fee::fee(r[0], r[1], r[2]));
            } else {
                for n in transition(r) {
                    print!("{n} ");
                }
                println!();
            }
        }
        return;
    }
    for _ in 0..=samples {
        let start = Instant::now();
        let data = &data;
        let sum: i64 = std::thread::scope(|s| {
            let jobs: Vec<_> = (0..workers)
                .map(|w| {
                    s.spawn(move || {
                        let mut total = 0;
                        for i in count / workers * w..count / workers * (w + 1) {
                            let r = &data[i & (data.len() - 1)];
                            if simple {
                                total += fee::fee(r[0], r[1], r[2]);
                            } else {
                                for (k, v) in transition(r).into_iter().enumerate() {
                                    total += (k as i64 + 1) * v;
                                }
                            }
                        }
                        total
                    })
                })
                .collect();
            jobs.into_iter().map(|j| j.join().unwrap()).sum()
        });
        println!("{} {sum}", start.elapsed().as_nanos());
    }
}
