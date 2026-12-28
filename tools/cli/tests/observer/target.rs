//! Bind a review ledger append to the original request independently of
//! the receipt, the read-back and the implementation under observation.
use super::{Case, Error, Expect, Rows};
use serde_json::Value;
use std::{io::Write, process::Stdio};

pub(super) struct Targets(Vec<Target>);

struct Target {
    id: String,
    key: String,
    version: i64,
    indices: [u8; 64],
}

impl Targets {
    pub(super) fn new(
        namespace: &str,
        shape: &str,
        root: &str,
        // The row in which the namespace has its keys, encrypted with the root key.
        keys: &str,
        case: &Case,
    ) -> Result<Self, Error> {
        let mut writes = Vec::new();
        for step in &case.steps {
            if step.expected == Expect::Commit {
                let request = &step.request;
                writes.push((
                    request["id"].as_str().ok_or(Error::Invalid)?,
                    request["key"].as_str().ok_or(Error::Invalid)?,
                    request["version"].as_i64().ok_or(Error::Invalid)?,
                    step.actor.as_str(),
                ));
            }
        }
        if writes.is_empty() {
            return Ok(Self(Vec::new()));
        }

        // Send only the necessary fields once, before observing the case.
        // Never put credentials in arguments, the environment or diagnostics.
        let pairs: Vec<_> = writes
            .iter()
            .map(|&(id, key, _, person)| (id, key, person))
            .collect();
        let mut input = serde_json::to_vec(&(namespace, shape, root, keys, pairs))
            .map_err(|_| Error::Inconclusive)?;
        input.push(b'\n');
        let mut child = aivlang::beam_command("escript", &[])
            .arg("../../bench/observer/indices.escript")
            .env_remove("ERL_LIBS")
            .env("ERL_FLAGS", "+S 1:1 +A 1 -no_dot_erlang")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| Error::Inconclusive)?;
        let sent = child
            .stdin
            .take()
            .is_some_and(|mut pipe| pipe.write_all(&input).is_ok());
        let output = child.wait_with_output().map_err(|_| Error::Inconclusive)?;
        let (indices, tail) = output.stdout.as_chunks::<64>();
        if !sent || !output.status.success() || !tail.is_empty() || indices.len() != writes.len() {
            return Err(Error::Inconclusive);
        }

        Ok(Self(
            writes
                .into_iter()
                .zip(indices)
                .map(|((id, key, version, _), &indices)| Target {
                    id: id.into(),
                    key: key.into(),
                    version,
                    indices,
                })
                .collect(),
        ))
    }

    pub(super) fn matches(&self, before: &Rows, after: &Rows, request: &Value) -> bool {
        let Some(target) = self.0.iter().find(|t| {
            request["id"] == t.id
                && request["key"] == t.key
                && request["version"].as_i64() == Some(t.version)
        }) else {
            return false;
        };
        let (id, key) = target.indices.split_at(32);
        after.len() == before.len() + 1
            && !before.contains_key(id)
            && after
                .get(id)
                .is_some_and(|row| row.0 == key && Some(row.1) == target.version.checked_add(1))
            && before.iter().all(|(k, row)| after.get(k) == Some(row))
    }
}

/// Such a row of the namespaces "scope" and "other", for a root key and a shape that are public.
pub(super) const SCOPE: &str = "0107070707070707070707070707070707070707070707070746ebf68da086a32e00674c4ea47aafcedf579d73918352db3410724c60b1e3c5cf658601539c353cdc82fd7e53da945574244f48426ebfa7353e2d10c8c600ecc4693e181be8d71f7c8fe78762afae82359b9acfcfa09b020dc0d7f479030d8ac67649ad119f6b7b9d44350b3d6095a44d794ff75fd4c526f4d40be598aded9fb662390010846266a55d186458c4bc85621510da5dbf606b20453f8d3ba9a68ec56187e37e97d7f1dc325f4f081f5abf5d2b5232dbc9db911055b44ca07121a6327136b095f346d69f6af5f3de9938a60870245ae0076a8f71cc71832427444613e92269816408387c725f221cc234701dc3d2a58727a5316aab67adca3948468836cd620aa9f45ca95616c6aeb6bfa4";
const OTHER: &str = "0107070707070707070707070707070707070707070707070756e23d4a9ec8df34e36d8e0429b825a14b8e0e159ed2ceb5498b9e8e25a0318fb6e648c618ebd6705213544cc9d9f6221f6738efee0c377fe543758813c09704403ac3ff04c6cdc59c2c1718797f84196f3cd208b26b3d6b568fbf9e9a0334576da48e5aa02e064f05976bef927540469e39b16897adf6c9c4b4dab15b10350c987f04fffe9796487396791e6930f2cabdbe5c1df7d35b2fa7e6fa507fdb38ed4494c0cb8cf1661452423669a7134f763b13d18d98285c057a0fe9b9d676b6aacbb8eb2a88eec383c3d7458833fd129a44deb7d5956ee0cbb90e2d1bed63f254ba58dc10a8db646044b64e84e2e0b4a7bb910e2d8403b03e2dc0402c45f31d2c7e5398ab3218dc7d44970d52293d5129";

