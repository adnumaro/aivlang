//! The small server of a comparison. For a design it is the proxy of its browser, so whatever
//! the design asks for ends here. It gives the files of one design and fonts declared by the
//! page. For an equation it serves the page, `static/` and the generated stylesheet.
use crate::pages::Files;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

/// The address of a design. It ends on this machine and nobody looks it up.
pub const DESIGN: &str = "http://design.localhost";
/// What a page of a design may do. Nothing opens a window, a dialog or a download. Without the word
/// for forms its script would never hear that somebody sends one, and the last part keeps a form
/// that the script does not stop from taking the page away.
const SANDBOX: &str = "sandbox allow-scripts allow-same-origin allow-forms; form-action 'none'";
/// The files of the project's `static/`, for the fonts that a design could not load.
pub const PROJECT: &str = "/aiv-project/";
/// The runtime of the design tool, by the name that an artboard gives it.
pub const RUNTIME: &str = "support.js";

type Answer = dyn Fn(&str, &str) -> Option<(String, Vec<u8>)> + Send + Sync;

pub struct Server {
    pub port: u16,
    /// What nobody got, by its address.
    pub refused: Arc<Mutex<BTreeSet<String>>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

impl Server {
    /// `answer` gets the method and the target as the browser wrote them, and gives the header
    /// fields and the bytes of a file.
    fn start(
        answer: impl Fn(&str, &str) -> Option<(String, Vec<u8>)> + Send + Sync + 'static,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let refused: Arc<Mutex<BTreeSet<String>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let answer: Arc<Answer> = Arc::new(answer);
        let (list, over) = (refused.clone(), stop.clone());
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                if over.load(Ordering::Relaxed) {
                    break;
                }
                let (answer, list) = (answer.clone(), list.clone());
                thread::spawn(move || serve(stream, &*answer, &list));
            }
        });
        Ok(Self {
            port,
            refused,
            stop,
        })
    }

    /// The proxy of the browser that draws a design.
    pub fn design(
        folder: &Path,
        only: Option<&str>,
        project: PathBuf,
        fonts: Arc<Mutex<BTreeSet<String>>>,
    ) -> std::io::Result<Self> {
        let folder = folder.canonicalize()?;
        let only = only.map(str::to_owned);
        Self::start(move |method, target| {
            let path = target.strip_prefix(DESIGN).filter(|_| method == "GET")?;
            let path = path.split(['?', '#']).next().unwrap_or_default();
            let found = match path.strip_prefix(PROJECT) {
                Some(own) => {
                    if !fonts.lock().expect("the fonts").contains(own) {
                        return None;
                    }
                    within(&project, own)
                }
                // A design that is one file brings nothing of its neighbours along.
                None => within(&folder, path.trim_start_matches('/'))
                    .filter(|file| only.as_ref().is_none_or(|own| *file == folder.join(own))),
            };
            // An artboard in a folder of its own asks for the runtime beside it.
            let shared = || {
                if only.as_ref().is_some_and(|own| !own.ends_with(".dc.html")) {
                    return None;
                }
                path.ends_with(&format!("/{RUNTIME}"))
                    .then(|| within(&folder, RUNTIME))
            };
            let file = found.or_else(|| shared()?)?;
            let bytes = fs::read(&file).ok()?;
            let kind = kind(&file, &bytes);
            // Everything else that a page can start ends here again. A worker could outlive it.
            let head = format!(
                "Content-Type: {kind}\r\nContent-Security-Policy: worker-src 'none'; {SANDBOX}\r\n"
            );
            Some((head, bytes))
        })
    }

    /// Pages by their address under the policy that a host sends with a page, and the files.
    pub fn pages(
        pages: BTreeMap<String, String>,
        files: PathBuf,
        statics: Option<&Files>,
    ) -> std::io::Result<Self> {
        let sheets = statics.map(Files::checked_styles).unwrap_or_default();
        Self::start(move |method, target| {
            let path = target.split('?').next().unwrap_or_default();
            if method != "GET" {
                return None;
            }
            if let Some(page) = pages.get(path) {
                let head = "Content-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; style-src 'self'; font-src 'self'; img-src 'self'; form-action 'self'; base-uri 'none'\r\n";
                // The meta policy narrows image sources further. Never give the
                // comparison server access to an external site.
                let head = if page.contains("<meta http-equiv=\"Content-Security-Policy\" content=\"font-src data:; img-src data:") {
                    head.replace("font-src 'self'; img-src 'self'", "font-src data:; img-src 'self' data:")
                } else {
                    head.to_owned()
                };
                return Some((head, page.clone().into_bytes()));
            }
            if let Some(name) = path.strip_prefix('/').and_then(decoded)
                && let Some(css) = sheets.get(&name)
            {
                return Some((
                    "Content-Type: text/css; charset=utf-8\r\n".into(),
                    css.as_bytes().to_vec(),
                ));
            }
            let file = within(&files, path.trim_start_matches('/'))?;
            let bytes = fs::read(&file).ok()?;
            Some((format!("Content-Type: {}\r\n", kind(&file, &bytes)), bytes))
        })
    }

    pub fn refused(&self) -> BTreeSet<String> {
        self.refused.lock().expect("the list").clone()
    }
}

