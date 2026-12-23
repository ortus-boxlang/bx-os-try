//! A connection to one of QEMU's sockets: a Unix socket on Linux and macOS, loopback TCP on Windows. The core's LaunchPlan says which
//! (`{ kind: "unix", path }` or `{ kind: "tcp", host, port }`).
use anyhow::{anyhow, bail, Result};
use serde_json::Value;
use std::io::{BufRead, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// The longest line accepted from QEMU or the guest (the guest protocol's limit is 1 MiB).
pub const MAX_LINE: usize = 1 << 20;

/// One connected socket.
pub enum Link {
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixStream),
    Tcp(TcpStream),
}

impl Link {
    /// Connects to a socket of the plan.
    ///
    /// * `socket` - `{ kind: "unix", path }` or `{ kind: "tcp", host, port }`.
    pub fn connect(socket: &Value) -> Result<Link> {
        match socket["kind"].as_str() {
            #[cfg(unix)]
            Some("unix") => {
                let path = socket["path"].as_str().ok_or_else(|| anyhow!("socket has no path"))?;
                Ok(Link::Unix(std::os::unix::net::UnixStream::connect(path)?))
            }
            Some("tcp") => {
                let host = socket["host"].as_str().unwrap_or("127.0.0.1");
                let port = socket["port"].as_u64().ok_or_else(|| anyhow!("socket has no port"))?;
                let s = TcpStream::connect_timeout(&format!("{host}:{port}").parse()?, Duration::from_secs(2))?;
                s.set_nodelay(true)?;
                Ok(Link::Tcp(s))
            }
            other => bail!("unknown socket kind {other:?}"),
        }
    }

    /// A second handle to the same connection, for a reader and a writer on different threads.
    pub fn try_clone(&self) -> Result<Link> {
        Ok(match self {
            #[cfg(unix)]
            Link::Unix(s) => Link::Unix(s.try_clone()?),
            Link::Tcp(s) => Link::Tcp(s.try_clone()?),
        })
    }

    /// Closes both directions, which ends a reader blocked on the other handle.
    pub fn shutdown(&self) {
        match self {
            #[cfg(unix)]
            Link::Unix(s) => {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
            Link::Tcp(s) => {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
        }
    }

    /// Writes one JSON value as a line.
    ///
    /// * `value` - The message.
    pub fn send(&mut self, value: &Value) -> Result<()> {
        let mut text = serde_json::to_vec(value)?;
        text.push(b'\n');
        self.write_all(&text)?;
        self.flush()?;
        Ok(())
    }
}

impl Read for Link {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            #[cfg(unix)]
            Link::Unix(s) => s.read(buf),
            Link::Tcp(s) => s.read(buf),
        }
    }
}

impl Write for Link {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            #[cfg(unix)]
            Link::Unix(s) => s.write(buf),
            Link::Tcp(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            #[cfg(unix)]
            Link::Unix(s) => s.flush(),
            Link::Tcp(s) => s.flush(),
        }
    }
}

/// Reads one line of at most `max` bytes.
///
/// * `reader` - The buffered connection.
/// * `max` - The longest line accepted.
///
/// Returns `Ok(None)` at the end of the stream, and an error for a line that is too long or not UTF-8.
pub fn read_line<R: BufRead>(reader: &mut R, max: usize) -> Result<Option<String>> {
    let mut out = Vec::new();
    let n = reader.take(max as u64 + 1).read_until(b'\n', &mut out)?;
    if n == 0 {
        return Ok(None);
    }
    if out.last() != Some(&b'\n') && out.len() > max {
        bail!("line longer than {max} bytes");
    }
    while matches!(out.last(), Some(b'\n') | Some(b'\r')) {
        out.pop();
    }
    Ok(Some(String::from_utf8(out)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    #[test]
    fn lines_are_read_and_capped() {
        let mut r = BufReader::new(&b"one\r\ntwo\nthree"[..]);
        assert_eq!(read_line(&mut r, 10).unwrap().as_deref(), Some("one"));
        assert_eq!(read_line(&mut r, 10).unwrap().as_deref(), Some("two"));
        assert_eq!(read_line(&mut r, 10).unwrap().as_deref(), Some("three"));
        assert_eq!(read_line(&mut r, 10).unwrap(), None);
        let mut long = BufReader::new(&b"0123456789abc\n"[..]);
        assert!(read_line(&mut long, 10).is_err());
    }
}
