//! Pack the Unicode Character Database as immutable Aiv string literals.
//! The generator does not perform NFC or derive expected answers by normalizing.
//! All conformance pairs come from Unicode's test files and singleton rules.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

type Decompositions = BTreeMap<u32, Vec<u32>>;

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).unwrap()
}

fn blob(values: impl IntoIterator<Item = u32>) -> String {
    let mut out = String::new();
    for x in values {
        assert!(x < (1 << 24));
        for shift in [18, 12, 6, 0] {
            let b = 48 + ((x >> shift) & 63) as u8;
            out.push(if b == b'\\' { '~' } else { char::from(b) });
        }
    }
    out
}

fn scalar_count(c: u32, d: &Decompositions) -> usize {
    if (0xac00..0xd7a4).contains(&c) {
        return if (c - 0xac00) % 28 == 0 { 2 } else { 3 };
    }
    match d.get(&c) {
        Some(seq) => seq.iter().map(|&x| scalar_count(x, d)).sum(),
        None => 1,
    }
}

fn table(name: &str, values: impl IntoIterator<Item = u32>) -> String {
    format!("\n{name} = \"{}\"\n", blob(values))
}

fn pack(s: &str, dst: &mut Vec<u8>) {
    dst.extend((s.len() as u64).to_le_bytes());
    dst.extend(s.as_bytes());
    dst.push(0);
    dst.resize(dst.len().next_multiple_of(8), 0);
}

fn vectors(file: &str, data: &mut Vec<u8>, singletons: &mut BTreeSet<u32>) -> usize {
    let mut part1 = false;
    let mut lines = 0;
    for line in file.lines() {
        let head = line.split('#').next().unwrap().trim();
        if head.starts_with('@') {
            part1 = head == "@Part1";
            continue;
        }
        if head.is_empty() {
            continue;
        }
        let cols: Vec<String> = head
            .split(';')
            .take(5)
            .map(|field| {
                field
                    .split_whitespace()
                    .map(|s| char::from_u32(hex(s)).unwrap())
                    .collect()
            })
            .collect();
        if part1 {
            assert_eq!(cols[0].chars().count(), 1);
            singletons.remove(&(cols[0].chars().next().unwrap() as u32));
        }
        for (src, want) in [1, 1, 1, 3, 3].iter().enumerate() {
            pack(&cols[src], data);
            pack(&cols[*want], data);
        }
        lines += 1;
    }
    lines
}

fn main() {
    let cache = PathBuf::from(std::env::args().nth(1).unwrap());
    let dest = PathBuf::from(std::env::args().nth(2).unwrap());
    let read = |name: &str| fs::read_to_string(cache.join(name)).unwrap();
    let mut codes = BTreeSet::new();
    let mut decomp = Decompositions::new();
    let mut classes = BTreeMap::new();
    let mut pairs = BTreeMap::new();
    let mut excluded = BTreeSet::new();
    for line in read("DerivedNormalizationProps.txt").lines() {
        let mut fields = line.split('#').next().unwrap().split(';').map(str::trim);
        let range = fields.next().unwrap();
        if fields.next() != Some("Full_Composition_Exclusion") {
            continue;
        }
        let (lo, hi) = range.split_once("..").unwrap_or((range, range));
        excluded.extend(hex(lo)..=hex(hi));
    }
    let mut start = None;
    for line in read("UnicodeData.txt").lines() {
        let v: Vec<&str> = line.split(';').collect();
        let c = hex(v[0]);
        if v[1].ends_with(", First>") {
            start = Some(c);
        } else if v[1].ends_with(", Last>") {
            codes.extend((start.take().unwrap()..=c).filter(|&x| char::from_u32(x).is_some()));
        } else {
            assert!(start.is_none() && char::from_u32(c).is_some());
            codes.insert(c);
        }
        let class = v[3].parse::<u8>().unwrap();
        if class != 0 {
            classes.insert(c, class as u32);
        }
        if v[5].is_empty() || v[5].starts_with('<') {
            continue;
        }
        let seq: Vec<u32> = v[5].split_whitespace().map(hex).collect();
        assert!((1..=2).contains(&seq.len()) && !seq.contains(&0));
        if seq.len() == 2 && !excluded.contains(&c) {
            assert!(pairs.insert((seq[0], seq[1]), c).is_none());
        }
        decomp.insert(c, seq);
    }
    assert!(start.is_none());
    assert_eq!((decomp.len(), classes.len(), pairs.len()), (2081, 968, 961));
    // Validate the fast paths that skip lookups for lower code points.
    assert!(decomp.keys().all(|&c| c >= 192));
    assert!(classes.keys().all(|&c| c >= 768));
    assert!(pairs.keys().all(|&(_, c)| c >= 768));
    assert_eq!(
        codes.iter().map(|&c| scalar_count(c, &decomp)).max(),
        Some(4)
    );
    let mut src = String::new();
    src.push_str(&table(
        "decompositions",
        decomp
            .iter()
            .flat_map(|(&k, v)| [k, v[0], v.get(1).copied().unwrap_or(0)]),
    ));
    src.push_str(&table(
        "classes",
        classes.iter().flat_map(|(&k, &v)| [k, v]),
    ));
    src.push_str(&table(
        "compositions",
        pairs.iter().flat_map(|(&(x, y), &z)| [x, y, z]),
    ));
    fs::write(dest.join("nfc_data.aivl"), src).unwrap();

    let mut data = Vec::new();
    let latest = vectors(&read("NormalizationTest.txt"), &mut data, &mut codes);
    let old = vectors(&read("old.txt"), &mut data, &mut BTreeSet::new());
    for &cp in &codes {
        let text = char::from_u32(cp).unwrap().to_string();
        pack(&text, &mut data);
        pack(&text, &mut data);
    }
    assert_eq!((latest, old, codes.len()), (20_034, 18_722, 280_248));
    let official = (latest + old) * 5 + codes.len();
    println!("{latest} Unicode 17 rows, {old} Unicode 9 rows, {} unchanged Unicode 17 singletons, {official} NFC assertions", codes.len());
    // Two 16 KiB stress cases exercise stable ordering and expansion in bytes.
    pack(&"\u{301}\u{323}".repeat(4096), &mut data);
    pack(
        &("\u{323}".repeat(4096) + &"\u{301}".repeat(4096)),
        &mut data,
    );
    pack(&"\u{344}".repeat(8192), &mut data);
    pack(&"\u{308}\u{301}".repeat(8192), &mut data);
    let checks = official + 2;
    fs::write(dest.join("vectors"), &data).unwrap();
    fs::write(
        dest.join("spec.aivl"),
        format!("size = {}\ncount = {checks}\n", data.len()),
    )
    .unwrap();
}
