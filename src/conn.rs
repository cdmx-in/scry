//! A connection to a server, plain or under TLS. TLS is rustls, in `../tls/src/lib.rs`. Its functions
//! carry no contract here, so a verdict takes it on trust that they are safe to call.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

// Rattle calls the TLS crate through `conn/tls.rt`, and names the socket by its number, as Rattle's
// sockets are not that crate's. With the feature "cargo", rustc compiles this file, and uses the crate itself.
#[cfg(not(feature = "cargo"))]
mod tls;
#[cfg(feature = "cargo")]
use scry_tls as tls;
#[cfg(feature = "cargo")]
use tls::open_socket as open;
use tls::{Tls, error, is_open, receive, send};

#[cfg(not(feature = "cargo"))]
fn open(socket: &TcpStream, host: &str, ca_file: &str, millis: u64) -> Tls {
    tls::open(std::os::fd::AsRawFd::as_raw_fd(socket), host, ca_file, millis)
}

pub struct Conn {
    socket: TcpStream,
    tls: Option<Tls>,
}

/// What one read gave.
pub enum Received {
    Bytes(usize),
    End,
    /// The connection closed without TLS saying so, and something may be missing.
    Abrupt,
}

fn millis(left: Duration) -> u64 {
    left.as_millis() as u64
}

impl Conn {
    /// Starts TLS on `socket` if `https`, checking the certificate against `host`.
    pub fn new(socket: TcpStream, https: bool, host: &str, ca_file: &str, left: Duration) -> Result<Conn, String> {
        let tls = if https {
            let tls = open(&socket, host, ca_file, millis(left));
            if !is_open(&tls) {
                return Err(format!("cannot connect securely: {}", error(&tls)));
            }
            Some(tls)
        } else {
            None
        };
        Ok(Conn { socket, tls })
    }

    pub fn send(&mut self, data: &[u8], left: Duration) -> Result<(), String> {
        if let Some(tls) = &mut self.tls {
            if !send(tls, data, millis(left)) {
                return Err(format!("cannot send: {}", error(tls)));
            }
            return Ok(());
        }
        self.socket.set_write_timeout(Some(left)).map_err(|e| e.to_string())?;
        self.socket.write_all(data).map_err(|e| format!("cannot send: {e}"))
    }

    pub fn receive(&mut self, into: &mut [u8], left: Duration) -> Result<Received, String> {
        if let Some(tls) = &mut self.tls {
            return match receive(tls, into, millis(left)) {
                0 => Ok(Received::End),
                -2 => Ok(Received::Abrupt),
                count if count > 0 => Ok(Received::Bytes(count as usize)),
                _ => Err(format!("cannot read: {}", error(tls))),
            };
        }
        self.socket.set_read_timeout(Some(left)).map_err(|e| e.to_string())?;
        match self.socket.read(into) {
            Ok(0) => Ok(Received::End),
            Ok(count) => Ok(Received::Bytes(count)),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                Err("the server is too slow".to_string())
            }
            Err(e) => Err(format!("cannot read: {e}")),
        }
    }
}
