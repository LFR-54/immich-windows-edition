//! Journaux de chaque service : taille bornée, secrets masqués.

use crate::language::{Language, pick};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetLocalTime;

const MAX_BYTES: u64 = 5 << 20;
const KEEP: usize = 3;
const MAX_LINE: usize = 64 << 10;

pub struct Log {
  path: PathBuf,
  state: Mutex<Option<(File, u64)>>,
}

impl Log {
  pub fn new(folder: &Path, name: &str) -> Self {
    Self { path: folder.join(format!("{name}.log")), state: Mutex::new(None) }
  }

  pub fn write(&self, line: &str) {
    let mut state = self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if state.as_ref().is_some_and(|(_, size)| *size >= MAX_BYTES) {
      *state = None;
      for index in (1..KEEP).rev() {
        let _ = fs::rename(self.old(index), self.old(index + 1));
      }
      let _ = fs::rename(&self.path, self.old(1));
    }
    if state.is_none() {
      let opened = OpenOptions::new().create(true).append(true).open(&self.path);
      *state = opened.ok().map(|file| {
        let size = file.metadata().map_or(0, |metadata| metadata.len());
        (file, size)
      });
    }
    if let Some((file, size)) = state.as_mut() {
      let text = format!("{}\r\n", redact(line));
      if file.write_all(text.as_bytes()).is_ok() {
        *size += text.len() as u64;
      }
    }
  }

  /// Ligne horodatée, pour les messages de l'hôte lui-même.
  pub fn note(&self, line: &str) {
    self.write(&format!("{} {line}", timestamp()));
  }

  fn old(&self, index: usize) -> PathBuf {
    self.path.with_extension(format!("{index}.log"))
  }
}

/// Reprend sous le nom `to` un journal écrit sous un autre, avec ses anciennes parties. Sans effet la fois suivante.
pub fn carry(folder: &Path, from: &str, to: &str) {
  for end in std::iter::once("log".to_owned()).chain((1..=KEEP).map(|index| format!("{index}.log"))) {
    let kept = folder.join(format!("{to}.{end}"));
    if !kept.exists() {
      let _ = fs::rename(folder.join(format!("{from}.{end}")), kept);
    }
  }
}

/// Dernières lignes d'un journal, sans le charger en entier.
pub fn tail(folder: &Path, name: &str, lines: usize) -> io::Result<Vec<String>> {
  let mut file = File::open(folder.join(format!("{name}.log")))?;
  let size = file.metadata()?.len();
  let start = size.saturating_sub((lines as u64 * 400).min(1 << 20));
  file.seek(SeekFrom::Start(start))?;
  let mut bytes = Vec::new();
  file.read_to_end(&mut bytes)?;
  let text = String::from_utf8_lossy(&bytes);
  let mut all: Vec<String> = text.lines().skip(usize::from(start > 0)).map(str::to_owned).collect();
  Ok(all.split_off(all.len().saturating_sub(lines)))
}

/// Lit un flux ligne par ligne, sans couleurs ni ligne démesurée, jusqu'à sa fermeture.
pub fn each_line(stream: File, mut handle: impl FnMut(&str)) {
  let mut reader = BufReader::new(stream);
  let mut bytes = Vec::new();
  loop {
    bytes.clear();
    match (&mut reader).take(MAX_LINE as u64).read_until(b'\n', &mut bytes) {
      Ok(0) | Err(_) => return,
      Ok(_) => {}
    }
    let text = String::from_utf8_lossy(&bytes);
    let line = without_colors(text.trim_end());
    if !line.is_empty() {
      handle(&line);
    }
  }
}

fn without_colors(line: &str) -> String {
  if !line.contains('\u{1b}') {
    return line.to_owned();
  }
  let mut plain = String::with_capacity(line.len());
  let mut characters = line.chars();
  while let Some(character) = characters.next() {
    if character != '\u{1b}' {
      plain.push(character);
      continue;
    }
    if characters.next() == Some('[') {
      let _ = characters.find(|next| next.is_ascii_alphabetic());
    }
  }
  plain
}

