//! Bounded loopback transport. A compiled Aiv worker selects a declared public view.
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Stdio};
use std::{collections::BTreeSet, sync::mpsc, thread};

const MAX_LINE: u64 = 1 << 20;
const HEADER_LIMIT: u64 = 16 * 1024;
const DEADLINE: Duration = Duration::from_secs(8);

struct Worker(Child);
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Worker {
    fn start(path: &Path) -> Result<Self> {
        Ok(Self(
            beam_command("escript", &["AIV_TRACE"])
                .arg(path.canonicalize()?)
                .env("ERL_FLAGS", "+S 1:1 +A 1 +SDcpu 1 +SDio 1")
                .env("ERL_CRASH_DUMP", "/dev/null")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?,
        ))
    }

    fn decide(&mut self, req: &Value) -> Result<Value> {
        let mut line = serde_json::to_vec(req)?;
        line.push(b'\n');
        if line.len() as u64 > MAX_LINE {
            return Err("Request too large".into());
        }
        let mut input = self.0.stdin.take().ok_or("Worker closed")?;
        let mut output = self.0.stdout.take().ok_or("Worker closed")?;
        // Closing the child releases a blocked pipe in either direction.
        let (send, recv) = mpsc::channel();
        let result = thread::scope(|scope| -> Result<Value> {
            scope.spawn(|| {
                let mut exchange = || -> Result<Value> {
                    input.write_all(&line)?;
                    input.flush()?;
                    let mut frame = Vec::new();
                    let mut reader = BufReader::new((&mut output).take(MAX_LINE + 1));
                    reader.read_until(b'\n', &mut frame)?;
                    if frame.pop() != Some(b'\n') || !reader.buffer().is_empty() {
                        return Err("Invalid frame".into());
                    }
                    Ok(serde_json::from_slice(&frame)?)
                };
                let _ = send.send(exchange());
            });
            match recv.recv_timeout(DEADLINE) {
                Ok(value) => value,
                Err(_) => {
                    let _ = self.0.kill();
                    Err("Worker timeout".into())
                }
            }
        });
        self.0.stdin = Some(input);
        self.0.stdout = Some(output);
        result
    }
}

fn digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn accepts(kind: &str, v: &Value) -> bool {
    match kind {
        "String" => v.is_string(),
        "Digest" => v.as_str().is_some_and(digest),
        "Relative" => v.as_str().is_some_and(|s| {
            s.split(['/', '.']).all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            })
        }),
        "Bool" => v.is_boolean(),
        "Int" => v.is_i64(),
        "Natural" => v.as_i64().is_some_and(|i| i >= 0),
        "Positive" => v.as_i64().is_some_and(|i| i > 0),
        "Status" => v.as_i64().is_some_and(|i| (100..=599).contains(&i)),
        "Strings" => v.as_array().is_some_and(|a| a.iter().all(Value::is_string)),
        "Pairs" => v.as_array().is_some_and(|a| {
            a.iter()
                .all(|p| accepts("Strings", p) && p.as_array().is_some_and(|p| p.len() == 2))
        }),
        _ => false,
    }
}

fn decode(text: &str, query: bool) -> Result<String> {
    let mut bytes = Vec::new();
    let mut input = text.bytes();
    while let Some(b) = input.next() {
        let mut hex = || {
            input
                .next()
                .and_then(|b| (b as char).to_digit(16))
                .ok_or("Malformed URL escape")
        };
        let byte = match b {
            b'%' => ((hex()? << 4) | hex()?) as u8,
            b'+' if query => b' ',
            _ => b,
        };
        if byte == 0 {
            return Err("NUL in URL".into());
        }
        bytes.push(byte)
    }
    Ok(String::from_utf8(bytes)?)
}

