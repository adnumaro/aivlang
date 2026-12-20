//! An approval is valid only on its live connection and for one fresh
//! challenge. PostgreSQL proves the responder holds the issuer login on
//! the same primary as the publication, independently of the socket name.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    os::unix::{
        fs::{MetadataExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

// Bound the entire read, including a peer that sends one byte at a time.
fn receive(stream: &mut UnixStream, mut buf: &mut [u8]) -> Result<(), ()> {
    let start = Instant::now();
    while !buf.is_empty() {
        let left = Duration::from_secs(2)
            .checked_sub(start.elapsed())
            .ok_or(())?;
        stream.set_read_timeout(Some(left)).map_err(|_| ())?;
        let n = stream.read(buf).map_err(|_| ())?;
        if n == 0 {
            return Err(());
        }
        buf = &mut buf[n..];
    }
    Ok(())
}

fn authorize(mut stream: UnixStream, ns: &str) -> Result<(), ()> {
    stream
        .set_write_timeout(Some(Duration::from_millis(250)))
        .map_err(|_| ())?;
    let mut db = super::connect(ns)?;
    let query = format!(
        "SELECT pg_backend_pid(), pg_try_advisory_xact_lock($3::bigint)
         FROM ONLY aiv_issuer_{ns}.authority
         WHERE singleton AND issuer=CURRENT_USER::text AND serial=$1 AND digest=$2
           AND digest<>'' AND NOT pg_is_in_recovery()"
    );
    // Admission and final confirmation use the same stream but different
    // nonces and fresh database transactions. A reconnect cannot finish one.
    for _ in 0..2 {
        let mut request = [0; 88];
        receive(&mut stream, &mut request)?;
        let serial = i64::from_be_bytes(request[..8].try_into().unwrap());
        let digest = std::str::from_utf8(&request[24..]).map_err(|_| ())?;
        let proof = Sha256::new()
            .chain_update(b"aiv/issuer/1\0")
            .chain_update(ns)
            .chain_update(request)
            .finalize();
        let key = i64::from_be_bytes(proof[..8].try_into().unwrap());
        let mut tx = db.transaction().map_err(|_| ())?;
        tx.batch_execute("SET LOCAL transaction_timeout='1s'; SET LOCAL statement_timeout='250ms'")
            .map_err(|_| ())?;
        let row = tx
            .query_one(&query, &[&serial, &digest, &key])
            .map_err(|_| ())?;
        if !row.get::<_, bool>(1) {
            return Err(());
        }
        stream
            .write_all(&row.get::<_, i32>(0).to_be_bytes())
            .map_err(|_| ())?;
        let mut ack = [0];
        receive(&mut stream, &mut ack)?;
        if ack != [1] {
            return Err(());
        }
        tx.commit().map_err(|_| ())?;
        stream.write_all(&[1]).map_err(|_| ())?;
    }
    Ok(())
}

pub(super) fn serve(ns: &str, path: &Path) -> Result<(), ()> {
    let dir = fs::symlink_metadata(path.parent().ok_or(())?).map_err(|_| ())?;
    // SAFETY: geteuid has no preconditions or failure return.
    let uid = unsafe { libc::geteuid() };
    if !path.is_absolute() || !dir.is_dir() || dir.uid() != uid || dir.mode() & 0o7777 != 0o700 {
        return Err(());
    }
    // Never unlink an existing endpoint, even if it looks stale.
    let listener = UnixListener::bind(path).map_err(|_| ())?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|_| ())?;
    println!("ready");
    let workers = Arc::new(ns.to_owned());
    for incoming in listener.incoming() {
        let stream = incoming.map_err(|_| ())?;
        if !super::peer::allowed(&stream, uid) || Arc::strong_count(&workers) > 8 {
            continue;
        }
        let namespace = workers.clone();
        std::thread::spawn(move || {
            let _ = authorize(stream, &namespace);
        });
    }
    Err(())
}
