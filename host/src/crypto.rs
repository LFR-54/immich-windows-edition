//! Digests and files encrypted with a passphrase, using the cryptographic module of Windows.
//!
//! Encrypted file: header (mark, cost, salt, prefix), then AES-256-GCM blocks. The number of each block and the
//! mark of the last one go into its nonce: a moved or missing block and a truncated file are refused.

use crate::language::pick;
use crate::{former, secrets};
use std::ffi::c_void;
use std::io::{self, Read, Write};
use std::mem::size_of;
use windows::Win32::Security::Cryptography::*;

/// First name of the project: it stays, so that backups already exported can still be read.
const MAGIC: &[u8; 8] = b"IWEDITN\x01";
const ITERATIONS: u32 = 600_000;
const SALT: usize = 16;
const PREFIX: usize = 7;
const HEADER: usize = MAGIC.len() + 4 + SALT + PREFIX;
const TAG: usize = 16;
const CHUNK: usize = 1 << 20;

pub struct Sha256(BCRYPT_HASH_HANDLE);

impl Sha256 {
  pub fn new() -> io::Result<Self> {
    let mut hash = BCRYPT_HASH_HANDLE::default();
    // SAFETY: the handle is destroyed by Drop.
    unsafe { BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut hash, None, None, 0) }.ok()?;
    Ok(Self(hash))
  }

  pub fn update(&mut self, bytes: &[u8]) -> io::Result<()> {
    // SAFETY: the handle is valid for the lifetime of `self`.
    Ok(unsafe { BCryptHashData(self.0, bytes, 0) }.ok()?)
  }

  pub fn finish(self) -> io::Result<String> {
    let mut digest = [0; 32];
    // SAFETY: the buffer has the size of a SHA-256 digest.
    unsafe { BCryptFinishHash(self.0, &mut digest, 0) }.ok()?;
    Ok(secrets::hex(&digest))
  }
}

impl Drop for Sha256 {
  fn drop(&mut self) {
    // SAFETY: the handle was created by `new` and is released once.
    let _ = unsafe { BCryptDestroyHash(self.0) };
  }
}

/// Digest and size of everything left to read.
pub fn digest(mut source: impl Read) -> io::Result<(String, u64)> {
  let mut hash = Sha256::new()?;
  let mut buffer = vec![0; CHUNK];
  let mut size = 0;
  loop {
    let count = source.read(&mut buffer)?;
    if count == 0 {
      return Ok((hash.finish()?, size));
    }
    hash.update(&buffer[..count])?;
    size += count as u64;
  }
}

struct Key(BCRYPT_KEY_HANDLE);

impl Drop for Key {
  fn drop(&mut self) {
    // SAFETY: the handle was created by `derive` and is released once.
    let _ = unsafe { BCryptDestroyKey(self.0) };
  }
}

fn derive(passphrase: &str, salt: &[u8], iterations: u32) -> io::Result<Key> {
  let mut bytes = [0; 32];
  let mut key = BCRYPT_KEY_HANDLE::default();
  // SAFETY: every buffer is a live local and the key handle is owned by the result.
  unsafe {
    let hash = BCRYPT_HMAC_SHA256_ALG_HANDLE;
    BCryptDeriveKeyPBKDF2(hash, Some(passphrase.as_bytes()), Some(salt), u64::from(iterations), &mut bytes, 0).ok()?;
    let result = BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut key, None, &bytes, 0);
    bytes.fill(0);
    result.ok()?;
  }
  Ok(Key(key))
}

struct Sealer {
  key: Key,
  header: [u8; HEADER],
  counter: u32,
}

impl Sealer {
  fn new(passphrase: &str, header: [u8; HEADER]) -> io::Result<Self> {
    let (iterations, rest) = header[MAGIC.len()..].split_at(4);
    let iterations = u32::from_le_bytes(iterations.try_into().unwrap_or_default());
    if ![MAGIC, former::MAGIC].iter().any(|magic| header.starts_with(*magic)) || !(100_000..=10_000_000).contains(&iterations) {
      return Err(io::Error::other(pick(
        "ce fichier n'est pas une sauvegarde d'Immich Windows Edition",
        "this file is not an Immich Windows Edition backup",
      )));
    }
    Ok(Self { key: derive(passphrase, &rest[..SALT], iterations)?, header, counter: 0 })
  }