fn negotiate(accept: &str, etag: &str) -> (Value, Value) {
    let mut qualities = std::collections::BTreeMap::new();
    for token in accept.to_ascii_lowercase().split(',') {
        let mut parts = token.split(';').map(str::trim);
        let token = parts.next().unwrap_or_default().trim_matches('"');
        if !matches!(token, "gzip" | "identity" | "*") {
            continue;
        }
        let mut quality = 1.0_f64;
        for param in parts {
            if let Some(q) = param.strip_prefix("q=") {
                quality = q.trim_matches('"').parse().unwrap_or(0.0);
            } else if !param.is_empty() {
                quality = f64::NAN
            }
        }
        if quality.is_finite() {
            qualities.insert(token.to_string(), quality);
        }
    }
    let mut ranks = qualities.values().copied().chain([0.]).collect::<Vec<_>>();
    ranks.sort_by(f64::total_cmp);
    ranks.dedup();
    let rank = |q| ranks.iter().position(|v| *v == q).unwrap_or_default() as i32;
    let mut codings = json!({});
    for (name, q) in qualities {
        codings[name] = json!(rank(q) - rank(0.))
    }
    let tags = etag
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.strip_prefix("W/").unwrap_or(s))
        .collect::<Vec<_>>();
    (codings, json!(tags))
}

impl Plans {
    pub fn check_adapters(&self, names: &[&str]) -> Result<()> {
        let mut expected = BTreeSet::new();
        for plan in self.routes["plans"]
            .as_object()
            .ok_or("Missing routes")?
            .values()
        {
            expected.insert(string(&plan[0])?);
        }
        if expected != names.iter().copied().collect() || names.len() != expected.len() {
            return Err("Unbound read adapter".into());
        }
        Ok(())
    }

    /// Reject undeclared fields and malformed worker responses before dispatch.
    pub fn resolve(&self, action: &Value) -> Result<&str> {
        let plan = &self.routes["plans"][string(&action["action"])?];
        let fields = plan[1].as_object().ok_or("Unknown action")?;
        if action.as_object().ok_or("Expected action object")?.len() != fields.len() + 1 {
            return Err("Unexpected field".into());
        }
        for (name, kind) in fields {
            if !accepts(string(kind)?, &action[name]) {
                return Err("Invalid action field".into());
            }
        }
        string(&plan[0])
    }

    pub fn normalize(
        &self,
        method: &str,
        target: &str,
        base: &str,
        encoding: &str,
        etag: &str,
    ) -> Result<Option<Value>> {
        let (raw_path, raw) = target.split_once('?').unwrap_or((target, ""));
        let mut path = decode(raw_path, false)?.trim_end_matches('/').to_string();
        let mount = string(&self.routes["mount"])?;
        if let Some((prefix, leaf)) = path.rsplit_once('/')
            && let Some(alias) = self.routes["aliases"].get(prefix)
            && let Some((key, ext)) = leaf.split_once('.')
            && digest(key)
            && ext == alias[0]
        {
            path = format!("{}/{leaf}", string(&alias[1])?);
        }
        let Some(local) = path.strip_prefix(mount).and_then(|s| {
            if s.is_empty() {
                Some("")
            } else {
                s.strip_prefix('/')
            }
        }) else {
            return Ok(None);
        };
        let mut query = json!({});
        for (i, pair) in raw.split('&').enumerate() {
            if i >= 1000 {
                return Err("Too many parameters".into());
            }
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = decode(key, true)?;
            let (key, array) = key
                .split_once('[')
                .map_or((key.as_str(), false), |(k, _)| (k, true));
            let key = key.trim().replace([' ', '.'], "_");
            if key.is_empty() {
                continue;
            }
            let value = json!(decode(value, true)?.trim());
            if array {
                if !query[&key].is_array() {
                    query[&key] = json!([])
                }
                query[&key].as_array_mut().unwrap().push(value);
            } else {
                query[key] = value
            }
        }
        let parts = if local.is_empty() {
            vec![]
        } else {
            local.split('/').collect::<Vec<_>>()
        };
        let (codings, validators) = negotiate(encoding, etag);
        Ok(Some(
            json!({"path":local,"parts":parts,"raw_query":raw,"query":query,"method":method,
            "base":base,"mount":mount,"accept_encoding":encoding,"etag":etag,"gzip":encoding.to_ascii_lowercase().contains("gzip"),
            "codings":codings,"validators":validators}),
        ))
    }

