//! Requête HTTP minimale vers un service de cette machine.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub fn get(port: u16, path: &str, timeout: Duration) -> io::Result<(u16, String)> {
  let mut stream = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), timeout)?;
  stream.set_read_timeout(Some(timeout))?;
  stream.set_write_timeout(Some(timeout))?;
  write!(stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")?;
  let mut bytes = Vec::new();
  stream.take(1 << 20).read_to_end(&mut bytes)?;
  let text = String::from_utf8_lossy(&bytes);
  let (head, body) = text.split_once("\r\n\r\n").ok_or(io::ErrorKind::InvalidData)?;
  let code = head.split(' ').nth(1).and_then(|code| code.parse().ok()).ok_or(io::ErrorKind::InvalidData)?;
  Ok((code, body.to_owned()))
}