//! Observe the real guarded dispatcher through a separate sender and SQL observer.
use super::*;

pub(super) struct Inbox {
    observer: Client,
    schema: String,
    sender: String,
    url: String,
    key: String,
    receipts: Option<Value>,
}

impl Drop for Inbox {
    fn drop(&mut self) {
        let result = self.observer.batch_execute(&format!(
            "DROP SCHEMA IF EXISTS {} CASCADE; DROP ROLE {};",
            self.schema, self.sender
        ));
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

impl Inbox {
    pub(super) fn install(f: &Fixture, project: &Path) -> Self {
        let mut observer = Client::connect(&f.admin_url, NoTls).unwrap();
        let sender = format!("sender_{}", f.ns);
        let password = secret();
        let (_, endpoint) = f.admin_url.split_once('@').unwrap();
        observer
            .batch_execute(&format!(
                "CREATE ROLE {sender} LOGIN NOINHERIT PASSWORD '{password}'"
            ))
            .unwrap();
        let inbox = Self {
            observer,
            schema: format!("aiv_events_{}", f.ns),
            url: format!("postgresql://{sender}:{password}@{endpoint}"),
            sender,
            key: secret(),
            receipts: None,
        };
        inbox.check(
            f,
            project,
            &["--install", &inbox.sender],
            json!({"ok":true,"installed":true}),
        );
        inbox
    }

    // Omit --on so the publication field comes from the approved access contract.
    fn check(&self, f: &Fixture, project: &Path, args: &[&str], expected: Value) {
        let mut cmd = f.cli(project, "dispatch");
        cmd.args(args).env("AIV_DISPATCH_KEY", &self.key);
        if args.first() == Some(&"--install") {
            cmd.env_remove("AIV_DATABASE_URL")
                .env_remove("AIV_DISPATCH_DATABASE_URL")
                .env("AIV_ADMIN_DATABASE_URL", &f.admin_url);
        } else {
            cmd.env("AIV_DISPATCH_DATABASE_URL", &self.url)
                .env("AIV_IDENTITY_FILE", f.root.path().join("directory"));
        }
        let out = cmd.output().unwrap();
        for bytes in [&out.stdout, &out.stderr] {
            f.assert_redacted(bytes, &self.key, &self.url);
        }
        let action = args.first().copied().unwrap_or("delivery");
        assert!(out.status.success(), "guarded dispatch {action} failed");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(report == expected, "unexpected dispatch {action} report");
    }

    // Check each table independently, then require a complete ticket, attempt and
    // owner match. Retain the full rows and transaction IDs privately to detect
    // even a replacement with the same totals on a subsequent scan.
    fn snapshot(&mut self, sent: i64) -> Value {
        let s = &self.schema;
        let row = self
            .observer
            .query_one(
                &format!(
                    "SELECT (SELECT count(*) FROM {s}.jobs),
                    (SELECT count(*) FROM {s}.ownership),
                    (SELECT count(*) FROM {s}.inbox),
                    coalesce(jsonb_agg(jsonb_build_array(j,o,i,j.xmin,o.xmin,i.xmin)
                                       ORDER BY j.ticket), '[]'::jsonb)
             FROM {s}.jobs j JOIN {s}.ownership o USING(ticket,attempt,owner)
             JOIN {s}.inbox i USING(ticket,owner)
             WHERE j.state='sent' AND j.attempt=1 AND j.expires IS NULL"
                ),
                &[],
            )
            .unwrap();
        let pairs: Value = row.get(3);
        let joined = pairs.as_array().unwrap().len() as i64;
        assert_eq!([row.get(0), row.get(1), row.get(2), joined], [sent; 4]);
        pairs
    }

    // --status walks the authenticated history and reconciles every job against
    // its source. It must leave the durable queue untouched.
    fn status(&self, f: &Fixture, project: &Path, rows: i64, matched: i64, sent: i64) {
        self.check(
            f,
            project,
            &["--status"],
            json!({"ok":true,"scanned":rows,"matched":matched,"backlog":matched-sent,
                   "pending":0,"active":0,"expired":0,"sent":sent,"cancelled":0,
                   "dead":0,"retries":0}),
        );
    }

    pub(super) fn pending(&mut self, f: &Fixture, project: &Path, rows: i64, matched: i64) {
        self.snapshot(0);
        self.status(f, project, rows, matched, 0);
        self.snapshot(0);
    }

    pub(super) fn drain(&mut self, f: &Fixture, project: &Path, rows: i64, matched: i64) {
        self.pending(f, project, rows, matched);
        let report = |work: i64| {
            json!({"ok":true,"scanned":rows,"matched":matched,"staged":work,
                   "claims":work,"worker_failures":0,"backlog":0,"pending":0,
                   "active":0,"sent":matched,"cancelled":0,"dead":0,"tickets":[]})
        };
        self.check(f, project, &[], report(matched));
        self.receipts = Some(self.snapshot(matched));
        self.check(f, project, &[], report(0));
        self.sent(f, project, rows, matched);
    }

    pub(super) fn sent(&mut self, f: &Fixture, project: &Path, rows: i64, matched: i64) {
        let current = self.snapshot(matched);
        assert!(self.receipts.as_ref() == Some(&current), "inbox changed");
        self.status(f, project, rows, matched, matched);
        assert!(
            self.snapshot(matched) == current,
            "status changed the inbox"
        );
    }
}