    pub fn serve(&self, worker: &Path, port: u16, workers: u8) -> Result<()> {
        self.check_adapters(&["public"])?;
        if self.routes["public"]
            .as_object()
            .is_none_or(|o| o.is_empty())
            || !(1..=64).contains(&workers)
        {
            return Err("Public views and 1 to 64 workers required".into());
        }
        let name = string(&self.routes["schema"])?;
        let url =
            std::env::var("AIV_DATABASE_URL").map_err(|_| "Set AIV_DATABASE_URL for PostgreSQL")?;
        let mut config = url
            .parse::<postgres::Config>()
            .map_err(|_| "Invalid AIV_DATABASE_URL")?;
        // This local runtime does not negotiate TLS. Refuse remote hosts before connecting.
        let local = |host: &postgres::config::Host| match host {
            postgres::config::Host::Tcp(addr) => {
                addr == "localhost"
                    || addr
                        .parse::<std::net::IpAddr>()
                        .is_ok_and(|ip| ip.is_loopback())
            }
            #[cfg(unix)]
            postgres::config::Host::Unix(path) => path.is_absolute(),
        };
        if !config.get_hosts().iter().all(local)
            || !config.get_hostaddrs().iter().all(|ip| ip.is_loopback())
        {
            return Err("Local PostgreSQL required for AIV_DATABASE_URL".into());
        }
        config.connect_timeout(DEADLINE);
        let mut db = config
            .connect(NoTls)
            .map_err(|_| "Cannot connect to PostgreSQL")?;
        self.initialize(&mut db, name)?;
        drop(db);
        let schema = namespace(name)?;
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let base = format!("http://{}", listener.local_addr()?);
        writeln!(std::io::stdout(), "{base}")?;
        std::io::stdout().flush()?;
        let server = Host {
            plans: self,
            config: &config,
            schema: &schema,
            worker,
            base: &base,
        };
        thread::scope(|scope| {
            for _ in 1..workers {
                scope.spawn(|| server.run(&listener, DEADLINE));
            }
            server.run(&listener, DEADLINE)
        })
    }
}

/// The head of one request. It has until one moment, however often a client
/// sends another byte.
struct Head<'a>(&'a TcpStream, Instant);

impl Read for Head<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
        let left = self.1.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.0.set_read_timeout(Some(left))?;
        self.0.read(bytes)
    }
}

struct Host<'a> {
    plans: &'a Plans,
    config: &'a postgres::Config,
    schema: &'a str,
    worker: &'a Path,
    base: &'a str,
}

