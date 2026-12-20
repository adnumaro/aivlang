//! The caller orders connections and their matching plans by shard name.
//! Hold every contract lock through preflight. Commits in this same order
//! leave a recognizable prefix if an operator loses a connection.
use super::{
    Client, GrantState, Plan, Transaction, failure, findings, lock_grants, prepare_deployment,
    read_grants,
};
use std::collections::BTreeSet;

fn check_set(dbs: &[Client], plans: &[Plan<'_>]) -> Result<(), String> {
    let mut proofs = BTreeSet::new();
    if !(2..=16).contains(&plans.len())
        || dbs.len() != plans.len()
        || !plans[0].guarded
        || plans[0].read_only
        || plans.iter().any(|plan| {
            !proofs.insert(plan.proof)
                || *plan
                    != Plan {
                        proof: plan.proof,
                        ..plans[0]
                    }
        })
    {
        return Err("Expected one guarded contract with a distinct binding per shard.".into());
    }
    Ok(())
}

fn commit_in_order(transactions: Vec<Transaction<'_>>) -> Result<(), String> {
    for tx in transactions {
        tx.commit().map_err(failure)?;
    }
    Ok(())
}

pub(crate) fn deploy_shards(dbs: &mut [Client], plans: &[Plan<'_>]) -> Result<(), String> {
    check_set(dbs, plans)?;
    let transactions = dbs
        .iter_mut()
        .zip(plans)
        .map(|(db, plan)| prepare_deployment(db, plan, true))
        .collect::<Result<Vec<_>, _>>()?;
    commit_in_order(transactions)
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Revoke,
    Publish,
}

const CHANGED: &str = "Shard grant state changed. Audit before retrying.";

// Each shard is in exactly one of three states in commit order:
//   published (n+1, target), disabled (n, ''), old (n, previous).
// Published and old must never coexist. A completed change consumes n,
// including a completed disable. An interrupted publish pins the target.
fn next_step(states: &[GrantState], expected: i64, target: &str) -> Result<Step, String> {
    let published = states
        .iter()
        .take_while(|s| s.epoch == expected + 1 && s.digest == target)
        .count();
    let waiting = &states[published..];
    if waiting.is_empty() || waiting.iter().any(|s| s.epoch != expected) {
        return Err(CHANGED.into());
    }
    let disabled = waiting.iter().take_while(|s| s.digest.is_empty()).count();
    let old = &waiting[disabled..];
    if old.is_empty() {
        return Ok(Step::Publish);
    }
    if published != 0 || expected == 0 || old.iter().any(|s| s.digest != old[0].digest) {
        return Err(CHANGED.into());
    }
    Ok(Step::Revoke)
}

/// Local readers need only their own PostgreSQL grant lock. Before exposing
/// any new grant, drain old readers and durably disable every old binding.
/// The two passes deliberately allow temporary denial. No prepared
/// transactions or remote grant queries are needed on the application path.
pub(crate) fn activate_shards(
    dbs: &mut [Client],
    plans: &[Plan<'_>],
    expected: i64,
    digest: &str,
) -> Result<i64, String> {
    check_set(dbs, plans)?;
    if !(0..i64::MAX).contains(&expected)
        || (!digest.is_empty()
            && (digest.len() != 64
                || !digest
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))))
    {
        return Err(CHANGED.into());
    }
    let schema = plans[0].schema()?;
    let update = format!(
        "UPDATE ONLY {schema}.contract SET grant_epoch=$1, grant_digest=$2
         WHERE singleton AND grant_epoch=$3"
    );
    for final_pass in [false, true] {
        let mut locked = dbs
            .iter_mut()
            .zip(plans)
            .map(|(db, plan)| lock_grants(db, plan, &schema))
            .collect::<Result<Vec<_>, _>>()?;
        let mut states = Vec::with_capacity(plans.len());
        for (tx, plan) in locked.iter_mut().zip(plans) {
            let issues = findings(tx, plan, &schema)?;
            if !issues.is_empty() {
                return Err(issues.join(" "));
            }
            states.push(read_grants(tx, &schema)?);
        }
        // A competing operator can win the epoch between the passes.
        // Recheck the whole set under fresh locks before publishing.
        let step = next_step(&states, expected, digest)?;
        let (epoch, value) = match step {
            Step::Revoke if final_pass => return Err(CHANGED.into()),
            Step::Revoke => (expected, ""),
            Step::Publish => (expected + 1, digest),
        };
        for (tx, state) in locked.iter_mut().zip(states) {
            if state.epoch == epoch && state.digest == value {
                continue;
            }
            if tx
                .execute(&update, &[&epoch, &value, &expected])
                .map_err(failure)?
                != 1
            {
                return Err(CHANGED.into());
            }
        }
        commit_in_order(locked)?;
        if step == Step::Publish {
            break;
        }
    }
    Ok(expected + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(epoch: i64, digest: &str) -> GrantState {
        GrantState::new(epoch, digest.to_owned())
    }

    #[test]
    fn every_interrupted_commit_prefix_has_a_safe_resume() {
        for size in 2..=16 {
            for cut in 0..size {
                let staging: Vec<_> = (0..size)
                    .map(|i| state(1, if i < cut { "" } else { "old" }))
                    .collect();
                assert_eq!(next_step(&staging, 1, "new"), Ok(Step::Revoke));
                assert!(next_step(&staging, 0, "").is_err());
                for target in ["new", ""] {
                    let publishing: Vec<_> = (0..size)
                        .map(|i| {
                            if i < cut {
                                state(2, target)
                            } else {
                                state(1, "")
                            }
                        })
                        .collect();
                    assert_eq!(next_step(&publishing, 1, target), Ok(Step::Publish));
                    if cut > 0 {
                        assert!(next_step(&publishing, 1, "different").is_err());
                        assert!(next_step(&publishing, 2, "different").is_err());
                    }
                }
            }
        }
    }

    #[test]
    fn recheck_refuses_a_lost_epoch_even_after_disabling_every_shard() {
        for winner in ["", "new"] {
            let completed = [state(2, winner), state(2, winner)];
            for loser in ["", "new", "other"] {
                assert!(next_step(&completed, 1, loser).is_err());
            }
        }
    }

    #[test]
    fn reject_drift_or_a_publish_without_a_complete_revocation_barrier() {
        for invalid in [
            [state(2, "new"), state(1, "old")],
            [state(1, "old"), state(1, "")],
            [state(1, ""), state(2, "new")],
            [state(1, "old"), state(1, "other")],
            [state(3, "new"), state(1, "")],
        ] {
            assert!(next_step(&invalid, 1, "new").is_err());
        }
    }
}
