//! Public synthetic PUB-02 observations. Retain secret material only in memory.
use super::*;

pub(super) fn oracle(title: &str, first: &str) -> Value {
    let mut child = aivlang::beam_command(KIT, &[])
        .args(["run", "tests/access_postgres/publication/oracle"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let input = json!({"title":title,"content":format!("{title}-{PRIVATE}"),"first":first});
    writeln!(child.stdin.take().unwrap(), "{input}").unwrap();
    let reply = child.wait_with_output().unwrap();
    assert!(reply.status.success());
    serde_json::from_slice(&reply.stdout).unwrap()
}

// Compare private outcomes too. A timeout and a policy refusal can both return 403.
pub(super) struct Listener {
    pub host: Host,
    expected: Vec<(u16, String)>,
}

impl Listener {
    pub fn start(f: &Fixture, project: &Path, directory: &str) -> Self {
        let mut cmd = f.cli(project, "serve");
        cmd.env("AIV_TRACE", "1")
            .env("AIV_IDENTITY_FILE", f.root.path().join(directory));
        Self {
            host: f.start_command(cmd),
            expected: vec![],
        }
    }

    pub fn expect(&mut self, step: &Value) -> u16 {
        let status = step["status"].as_u64().unwrap() as u16;
        self.expected
            .push((status, step["outcome"].as_str().unwrap().to_owned()));
        status
    }

    pub fn send(&mut self, token: &str, body: &Value, step: &Value) -> Value {
        let status = self.expect(step);
        let received = post(&self.host.address, token, body, status);
        assert!(received == step["body"], "unexpected publication response");
        received
    }

    pub fn seed(&mut self, f: &Fixture, expected: &Value) {
        for revision in 1..=7 {
            let id = format!("save{revision}");
            let mut value = expected["draft"]["body"]["value"].clone();
            if revision != 7 {
                value["title"] = json!(format!("Earlier {revision}"));
            }
            let request = json!({"key":"42","id":id,"version":revision-1,"value":value});
            let receipt = post(&self.host.address, &f.owner, &request, 200);
            assert_eq!(
                receipt,
                json!({"commit":true,"id":id,"key":"42","version":revision})
            );
            self.expected.push((200, "commit".into()));
        }
        self.send(&f.owner, &json!({"key":"42"}), &expected["draft"]);
    }

    pub fn stop(mut self) {
        let pipe = self.host.child.stderr.take().unwrap();
        drop(self.host);
        let observed: Vec<_> = BufReader::new(pipe)
            .lines()
            .map(|line| {
                let event: Value = serde_json::from_str(&line.unwrap()).unwrap();
                assert_eq!(event["event"], "transaction");
                assert!(event["duration_us"].is_u64() && event.as_object().unwrap().len() == 4);
                (
                    event["status"].as_u64().unwrap() as u16,
                    event["outcome"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(observed, self.expected);
    }
}

// One chapter per namespace. Include row identity to detect replacement even
// when the visible status and the number of encrypted frames stay unchanged.
#[derive(PartialEq)]
pub(super) struct Ledger(Vec<Value>);

impl Ledger {
    pub fn capture(f: &mut Fixture, expected: &Value, count: usize) -> Self {
        let sql = format!(
            "SELECT revision,visible,entity_key,jsonb_build_array(l,l.xmin)
             FROM aiv_tx_{}.ledger l ORDER BY revision",
            f.ns
        );
        let rows = f.admin.query(&sql, &[]).unwrap();
        let statuses: Vec<_> = expected["history"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .collect();
        assert_eq!(rows.len(), count);
        let mut images = vec![];
        for (i, row) in rows.iter().enumerate() {
            let revision: i64 = row.get(0);
            let visible: String = row.get(1);
            assert_eq!(revision, i as i64 + 1);
            let fields: Value = serde_json::from_str(&visible).unwrap();
            assert!(
                fields == json!({"status":statuses[i]}),
                "unexpected SQL projection"
            );
            assert!(row.get::<_, Vec<u8>>(2) == rows[0].get::<_, Vec<u8>>(2));
            images.push(row.get(3));
        }
        Self(images)
    }

    pub fn appended(&self, drafts: &Self) {
        assert_eq!(self.0.len(), drafts.0.len() + 1);
        assert!(self.0.starts_with(&drafts.0), "draft history changed");
    }

    pub fn unchanged(&self, f: &mut Fixture, expected: &Value) {
        assert!(
            *self == Self::capture(f, expected, self.0.len()),
            "ledger changed"
        );
    }

    pub fn audit(&self, f: &Fixture, project: &Path, epoch: u64) {
        let report = output(
            f.cli(project, "audit")
                .args(["--deep", "--active", "--json"])
                .env("AIV_IDENTITY_FILE", f.root.path().join("directory")),
            true,
        );
        assert_eq!(report["ok"], true);
        assert_eq!(report["active_directory_match"], true);
        assert_eq!(report["grants"], json!({"epoch":epoch, "enabled":true}));
        assert_eq!(report["history_rows"], self.0.len());
    }
}