#[cfg(test)]
mod tests {
    use super::super::{cases, fingerprint};
    use super::*;
    use serde_json::json;

    fn sample(steps: Value) -> Case {
        let input = json!({"case":"scope","why":"Bind each append to its request","steps":steps});
        cases::parse(&serde_json::to_vec(&input).unwrap())
            .unwrap()
            .remove(0)
    }

    fn append(rows: &mut Rows, target: &Target) {
        let (id, key) = target.indices.split_at(32);
        rows.insert(
            id.to_vec(),
            (key.to_vec(), target.version + 1, vec![1], "{}".into()),
        );
    }

    #[test]
    fn only_the_original_append_matches_its_scope_identifiers_and_revision() {
        let case = sample(json!([
            {"do":"write","as":"alice","id":"r1","key":"a","version":0,"expect":"commit",
             "value":{"title":"First","content":"Notes","status":"Draft"}},
            {"do":"publish","as":"bob","id":"p1","key":"a","version":1,"expect":"commit"}
        ]));
        let targets = |ns, keys| Targets::new(ns, &"a".repeat(64), &"0".repeat(64), keys, &case);
        let expected = targets("scope", SCOPE).unwrap();
        let other = targets("other", OTHER).unwrap();
        assert!(matches!(targets("scope", OTHER), Err(Error::Inconclusive)));
        let [first, second] = expected.0.as_slice() else {
            panic!("missing target")
        };
        // Public all-zero test key. Pin the four raw PostgreSQL indices in input order.
        assert_eq!(
            fingerprint(&[first.indices.as_slice(), second.indices.as_slice()].concat()),
            "d4631ca8539156c336d55bf939c4808a60afc9a36f5edc21cc907f82153fe214"
        );
        let mut before = Rows::new();
        append(&mut before, first);
        assert!(expected.matches(&Rows::new(), &before, &case.steps[0].request));
        let mut after = before.clone();
        append(&mut after, second);
        let request = &case.steps[1].request;
        assert!(expected.matches(&before, &after, request));
        assert!(!other.matches(&before, &after, request));
        for (field, value) in [
            ("id", json!("p2")),
            ("key", json!("b")),
            ("version", json!(2)),
        ] {
            let mut altered = request.clone();
            altered[field] = value;
            assert!(!expected.matches(&before, &after, &altered));
        }
        assert!(!expected.matches(&before, &after, &case.steps[0].request));
        assert!(!expected.matches(&before, &before, request));
        assert!(!expected.matches(&Rows::new(), &after, request));

        let (id, _) = second.indices.split_at(32);
        let mut changed = after.clone();
        let row = changed.remove(id).unwrap();
        changed.insert(vec![0; 32], row);
        assert!(!expected.matches(&before, &changed, request));
        let mut changed = after.clone();
        changed.get_mut(id).unwrap().0[0] ^= 1;
        assert!(!expected.matches(&before, &changed, request));
        let mut changed = after.clone();
        changed.get_mut(id).unwrap().1 += 1;
        assert!(!expected.matches(&before, &changed, request));
        after.get_mut(&first.indices[..32]).unwrap().2.push(2);
        assert!(!expected.matches(&before, &after, request));
    }

    #[test]
    fn a_read_only_case_has_no_expected_append() {
        let case = sample(json!([{"do":"read","as":"alice","key":"a","expect":"absent"}]));
        let targets =
            Targets::new("scope", &"a".repeat(64), &"0".repeat(64), SCOPE, &case).unwrap();
        assert!(!targets.matches(&Rows::new(), &Rows::new(), &case.steps[0].request));
    }
}
