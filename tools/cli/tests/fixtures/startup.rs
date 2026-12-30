//! Bound the wait for a service's first line, including when a compiler hangs.
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::{fd::OwnedFd, unix::process::CommandExt},
    process::{Child, ChildStderr, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

/// Keep pending starts under a guard so a failure in one twin also stops
/// the other services that started alongside it.
pub struct Starting {
    child: Option<Child>,
    diagnostic: Option<mpsc::Receiver<String>>,
}

pub fn spawn(command: &mut Command) -> Starting {
    let mut child = command
        .process_group(0)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Trace assertions read stderr through EOF, after shutdown. Drain the
    // original pipe immediately, including while the host is still starting,
    // and replay all bytes unchanged to those readers once the host exits.
    let diagnostic = child.stderr.take().map(|mut stderr| {
        let (reader, mut writer) = io::pipe().unwrap();
        child.stderr = Some(ChildStderr::from(OwnedFd::from(reader)));
        let (send, receive) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let mut trace = Vec::new();
            stderr.read_to_end(&mut trace).unwrap();
            // A failed startup can expose the diagnostic code alone.
            if let Some(code) = trace.split(|b| b.is_ascii_whitespace()).next()
                && code.len() == 4
                && code[0].is_ascii_uppercase()
                && code[1..].iter().all(u8::is_ascii_digit)
            {
                let _ = send.send(String::from_utf8_lossy(code).into_owned());
            }
            drop(send);
            let _ = writer.write_all(&trace);
        });
        receive
    });
    Starting {
        child: Some(child),
        diagnostic,
    }
}

impl Drop for Starting {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            // Only our dedicated process group, including any compiler.
            let _ = Command::new("kill")
                .args(["-9", &format!("-{}", child.id())])
                .stderr(Stdio::null())
                .status();
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Starting {
    #[track_caller]
    pub fn wait(self, prefix: &str) -> (Child, String) {
        self.wait_for(prefix, Duration::from_secs(90)).unwrap()
    }

    pub fn wait_for(mut self, prefix: &str, timeout: Duration) -> Result<(Child, String), String> {
        let stdout = self.child.as_mut().unwrap().stdout.take().unwrap();
        let (send, receive) = mpsc::sync_channel(1);
        thread::spawn(move || {
            let mut line = String::new();
            let _ = send.send(BufReader::new(stdout).read_line(&mut line).map(|_| line));
        });
        let line = receive
            .recv_timeout(timeout)
            .map_err(|_| "Service startup timed out")?
            .map_err(|_| "Cannot read service startup line")?;
        if !line.starts_with(prefix) || !line.ends_with('\n') {
            let mut error = String::from("Missing or unexpected service address");
            if let Some(diagnostic) = &self.diagnostic
                && let Ok(code) = diagnostic.recv_timeout(timeout.min(Duration::from_secs(2)))
            {
                error.push_str(&format!(" ({code})"));
            }
            return Err(error);
        }
        Ok((self.child.take().unwrap(), line))
    }
}