impl Host<'_> {
    /// One failed connection ends nothing but itself.
    fn run(&self, listener: &TcpListener, header_timeout: Duration) -> Result<()> {
        let mut vm = None;
        let mut db = None;
        for socket in listener.incoming() {
            let until = Instant::now() + header_timeout;
            let Ok(mut socket) = socket else {
                // Without file descriptors every accept fails at once.
                thread::sleep(Duration::from_millis(10));
                continue;
            };
            if socket.set_write_timeout(Some(DEADLINE)).is_err() {
                continue;
            }
            let mut head = false;
            let response = self.handle(Head(&socket, until), &mut vm, &mut db, &mut head);
            let (status, body) = response.unwrap_or_else(|_| {
                (
                    "503 Service Unavailable",
                    r#"{"error":"unavailable"}"#.into(),
                )
            });
            let allow = if status.starts_with("405") || status.starts_with("204") {
                "Allow: GET, HEAD\r\n"
            } else {
                ""
            };
            let length = body.len();
            let body = if head { "" } else { &body };
            let _ = write!(
                socket,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nConnection: close\r\n{allow}Content-Length: {length}\r\n\r\n{body}"
            );
        }
        Ok(())
    }

    fn handle(
        &self,
        request: Head,
        vm: &mut Option<Worker>,
        db: &mut Option<Client>,
        head: &mut bool,
    ) -> Result<(&'static str, String)> {
        let bad = || Ok(("400 Bad Request", r#"{"error":"invalid"}"#.into()));
        let mut reader = BufReader::new(request.take(HEADER_LIMIT));
        let mut first = String::new();
        if reader.read_line(&mut first).is_err() {
            return bad();
        }
        let parts = first.split_ascii_whitespace().collect::<Vec<_>>();
        let [method, target, "HTTP/1.0" | "HTTP/1.1"] = parts[..] else {
            return bad();
        };
        *head = method == "HEAD";
        let mut encoding = String::new();
        let mut etag = String::new();
        let mut host = None;
        let mut duplicate_host = false;
        loop {
            let mut line = String::new();
            if !reader.read_line(&mut line).is_ok_and(|n| n > 0) {
                return bad();
            }
            if line == "\r\n" {
                break;
            }
            let Some((k, v)) = line.split_once(':') else {
                return bad();
            };
            match k.to_ascii_lowercase().as_str() {
                "accept-encoding" => encoding = v.trim().into(),
                "if-none-match" => etag = v.trim().into(),
                // Finish reading the bounded header block before replying. Closing
                // with its last bytes unread can reset the connection on Linux.
                "host" if host.is_some() => duplicate_host = true,
                "host" => host = Some(v.trim().to_owned()),
                _ => (),
            }
        }
        // Another name can lead a browser here from a page of somebody else.
        if duplicate_host || host.as_deref() != self.base.strip_prefix("http://") {
            return bad();
        }
        let missing = || Ok(("404 Not Found", r#"{"error":"missing"}"#.into()));
        let request = match self
            .plans
            .normalize(method, target, self.base, &encoding, &etag)
        {
            Err(_) => return bad(),
            Ok(None) => return missing(),
            Ok(Some(req)) => req,
        };
        if vm.is_none() {
            *vm = Some(Worker::start(self.worker)?);
        }
        let reply = match vm.as_mut().unwrap().decide(&request) {
            Ok(reply) => reply,
            Err(error) => {
                *vm = None;
                return Err(error);
            }
        };
        if self.plans.resolve(&reply)? != "public" {
            return Err("Missing adapter".into());
        }
        let action = string(&reply["action"])?;
        if action == "missing" {
            return missing();
        }
        if method == "OPTIONS" {
            return Ok(("204 No Content", String::new()));
        }
        if !matches!(method, "GET" | "HEAD") {
            return Ok(("405 Method Not Allowed", r#"{"error":"method"}"#.into()));
        }
        let endpoint = &self.plans.routes["public"][action];
        let limit = endpoint["limit"]
            .as_u64()
            .filter(|n| (1..=1000).contains(n))
            .ok_or("Missing bound")?;
        if db.as_ref().is_none_or(Client::is_closed) {
            let mut connection = self
                .config
                .connect(NoTls)
                .map_err(|_| "PostgreSQL unavailable")?;
            connection.batch_execute(&format!("SET search_path TO \"{}\", pg_temp; SET statement_timeout='5s'; SET default_transaction_read_only=on",self.schema))?;
            *db = Some(connection);
        }
        let mut tx = db
            .as_mut()
            .unwrap()
            .build_transaction()
            .read_only(true)
            .isolation_level(postgres::IsolationLevel::RepeatableRead)
            .start()?;
        let result = self.plans.query(
            &mut tx,
            string(&endpoint["view"])?,
            Query {
                limit: Some(limit),
                ..Default::default()
            },
        )?;
        tx.commit()?;
        Ok(("200 OK", result.json))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A listener with one worker. A path outside its mount needs neither the
    /// program nor a database.
    fn listen() -> String {
        listen_with_timeout(DEADLINE)
    }

    fn listen_with_timeout(header_timeout: Duration) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let address = base[7..].to_owned();
        thread::spawn(move || {
            let plans = Plans {
                entity_projection: false,
                schema: String::new(),
                contract_digest: String::new(),
                tables: vec![],
                reads: Value::Null,
                routes: json!({"mount":"/api","aliases":{},"plans":{}}),
                maps: Value::Null,
                documents: Value::Null,
                refresh: Value::Null,
            };
            let host = Host {
                plans: &plans,
                config: &postgres::Config::new(),
                schema: "none",
                worker: Path::new("none"),
                base: &base,
            };
            let _ = host.run(&listener, header_timeout);
        });
        address
    }

    fn get(address: &str, headers: &str) -> String {
        let mut socket = TcpStream::connect(address).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        write!(socket, "GET /other HTTP/1.1\r\n{headers}\r\n").unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).unwrap();
        reply.split(' ').nth(1).unwrap().to_owned()
    }

    #[test]
    fn a_request_names_the_address_that_the_listener_printed() {
        let address = listen();
        let host = format!("Host: {address}\r\n");
        assert_eq!(get(&address, &host), "404");
        for other in [
            String::new(),
            "Host: rebound.example.test\r\n".into(),
            host.replace("127.0.0.1", "localhost"),
            format!("{host}{host}"),
        ] {
            assert_eq!(get(&address, &other), "400", "{other}");
        }
    }

    #[test]
    fn a_duplicate_host_in_a_split_request_gets_a_complete_bad_request() {
        let address = listen();
        let mut socket = TcpStream::connect(&address).unwrap();
        let host = format!("Host: {address}\r\n");
        write!(socket, "GET /other HTTP/1.1\r\n{host}{host}").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        // The last header and the blank line have not arrived yet.
        let result = socket.peek(&mut [0]);
        assert!(
            matches!(result, Err(ref e) if matches!(
                e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            )),
            "{result:?}"
        );
        socket.write_all(b"Accept: */*\r\n\r\n").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).unwrap();
        assert!(reply.starts_with("HTTP/1.1 400 Bad Request\r\n"), "{reply}");
        assert!(reply.ends_with(r#"{"error":"invalid"}"#), "{reply}");
    }

    /// A client that sends a byte now and then has as long as any other.
    #[test]
    fn slow_bytes_do_not_extend_the_time_of_a_request() {
        let timeout = Duration::from_millis(500);
        let address = listen_with_timeout(timeout);
        let start = Instant::now();
        let mut slow = TcpStream::connect(&address).unwrap();
        slow.write_all(b"GET /").unwrap();
        let writer = thread::spawn(move || {
            let mut sent = 0;
            while start.elapsed() < Duration::from_secs(5) && slow.write_all(b"x").is_ok() {
                sent += 1;
                thread::sleep(Duration::from_millis(25));
            }
            sent
        });
        // The only worker is free again after the deadline of the slow client.
        let host = format!("Host: {address}\r\n");
        assert_eq!(get(&address, &host), "404");
        let elapsed = start.elapsed();
        assert!(
            (timeout..timeout + Duration::from_secs(2)).contains(&elapsed),
            "{elapsed:?}"
        );
        assert!(
            writer.join().unwrap() >= 2,
            "the slow client must keep sending"
        );
    }

    /// On macOS a socket that its client reset takes no options any more.
    #[cfg(unix)]
    #[test]
    fn a_reset_connection_does_not_end_the_worker() {
        use std::os::fd::AsRawFd;
        let address = listen();
        // Keep the worker busy, so that the resets come before the accepts.
        let busy = TcpStream::connect(&address).unwrap();
        thread::sleep(Duration::from_millis(100));
        for _ in 0..4 {
            let socket = TcpStream::connect(&address).unwrap();
            let now = libc::linger {
                l_onoff: 1,
                l_linger: 0,
            };
            // SAFETY: the pointer and the length describe one live linger value.
            let done = unsafe {
                libc::setsockopt(
                    socket.as_raw_fd(),
                    libc::SOL_SOCKET,
                    libc::SO_LINGER,
                    (&raw const now).cast(),
                    size_of::<libc::linger>() as libc::socklen_t,
                )
            };
            assert_eq!(done, 0);
        }
        drop(busy);
        assert_eq!(get(&address, &format!("Host: {address}\r\n")), "404");
    }
}
