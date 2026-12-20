//! Authenticate the Unix peer independently of filesystem permissions.
use std::os::unix::net::UnixStream;

pub(super) fn allowed(stream: &UnixStream, uid: libc::uid_t) -> bool {
    peer_uid(stream) == Some(uid)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn peer_uid(stream: &UnixStream) -> Option<libc::uid_t> {
    use std::os::fd::AsRawFd;
    #[cfg(target_os = "macos")]
    {
        let (mut uid, mut gid) = (0, 0);
        // SAFETY: the connected fd stays live and both output slots are writable.
        let result = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
        (result == 0).then_some(uid)
    }
    #[cfg(target_os = "linux")]
    {
        let mut cred = std::mem::MaybeUninit::<libc::ucred>::uninit();
        let size = size_of::<libc::ucred>() as libc::socklen_t;
        let mut len = size;
        // SAFETY: read the kernel's ucred only on a complete, successful call.
        unsafe {
            let result = libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                cred.as_mut_ptr().cast(),
                &mut len,
            );
            (result == 0 && len == size).then(|| cred.assume_init().uid)
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn peer_uid(_: &UnixStream) -> Option<libc::uid_t> {
    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::{fs::PermissionsExt, net::UnixListener, process::CommandExt},
        process::Command,
    };

    #[test]
    #[ignore = "requires an isolated root Linux container and a Unix socket"]
    fn reject_another_uid() {
        if let Some(path) = std::env::var_os("AIV_TEST_PEER_SOCKET") {
            UnixStream::connect(path).unwrap();
            return;
        }
        // Deliberately allow the filesystem connection. The peer check
        // must independently reject the same client under a different UID.
        let path = std::env::temp_dir().join(format!("aiv-peer-{}", std::process::id()));
        let listener = UnixListener::bind(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
        let same = UnixStream::connect(&path).unwrap();
        assert!(allowed(&listener.accept().unwrap().0, 0));
        drop(same);
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "reject_another_uid"])
            .env("AIV_TEST_PEER_SOCKET", &path)
            .gid(65534)
            .uid(65534)
            .status()
            .unwrap();
        assert!(status.success());
        listener.set_nonblocking(true).unwrap();
        let peer = listener.accept().unwrap().0;
        fs::remove_file(path).unwrap();
        assert_eq!(peer_uid(&peer), Some(65534));
        assert!(!allowed(&peer, 0));
    }
}
