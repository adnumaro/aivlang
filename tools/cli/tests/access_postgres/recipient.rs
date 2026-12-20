//! Delivery on the same ledger as the issuer cutoff test. The notification
//! is owed even if the publisher loses access immediately after COMMIT.
use super::*;

pub(super) struct Recipient {
    login: String,
    url: String,
    key: String,
    token: String,
    schema: String,
    admin: Client,
}

impl Recipient {
    pub(super) fn subscribe(f: &Fixture, project: &Path) -> Self {
        let login = format!("recipient_{}", f.ns);
        let password = secret();
        let endpoint = f.admin_url.split_once('@').unwrap().1;
        let mut admin = Client::connect(&f.admin_url, NoTls).unwrap();
        admin
            .batch_execute(&format!(
                "CREATE ROLE {login} LOGIN NOINHERIT PASSWORD '{password}'"
            ))
            .unwrap();
        let recipient = Self {
            url: format!("postgresql://{login}:{password}@{endpoint}"),
            login,
            key: secret(),
            token: secret(),
            schema: format!("aiv_followers_{}", f.ns),
            admin,
        };
        let mut install = recipient.command(f, project, "install");
        assert_eq!(
            output(install.args(["--receiver", &recipient.login]), true)["installed"],
            true
        );
        let enrolled = recipient.request(
            f,
            project,
            "follow",
            json!({"chapter":"a","recipient":digest(&recipient.token)}),
        );
        assert_eq!(enrolled["ok"], true);
        recipient
    }

    fn command(&self, f: &Fixture, project: &Path, action: &str) -> Command {
        let mut cmd = f.cli(project, "dispatch");
        cmd.args(["--followers", action])
            .env("AIV_FOLLOWERS_KEY", &self.key)
            .env_remove("AIV_DISPATCH_DATABASE_URL")
            .env_remove("AIV_DISPATCH_KEY")
            .env_remove("AIV_FOLLOWERS_DATABASE_URL");
        if matches!(action, "install" | "follow") {
            cmd.env_remove("AIV_DATABASE_URL")
                .env("AIV_ADMIN_DATABASE_URL", &f.admin_url);
        } else {
            cmd.env("AIV_FOLLOWERS_DATABASE_URL", &self.url);
        }
        cmd
    }

    fn request(&self, f: &Fixture, project: &Path, action: &str, body: Value) -> Value {
        let mut child = self
            .command(f, project, action)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{body}").unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "follower {action} failed");
        serde_json::from_slice(&out.stdout).unwrap()
    }

    pub(super) fn check(&self, f: &Fixture, project: &Path) {
        for inserted in [1, 0] {
            let delivery = output(&mut self.command(f, project, "deliver"), true);
            assert_eq!(delivery["inserted"], inserted);
            assert_eq!(delivery["sent"], 1);
            let receipt = self.request(
                f,
                project,
                "receipt",
                json!({"chapter":"a","token":self.token}),
            );
            assert_eq!(receipt["delivered"], true);
            assert_eq!(receipt["reviewed"], 1);
            assert_eq!(receipt["revision"], 2);
        }
    }
}

impl Drop for Recipient {
    fn drop(&mut self) {
        let cleanup = self.admin.batch_execute(&format!(
            "DROP SCHEMA IF EXISTS {} CASCADE; DROP ROLE {}",
            self.schema, self.login
        ));
        if !thread::panicking() {
            cleanup.unwrap();
        }
    }
}