  /// Encrypts or decrypts a block. `tag` is written in one case, checked in the other.
  fn chunk(&mut self, input: &[u8], output: &mut Vec<u8>, tag: &mut [u8; TAG], last: bool, seal: bool) -> io::Result<()> {
    let mut nonce = [0; 12];
    nonce[..PREFIX].copy_from_slice(&self.header[HEADER - PREFIX..]);
    nonce[PREFIX..11].copy_from_slice(&self.counter.to_be_bytes());
    nonce[11] = u8::from(last);
    self.counter = self.counter.checked_add(1).ok_or_else(|| io::Error::other(pick(
      "fichier trop grand",
      "the file is too large",
    )))?;
    let mode = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
      cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
      dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
      pbNonce: nonce.as_mut_ptr(),
      cbNonce: nonce.len() as u32,
      pbAuthData: self.header.as_mut_ptr(),
      cbAuthData: HEADER as u32,
      pbTag: tag.as_mut_ptr(),
      cbTag: TAG as u32,
      ..Default::default()
    };
    let info: *const c_void = std::ptr::from_ref(&mode).cast();
    output.resize(input.len(), 0);
    let mut written = 0;
    // SAFETY: the mode information and all buffers outlive the call; GCM output has the size of its input.
    let status = unsafe {
      if seal {
        BCryptEncrypt(self.key.0, Some(input), Some(info), None, Some(output), &mut written, BCRYPT_FLAGS(0))
      } else {
        BCryptDecrypt(self.key.0, Some(input), Some(info), None, Some(output), &mut written, BCRYPT_FLAGS(0))
      }
    };
    status.ok().map_err(|_| io::Error::other(pick(
      "phrase secrète incorrecte ou fichier abîmé",
      "wrong passphrase or damaged file",
    )))
  }
}

/// Encrypted writing; nothing is valid until `finish` has put the last block in place.
pub struct Encrypt<W: Write> {
  sealer: Sealer,
  output: W,
  pending: Vec<u8>,
  sealed: Vec<u8>,
}

impl<W: Write> Encrypt<W> {
  pub fn new(passphrase: &str, mut output: W) -> io::Result<Self> {
    let mut header = [0; HEADER];
    header[..MAGIC.len()].copy_from_slice(MAGIC);
    header[MAGIC.len()..MAGIC.len() + 4].copy_from_slice(&ITERATIONS.to_le_bytes());
    secrets::fill(&mut header[MAGIC.len() + 4..])?;
    output.write_all(&header)?;
    Ok(Self { sealer: Sealer::new(passphrase, header)?, output, pending: Vec::with_capacity(CHUNK), sealed: Vec::new() })
  }

  fn seal(&mut self, last: bool) -> io::Result<()> {
    let mut tag = [0; TAG];
    self.sealer.chunk(&self.pending, &mut self.sealed, &mut tag, last, true)?;
    self.output.write_all(&self.sealed)?;
    self.output.write_all(&tag)?;
    self.pending.clear();
    Ok(())
  }

  pub fn finish(mut self) -> io::Result<W> {
    self.seal(true)?;
    self.output.flush()?;
    Ok(self.output)
  }
}

impl<W: Write> Write for Encrypt<W> {
  fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
    if self.pending.len() == CHUNK {
      self.seal(false)?;
    }
    let count = bytes.len().min(CHUNK - self.pending.len());
    self.pending.extend_from_slice(&bytes[..count]);
    Ok(count)
  }

  fn flush(&mut self) -> io::Result<()> {
    Ok(())
  }
}