/// Masque ce qui ouvre un accès : jeton, mot de passe, code de connexion.
pub fn redact(line: &str) -> String {
  const MARKS: [&str; 8] = ["token", "secret", "password", "bearer", "basic", "code", "state", "signature"];
  // Même longueur que l'original : une position trouvée dans l'une vaut dans l'autre.
  let lower = line.to_ascii_lowercase();
  let found = MARKS.iter().flat_map(|mark| lower.match_indices(mark));
  let mut secrets: Vec<Range<usize>> = found.filter_map(|(at, mark)| secret(line, at + mark.len(), mark)).collect();
  secrets.sort_by_key(|secret| secret.start);
  let (mut clean, mut end) = (String::with_capacity(line.len()), 0);
  for secret in secrets {
    if secret.start >= end {
      clean += &line[end..secret.start];
      clean += pick("[masqué]", "[hidden]");
    }
    end = end.max(secret.end);
  }
  clean + &line[end..]
}

/// Valeur annoncée par un mot comme `token`, si elle a l'air d'un secret et non d'une suite de phrase.
fn secret(line: &str, after: usize, mark: &str) -> Option<Range<usize>> {
  let span = |from: usize, accepted: fn(char) -> bool| {
    from + line[from..].find(|next: char| !accepted(next)).unwrap_or(line.len() - from)
  };
  let start = span(after, |next| "\"'\\ =:".contains(next));
  let end = span(start, |next| next.is_ascii_alphanumeric() || "._-%+/=~".contains(next));
  let (between, value) = (&line[after..start], &line[start..end]);
  let least = match mark {
    "bearer" | "basic" => 16,
    // `code: 'ERR_HTTP_HEADERS_SENT'` explique une panne ; un vrai code mêle minuscules et chiffres.
    "code" | "state" | "signature" => {
      let mixed = value.bytes().any(|byte| byte.is_ascii_lowercase()) && value.bytes().any(|byte| byte.is_ascii_digit());
      if mixed { 16 } else { usize::MAX }
    }
    _ if between.contains(['=', '"', '\'']) => 1,
    // « token expired » : après un simple espace, seule la longueur trahit un secret.
    _ => 24,
  };
  (!between.is_empty() && value.len() >= least).then_some(start..end)
}

pub fn now() -> SYSTEMTIME {
  // SAFETY: the function has no precondition.
  unsafe { GetLocalTime() }
}

pub fn timestamp() -> String {
  let time = now();
  format!(
    "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
    time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond
  )
}

/// Place en gigaoctets, comme la montre Windows : `4,8 Go`.
pub fn gigabytes(megabytes: u64) -> String {
  let text = format!("{:.1}", megabytes as f64 / 1024.0);
  say!("{} Go", "{} GB", if crate::language::current() == Language::Fr { text.replace('.', ",") } else { text })
}

/// Vrai si `text` a la forme de `model`, où un zéro vaut n'importe quel chiffre.
pub fn has_shape(text: &str, model: &[u8]) -> bool {
  text.len() == model.len() && text.bytes().zip(model).all(|(byte, model)| if *model == b'0' { byte.is_ascii_digit() } else { byte == *model })
}

