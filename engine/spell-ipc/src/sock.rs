//! `SOCK_SEQPACKET` Unix sockets. std has no seqpacket type, so this wraps libc.

use std::ffi::CString;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::{Path, PathBuf};

use crate::{Msg, MAX_MSG};

/// `$XDG_RUNTIME_DIR/elemental-spells`
pub fn runtime_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })));
    base.join("elemental-spells")
}

pub fn socket_path() -> PathBuf {
    std::env::var_os("SPELL_SOCKET")
        .map(PathBuf::from)
        .unwrap_or_else(|| runtime_dir().join("overlay.sock"))
}

fn cvt(r: libc::c_int) -> io::Result<libc::c_int> {
    if r < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(r)
    }
}

fn addr(path: &Path) -> io::Result<(libc::sockaddr_un, libc::socklen_t)> {
    let c = CString::new(path.as_os_str().as_encoded_bytes()).map_err(|_| io::ErrorKind::InvalidInput)?;
    let bytes = c.as_bytes_with_nul();
    let mut a: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    if bytes.len() > a.sun_path.len() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    a.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (d, s) in a.sun_path.iter_mut().zip(bytes) {
        *d = *s as libc::c_char;
    }
    Ok((a, std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t))
}

fn new_socket() -> io::Result<OwnedFd> {
    let fd = cvt(unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, 0) })?;
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

pub struct Listener {
    fd: OwnedFd,
    path: PathBuf,
}

impl Listener {
    /// Bind with mode 0600 inside a 0700 directory, replacing a stale socket.
    pub fn bind(path: &Path) -> io::Result<Listener> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
            let c = CString::new(dir.as_os_str().as_encoded_bytes()).unwrap();
            unsafe { libc::chmod(c.as_ptr(), 0o700) };
        }
        if Conn::connect(path).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AddrInUse, "another spell-daemon owns the socket"));
        }
        let _ = std::fs::remove_file(path);
        let fd = new_socket()?;
        let (a, len) = addr(path)?;
        let old = unsafe { libc::umask(0o177) };
        let r = unsafe { libc::bind(fd.as_raw_fd(), &a as *const _ as *const libc::sockaddr, len) };
        unsafe { libc::umask(old) };
        cvt(r)?;
        cvt(unsafe { libc::listen(fd.as_raw_fd(), 8) })?;
        Ok(Listener { fd, path: path.to_owned() })
    }

    pub fn accept(&self) -> io::Result<Conn> {
        let fd = cvt(unsafe { libc::accept4(self.fd.as_raw_fd(), std::ptr::null_mut(), std::ptr::null_mut(), libc::SOCK_CLOEXEC) })?;
        Ok(Conn {
            fd: unsafe { OwnedFd::from_raw_fd(fd) },
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub struct Conn {
    fd: OwnedFd,
}

impl Conn {
    pub fn connect(path: &Path) -> io::Result<Conn> {
        let fd = new_socket()?;
        let (a, len) = addr(path)?;
        cvt(unsafe { libc::connect(fd.as_raw_fd(), &a as *const _ as *const libc::sockaddr, len) })?;
        Ok(Conn { fd })
    }

    pub fn try_clone(&self) -> io::Result<Conn> {
        Ok(Conn { fd: self.fd.try_clone()? })
    }

    pub fn raw(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    /// Send one datagram. With `dontwait`, a full peer queue gives `WouldBlock`
    /// so one stalled client can never block the 1000 Hz path.
    pub fn send_bytes(&self, b: &[u8], dontwait: bool) -> io::Result<()> {
        let flags = libc::MSG_NOSIGNAL | if dontwait { libc::MSG_DONTWAIT } else { 0 };
        let r = unsafe { libc::send(self.fd.as_raw_fd(), b.as_ptr() as *const _, b.len(), flags) };
        if r < 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub fn send(&self, m: &Msg, seq: u32) -> io::Result<()> {
        self.send_bytes(&m.encode(seq), false)
    }

    /// Block for one datagram. `Ok(None)` means the peer closed.
    pub fn recv(&self) -> io::Result<Option<Msg>> {
        let mut buf = vec![0u8; MAX_MSG];
        loop {
            let r = unsafe { libc::recv(self.fd.as_raw_fd(), buf.as_mut_ptr() as *mut _, buf.len(), 0) };
            if r < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e);
            }
            if r == 0 {
                return Ok(None);
            }
            return match Msg::decode(&buf[..r as usize]) {
                Ok((_, m)) => Ok(Some(m)),
                Err(e) => Err(io::Error::new(io::ErrorKind::InvalidData, e)),
            };
        }
    }

    /// Give up on `recv` after this long (`WouldBlock`/`TimedOut` error).
    pub fn set_recv_timeout(&self, ms: u64) {
        let tv = libc::timeval {
            tv_sec: (ms / 1000) as _,
            tv_usec: ((ms % 1000) * 1000) as _,
        };
        unsafe {
            libc::setsockopt(
                self.fd.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_RCVTIMEO,
                &tv as *const _ as *const _,
                std::mem::size_of::<libc::timeval>() as libc::socklen_t,
            )
        };
    }
}
