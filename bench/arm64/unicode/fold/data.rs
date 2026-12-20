//! Pack simple Unicode case mappings into sorted constant-stride ranges.
//! The compiled matcher reads the embedded table. No generator runs in the guest.
use std::{collections::BTreeMap, env, fs, path::PathBuf};

fn packed(out: &mut String, n: u32) {
    assert!(n < 1 << 24);
    for shift in [18, 12, 6, 0] {
        let c = 48 + ((n >> shift) & 63) as u8;
        out.push(if c == b'\\' { '~' } else { c as char });
    }
}

fn read_pairs(path: PathBuf) -> BTreeMap<u32, u32> {
    let source = fs::read_to_string(path).unwrap();
    let mut mappings = BTreeMap::new();
    for row in source.lines() {
        let mut fields = row.split(';').map(str::trim);
        let from = fields.next().unwrap();
        if !matches!(fields.next(), Some("C" | "S")) {
            continue;
        }
        let from = u32::from_str_radix(from, 16).unwrap();
        let to = u32::from_str_radix(fields.next().unwrap(), 16).unwrap();
        assert!(mappings.insert(from, to).is_none());
    }
    mappings
}

fn vectors(mappings: &BTreeMap<u32, u32>, prefix: &str) -> String {
    // Keep source test vectors independent of range compression.
    let mut left = String::new();
    let mut right = String::new();
    for (&from, &to) in mappings {
        for (c, buffer) in [(from, &mut left), (to, &mut right)] {
            let letter = char::from_u32(c).unwrap();
            assert!(!letter.is_ascii() || letter.is_ascii_alphabetic());
            if !buffer.is_empty() {
                buffer.push('|');
            }
            buffer.push(letter);
        }
    }
    format!("{prefix}left = \"{left}\"\n{prefix}right = \"{right}\"\n")
}

fn main() {
    let mut args = env::args_os().skip(1).map(PathBuf::from);
    let mappings = read_pairs(args.next().unwrap());
    let mut newer = read_pairs(args.next().unwrap());
    let dir = args.next().unwrap();
    assert_eq!(newer.len(), 1512);
    for (from, to) in &mappings {
        assert_eq!(newer.remove(from), Some(*to));
    }
    assert_eq!(newer.len(), 28);
    assert_eq!(mappings.len(), 1484);
    assert!(mappings.values().all(|to| !mappings.contains_key(to)));
    let mut rows = mappings.iter().map(|(&a, &b)| (a, b)).peekable();
    let mut data = String::new();
    // Prefer a contiguous run, otherwise support alternating upper/lower pairs.
    while let Some((first, target)) = rows.next() {
        let mut last = first;
        let step = if let Some(&(next, dst)) = rows.peek() {
            if next == first + 2 && dst == target + 2 {
                2
            } else {
                1
            }
        } else {
            1
        };
        while rows.peek() == Some(&(last + step, target + (last - first) + step)) {
            last += step;
            rows.next();
        }
        packed(&mut data, first);
        packed(&mut data, last);
        packed(&mut data, 2 * target + (step - 1));
    }
    fs::write(dir.join("casefold.aivl"), format!("ranges = \"{data}\"\n")).unwrap();
    fs::write(
        dir.join("pairs.aivl"),
        vectors(&mappings, "") + &vectors(&newer, "later_"),
    )
    .unwrap();
    println!(
        "{} simple mappings in {} ranges",
        mappings.len(),
        data.len() / 12
    );
}
