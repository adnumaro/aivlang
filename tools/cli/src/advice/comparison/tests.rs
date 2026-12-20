//! Exhaust the finite vote model independently of the boundary search.
use super::Votes;
use crate::advice::{Delivery, Publication};

fn total(v: &Votes) -> u16 {
    u16::from(v.independent) + u16::from(v.repetitions) + u16::from(v.author)
}

fn admits(p: &Publication, v: &Votes) -> bool {
    if p.current && !v.current {
        return false;
    }
    let mut counted = total(v);
    if p.distinct {
        counted -= u16::from(v.repetitions);
    }
    if !p.author_vote && v.author {
        counted -= 1;
    }
    counted >= u16::from(p.minimum)
}

fn observations() -> Vec<Votes> {
    let mut rows = Vec::new();
    for independent in 0..=64 {
        for repetitions in 0..=64 - independent {
            if independent == 0 && repetitions != 0 {
                continue;
            }
            for author in [false, true] {
                for current in [false, true] {
                    let v = Votes {
                        independent,
                        repetitions,
                        author,
                        current,
                    };
                    if total(&v) <= 64 {
                        rows.push(v);
                    }
                }
            }
        }
    }
    rows.sort_unstable_by_key(total);
    rows
}

// Each policy needs only 65 words. The first set bit in the difference
// identifies the smallest number of ballots, allowing ties in any order.
const WIDTH: usize = u128::BITS as usize;

fn answers(policy: &Publication, rows: &[Votes]) -> Vec<u128> {
    rows.chunks(WIDTH)
        .map(|chunk| {
            chunk.iter().enumerate().fold(0, |mask, (bit, v)| {
                mask | (u128::from(admits(policy, v)) << bit)
            })
        })
        .collect()
}

fn smallest(deny: &[u128], allow: &[u128], rows: &[Votes]) -> Option<u16> {
    for (i, (&a, &b)) in deny.iter().zip(allow).enumerate() {
        let changed = b & !a;
        if changed != 0 {
            let bit = changed.trailing_zeros() as usize;
            return Some(total(&rows[i * WIDTH + bit]));
        }
    }
    None
}

#[test]
fn both_directions_match_exhaustive_search_for_every_approval_policy_pair() {
    let rows = observations();
    // Per freshness value there are two rows without independent voters.
    // With at least one, sum 1..64 without the author and 1..63 with one.
    assert_eq!(rows.len(), 8196);
    let mut policies = Vec::new();
    for minimum in 0..=64 {
        for flags in 0..8 {
            let policy = Publication {
                minimum,
                distinct: flags & 1 != 0,
                current: flags & 2 != 0,
                author_vote: flags & 4 != 0,
                delivery: Delivery::Inbox,
                deduplicate: false,
                exactly_once: false,
            };
            let mask = answers(&policy, &rows);
            policies.push((policy, mask));
        }
    }
    assert_eq!(policies.len(), 520);
    for (i, (old, _)) in policies.iter().enumerate() {
        for (j, (new, _)) in policies.iter().enumerate() {
            let witnesses = super::boundaries(old, new);
            for (direction, (from, to)) in [(i, j), (j, i)].into_iter().enumerate() {
                let (denied, before) = &policies[from];
                let (admitted, after) = &policies[to];
                let want = smallest(before, after, &rows);
                let got = witnesses[direction].as_ref().map(|v| {
                    assert!(v.repetitions == 0 || v.independent > 0);
                    assert!(total(v) <= 64);
                    assert!(!admits(denied, v), "policy {from} must deny");
                    assert!(admits(admitted, v), "policy {to} must admit");
                    total(v)
                });
                assert_eq!(got, want, "old={i} new={j} direction={direction}");
            }
        }
    }
}
