#![cfg(feature = "server")]
//! All test writes run in disposable schemas on the explicitly configured test server.
use postgres::{Client, NoTls};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Database {
    pub name: String,
    pub url: String,
}

impl Database {
    pub fn fresh() -> Self {
        let url = std::env::var("AIV_TEST_DATABASE_URL")
            .expect("Set AIV_TEST_DATABASE_URL to a disposable PostgreSQL database");
        let name = format!(
            "test_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let mut db = Client::connect(&url, NoTls).expect("Cannot connect to test PostgreSQL");
        assert!(
            db.query_one(
                "SELECT to_regnamespace($1) IS NULL",
                &[&format!("aiv_{}", name)]
            )
            .unwrap()
            .get::<_, bool>(0)
        );
        Self { name, url }
    }

    pub fn connect(&self) -> Client {
        let mut db = Client::connect(&self.url, NoTls).expect("Cannot connect to test PostgreSQL");
        db.batch_execute(&format!("SET search_path TO aiv_{}, pg_temp", self.name))
            .unwrap();
        db
    }
}

impl Drop for Database {
    fn drop(&mut self) {
        if let Ok(mut db) = Client::connect(&self.url, NoTls) {
            let _ = db.batch_execute(&format!("DROP SCHEMA IF EXISTS aiv_{} CASCADE", self.name));
        }
    }
}