/// Minutes écoulées depuis une date fixe pour un horodatage `AAAA-MM-JJ HH:MM:SS`, afin de comparer deux dates. Rien pour une
/// date qui n'existe pas, ou écrite autrement : son ordre alphabétique ne serait pas celui du temps.
pub fn minutes(timestamp: &str) -> Option<i64> {
  if !has_shape(timestamp, b"0000-00-00 00:00:00") {
    return None;
  }
  let number = |range: std::ops::Range<usize>| timestamp.get(range)?.parse::<i64>().ok();
  let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
  let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
  let leap = year % 4 == 0 && year % 100 != 0 || year % 400 == 0;
  let length = match month {
    2 => 28 + i64::from(leap),
    4 | 6 | 9 | 11 => 30,
    _ => 31,
  };
  if !(1..=12).contains(&month) || !(1..=length).contains(&day) || hour > 23 || minute > 59 || second > 59 {
    return None;
  }
  // Année commençant en mars : le jour bissextile tombe à la fin.
  let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
  let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day;
  Some(days * 1440 + hour * 60 + minute)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn tokens_never_reach_the_disk() {
    let line = "open http://127.0.0.1:2283/maintenance?token=eyJhbGci.abc-_D== now";
    assert_eq!(redact(line), "open http://127.0.0.1:2283/maintenance?token=[masqué] now");
    assert_eq!(redact("rien à cacher"), "rien à cacher");
    assert_eq!(redact("token=a token=b"), "token=[masqué] token=[masqué]");
  }

  #[test]
  fn an_access_never_reaches_the_disk_in_any_form() {
    let config = r#"été {"client_secret":"GOCSPX-a_1","token":"{\"access_token\":\"ya29.a0-B_c\",\"token_type\":\"Bearer\"}"}"#;
    let hidden = r#"été {"client_secret":"[masqué]","token":"{\"access_token\":\"[masqué]\",\"token_type\":\"Bearer\"}"}"#;
    assert_eq!(redact(config), hidden);
    let back = "GET /?state=aB3-dE5_gH7jK9lM&code=4/0AeaYSHBx-1234567890 HTTP/1.1";
    assert_eq!(redact(back), "GET /?state=[masqué]&code=[masqué] HTTP/1.1");
    assert_eq!(redact("Authorization: Bearer abcdefghijklmnopqrstuvwxyz"), "Authorization: Bearer [masqué]");
    assert_eq!(redact("Password: 'x' puis Basic dml0cmluZTphYmM="), "Password: '[masqué]' puis Basic [masqué]");
    // Ce qui explique une panne reste lisible.
    for useful in [
      "couldn't fetch token: invalid_grant: maybe token expired? - try refreshing",
      "code: 'ERR_HTTP_HEADERS_SENT', state: 'running'",
      r#"password authentication failed for user "vitrine""#,
      "le code 3221225477 de ffmpeg",
    ] {
      assert_eq!(redact(useful), useful);
    }
  }

  #[test]
  fn dates_can_be_subtracted() {
    let between = |from: &str, to: &str| minutes(to).unwrap() - minutes(from).unwrap();
    assert_eq!(between("2025-12-31 23:59:00", "2026-01-01 00:01:59"), 2);
    assert_eq!(between("2028-02-28 12:00:00", "2028-03-01 12:00:00"), 2 * 1440);
    assert_eq!(between("2026-02-28 12:00:00", "2026-03-01 12:00:00"), 1440);
    assert_eq!(between("2026-01-01 00:00:00", "2027-01-01 00:00:00"), 365 * 1440);
    for wrong in ["hier", "2025-02-31 01:00:00", "2026-02-29 01:00:00", "2026-13-01 01:00:00", "2026-01-00 01:00:00", "2026-01-01 24:00:00", "2026-01-01 01:60:00", "2026-01-01 01:00:99", "2026/01/01 01:00:00", "2026-01-01 01:00", "2026-01-01T01:00:00", "2026-01-01 01:00:00 "] {
      assert_eq!(minutes(wrong), None, "{wrong}");
    }
    assert!(minutes("2028-02-29 23:59:59").is_some() && minutes("2000-02-29 00:00:00").is_some());
    assert_eq!((gigabytes(4915), gigabytes(0)), ("4,8 Go".into(), "0,0 Go".into()));
  }

  #[test]
  fn colors_are_removed() {
    assert_eq!(without_colors("\u{1b}[32mvert\u{1b}[39m et \u{1b}[1;31mrouge\u{1b}[0m"), "vert et rouge");
  }

  #[test]
  fn a_log_turns_over_and_its_end_can_be_read() {
    let folder = std::env::temp_dir().join(format!("vitrine-logs-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let log = Log::new(&folder, "essai");
    let line = "x".repeat(1 << 16);
    for _ in 0..200 {
      log.write(&line);
    }
    log.write("fin é");
    assert!(folder.join("essai.1.log").exists() && folder.join("essai.2.log").exists());
    assert!(fs::metadata(folder.join("essai.log")).unwrap().len() < MAX_BYTES + (1 << 17));
    assert_eq!(tail(&folder, "essai", 1).unwrap(), ["fin é"]);
    drop(log);
    fs::write(folder.join("neuf.2.log"), "déjà là").unwrap();
    carry(&folder, "essai", "neuf");
    assert_eq!(tail(&folder, "neuf", 1).unwrap(), ["fin é"]);
    assert!(folder.join("neuf.1.log").exists() && !folder.join("essai.1.log").exists());
    assert_eq!(fs::read_to_string(folder.join("neuf.2.log")).unwrap(), "déjà là");
    fs::remove_dir_all(&folder).unwrap();
  }
}