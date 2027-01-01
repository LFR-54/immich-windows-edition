//! French or English. Each text shown is written in both languages, right where it is used.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
  #[default]
  Fr,
  En,
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Sentence to fill in, in the chosen language. Used like `format!`.
macro_rules! say {
  ($french:literal, $english:literal $(, $($argument:tt)*)?) => {
    match $crate::language::current() {
      $crate::language::Language::Fr => format!($french $(, $($argument)*)?),
      $crate::language::Language::En => format!($english $(, $($argument)*)?),
    }
  };
}

/// Ready-made text, in the chosen language.
pub fn pick(french: &'static str, english: &'static str) -> &'static str {
  match current() {
    Language::Fr => french,
    Language::En => english,
  }
}

pub fn current() -> Language {
  if ENGLISH.load(Ordering::Relaxed) { Language::En } else { Language::Fr }
}

/// Without a saved choice, the host speaks the language of Windows.
pub fn apply(chosen: Option<Language>) {
  // SAFETY: the call takes nothing and only returns a number.
  let system = unsafe { GetUserDefaultUILanguage() };
  ENGLISH.store(chosen.unwrap_or(spoken(system)) == Language::En, Ordering::Relaxed);
}

/// French for every variant of French, English for any other Windows language.
fn spoken(system: u16) -> Language {
  const FRENCH: u16 = 0x0c;
  // The first ten bits give the language, the others the country.
  if system & 0x3ff == FRENCH { Language::Fr } else { Language::En }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn windows_decides_until_the_user_does() {
    // France, Canada, Switzerland; United States, Germany, Spain.
    assert!([0x040c, 0x0c0c, 0x100c].into_iter().all(|system| spoken(system) == Language::Fr));
    assert!([0x0409, 0x0407, 0x0c0a].into_iter().all(|system| spoken(system) == Language::En));
  }
}