/// Reading of an encrypted file: each block is checked before it is returned.
pub struct Decrypt<R: Read> {
  sealer: Sealer,
  input: R,
  /// Next encrypted block, read ahead to know whether the current one is the last.
  next: Vec<u8>,
  plain: Vec<u8>,
  position: usize,
  done: bool,
}

impl<R: Read> Decrypt<R> {
  pub fn new(passphrase: &str, mut input: R) -> io::Result<Self> {
    let mut header = [0; HEADER];
    input.read_exact(&mut header).map_err(|_| io::Error::other(pick(
      "ce fichier n'est pas une sauvegarde d'Immich Windows Edition",
      "this file is not an Immich Windows Edition backup",
    )))?;
    let sealer = Sealer::new(passphrase, header)?;
    let next = read_chunk(&mut input)?;
    Ok(Self { sealer, input, next, plain: Vec::new(), position: 0, done: false })
  }

  fn open(&mut self) -> io::Result<()> {
    let mut current = std::mem::replace(&mut self.next, read_chunk(&mut self.input)?);
    self.done = self.next.is_empty();
    let size = current.len().checked_sub(TAG).ok_or_else(|| io::Error::other(pick(
      "fichier tronqué",
      "truncated file",
    )))?;
    let mut tag: [u8; TAG] = current[size..].try_into().unwrap_or_default();
    current.truncate(size);
    self.position = 0;
    self.sealer.chunk(&current, &mut self.plain, &mut tag, self.done, false)
  }
}

impl<R: Read> Read for Decrypt<R> {
  fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
    while self.position == self.plain.len() {
      if self.done {
        return Ok(0);
      }
      self.open()?;
    }
    let count = buffer.len().min(self.plain.len() - self.position);
    buffer[..count].copy_from_slice(&self.plain[self.position..self.position + count]);
    self.position += count;
    Ok(count)
  }
}

fn read_chunk(input: &mut impl Read) -> io::Result<Vec<u8>> {
  let mut chunk = Vec::with_capacity(CHUNK + TAG);
  input.take((CHUNK + TAG) as u64).read_to_end(&mut chunk)?;
  Ok(chunk)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn seal(text: &[u8], passphrase: &str) -> Vec<u8> {
    let mut writer = Encrypt::new(passphrase, Vec::new()).unwrap();
    writer.write_all(text).unwrap();
    writer.finish().unwrap()
  }

  fn open(bytes: &[u8], passphrase: &str) -> io::Result<Vec<u8>> {
    let mut plain = Vec::new();
    Decrypt::new(passphrase, bytes)?.read_to_end(&mut plain)?;
    Ok(plain)
  }

  #[test]
  fn a_known_digest_is_found() {
    let (hash, size) = digest(&b"abc"[..]).unwrap();
    assert_eq!(hash, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(size, 3);
  }

  #[test]
  fn an_encrypted_file_comes_back_only_whole_and_with_its_passphrase() {
    for size in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, 2 * CHUNK] {
      let text: Vec<u8> = (0..size).map(|index| (index % 251) as u8).collect();
      let sealed = seal(&text, "phrase é");
      assert_eq!(open(&sealed, "phrase é").unwrap(), text, "taille {size}");
      if size != CHUNK + 1 {
        continue;
      }
      assert!(open(&sealed, "phrase e").is_err());
      // Final block removed, byte changed, blocks swapped, header changed, byte added.
      assert!(open(&sealed[..HEADER + CHUNK + TAG], "phrase é").is_err());
      for position in [HEADER - 1, HEADER, sealed.len() - 1] {
        let mut changed = sealed.clone();
        changed[position] ^= 1;
        assert!(open(&changed, "phrase é").is_err());
      }
      let longer = [sealed.as_slice(), b"x"].concat();
      assert!(open(&longer, "phrase é").is_err());
    }
    assert!(open(b"n'importe quoi", "x").is_err());
  }

  #[test]
  fn two_exports_never_look_alike() {
    assert_ne!(seal(b"identique", "a"), seal(b"identique", "a"));
  }
}