/// The addresses that somebody reads, and what they keep of each. A design can ask without an end.
pub const KEPT: usize = 1000;
pub fn keep(list: &mut BTreeSet<String>, address: &str) {
    if list.len() < KEPT {
        list.insert(address.chars().take(500).collect());
    }
}

fn decoded(address: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = address.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'%' => {
                let digits = [rest.next()?, rest.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
            }
            _ => byte,
        });
    }
    String::from_utf8(bytes).ok()
}

/// The file of this address, if it lies in the folder, also after its links are followed. A name
/// with a point at its start is nobody's design.
fn within(folder: &Path, address: &str) -> Option<PathBuf> {
    let file = decoded(address)?;
    let folder = folder.canonicalize().ok()?;
    let file = folder.join(file);
    let file = file.canonicalize().ok()?;
    let inner = file.strip_prefix(&folder).ok()?;
    let hidden = |part: &std::ffi::OsStr| part.as_encoded_bytes().starts_with(b".");
    (file.is_file() && !inner.iter().any(hidden)).then_some(file)
}

/// An upload of a design artifact has a number for a name, so its first bytes say what it is.
fn kind(file: &Path, bytes: &[u8]) -> &'static str {
    let end = file.extension().and_then(|end| end.to_str());
    match end.unwrap_or_default().to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") => "image/svg+xml",
        _ if bytes.starts_with(b"\x89PNG") => "image/png",
        _ if bytes.starts_with(b"\xff\xd8") => "image/jpeg",
        _ if bytes.starts_with(b"wOF2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn serve(stream: TcpStream, answer: &Answer, refused: &Mutex<BTreeSet<String>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(copy) = stream.try_clone() else { return };
    let mut input = BufReader::new(copy.take(1 << 20));
    let mut output = stream;
    let mut line = String::new();
    if input.read_line(&mut line).is_err() {
        return;
    }
    let mut words = line.split_whitespace();
    let (Some(method), Some(target)) = (words.next(), words.next()) else {
        return;
    };
    let mut field = String::new();
    while input.read_line(&mut field).is_ok_and(|size| size > 2) {
        field.clear();
    }
    let sent = match answer(method, target) {
        Some((head, bytes)) => {
            let head = format!(
                "HTTP/1.1 200 OK\r\n{head}X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            );
            output
                .write_all(head.as_bytes())
                .and_then(|()| output.write_all(&bytes))
        }
        None => {
            // Every browser asks for this one by itself.
            if !target.ends_with("/favicon.ico") {
                let target = match method {
                    "GET" => target.to_owned(),
                    _ => format!("{method} {target}"),
                };
                keep(&mut refused.lock().expect("the list"), &target);
            }
            output.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
        }
    };
    drop(sent);
}
