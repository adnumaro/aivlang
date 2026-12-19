use std::collections::{BTreeMap, BTreeSet};

type Event = [i64; 8];
type Observation = [i64; 5];

#[derive(Default)]
struct Project {
    version: i64,
    editors: BTreeSet<i64>,
    nodes: BTreeMap<i64, (i64, i64)>,
    publication: [i64; 3],
    successes: BTreeMap<(i64, i64), (Event, Observation)>,
}

impl Project {
    fn observe(&self, code: i64) -> Observation {
        let [published, score, count] = self.publication;
        [code, self.version, published, score, count]
    }

    fn trace(&self, mut node: i64) -> Result<(i64, i64), i64> {
        let mut visited = BTreeSet::new();
        let mut score = 0;
        let mut count = 0;
        while node != 0 {
            if !visited.insert(node) {
                return Err(14);
            }
            let Some(&(delta, next)) = self.nodes.get(&node) else {
                return Err(13);
            };
            score += delta;
            count += 1;
            node = next;
        }
        Ok((score, count))
    }

    fn apply(&mut self, event: Event) -> Observation {
        let [_, actor, request, op, a, b, c, expected] = event;
        if op == 5 {
            return self.observe(0);
        }
        if actor != 1 && !(matches!(op, 2 | 3) && self.editors.contains(&actor)) {
            return self.observe(10);
        }

        let key = (actor, request);
        if let Some(&(original, result)) = self.successes.get(&key) {
            return if original == event { result } else { self.observe(11) };
        }
        if expected != self.version {
            return self.observe(12);
        }

        let next_version = self.version + 1;
        match op {
            1 => {
                if b == 1 {
                    self.editors.insert(a);
                } else {
                    self.editors.remove(&a);
                }
            }
            2 => {
                self.nodes.insert(a, (b, c));
            }
            3 => {
                if self.nodes.remove(&a).is_none() {
                    return self.observe(13);
                }
            }
            4 => match self.trace(a) {
                Ok((score, count)) => self.publication = [next_version, score, count],
                Err(code) => return self.observe(code),
            },
            _ => unreachable!(),
        }

        self.version = next_version;
        let result = self.observe(0);
        self.successes.insert(key, (event, result));
        result
    }
}

pub fn run(events: Vec<[i64; 8]>) -> Vec<[i64; 5]> {
    let mut projects = BTreeMap::<i64, Project>::new();
    events
        .into_iter()
        .map(|event| projects.entry(event[0]).or_default().apply(event))
        .collect()
}
